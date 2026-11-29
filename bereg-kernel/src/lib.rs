//! Image deadlines, the ready queue, and the host loader.
//!
//! [`Kernel::sleep`] arms one deadline per record. [`Kernel::timer_handler`]
//! queues a parked record whose deadline is due. The handler does not allocate
//! and does not call an image. [`Loader`] reads `OS_APP_HEADER` from a cdylib
//! and reserves a grant. [`Loader::turn`] is the one poll: it switches to the
//! image stack, calls the entry, and switches back. A poll still running when
//! its stuck budget is due is reclaimed from the timer signal. A higher level
//! inside the switch budget is polled first, and that poll resumes.

#![no_std]

extern crate alloc;

mod load;
mod packet;

pub use packet::{PacketPool, BYTE_CAP, DEPTH_CAP, PACKET_BYTES, PACKET_CAP};

pub use load::{
    kill_signal, lock_signal_gate, preempt_acks, reset_preempt, timer_signal, timer_signal_lend,
    timer_signal_note, timer_signal_send, timer_signal_view, ClockView, LendView, LoadError, Loader,
    SignalGate,
};
pub use bereg_api::{AllocReport, AppReport};
pub use bereg_port_host::current_thread;

use core::ptr;
use bereg_abi::{AppCtx, PollStatus};
use bereg_port_host::MockClock;

/// Ready-queue capacity. The handler will not grow it.
pub const QUEUE_CAP: usize = 8;

pub(crate) const RECORD_CAP: usize = QUEUE_CAP;

/// One optional sleep deadline and a fixed queue of image ids.
pub struct Kernel {
    clock: MockClock,
    ctxs: [AppCtx; RECORD_CAP],
    /// `None` means no deadline is armed. Registration order is index order.
    deadlines: [Option<u64>; RECORD_CAP],
    len: usize,
    /// Board level. Unset is 0. A higher value is polled first.
    levels: [u32; RECORD_CAP],
    queue: [u32; QUEUE_CAP],
    queue_len: usize,
}

impl Kernel {
    pub const fn new() -> Self {
        Self {
            clock: MockClock::new(),
            ctxs: [AppCtx {
                id: 0,
                generation: 0,
                vtable: ptr::null(),
                future: ptr::null_mut(),
            }; RECORD_CAP],
            deadlines: [None; RECORD_CAP],
            len: 0,
            levels: [0; RECORD_CAP],
            queue: [0; QUEUE_CAP],
            queue_len: 0,
        }
    }

    pub fn now(&self) -> u64 {
        self.clock.now()
    }

    pub fn advance(&mut self, us: u64) {
        self.clock.advance(us);
    }

    /// Set the clock. A smaller value moves it backward.
    pub fn set_now(&mut self, now: u64) {
        self.clock.set(now);
    }

    /// Issue a context. The returned pointer is the only one [`Kernel::sleep`] accepts for this record.
    pub fn register(&mut self) -> *mut AppCtx {
        assert!(self.len < RECORD_CAP);
        let index = self.len;
        self.ctxs[index] = AppCtx {
            id: index as u32,
            generation: 0,
            vtable: ptr::null(),
            future: ptr::null_mut(),
        };
        self.deadlines[index] = None;
        self.levels[index] = 0;
        self.len += 1;
        &mut self.ctxs[index] as *mut AppCtx
    }

    /// Armed deadline for `id`, if this kernel issued that record.
    pub fn deadline(&self, id: u32) -> Option<u64> {
        let index = id as usize;
        if index >= self.len {
            return None;
        }
        self.deadlines[index]
    }

    /// Ids in append order. The executor pops the highest level, and the earliest id at that level.
    pub fn queue(&self) -> &[u32] {
        &self.queue[..self.queue_len]
    }

    /// Board level for `id`. An image with no level set is 0.
    pub fn level(&self, id: u32) -> Option<u32> {
        let index = id as usize;
        if index >= self.len {
            return None;
        }
        Some(self.levels[index])
    }

    /// Store the board level. On the Mac the test calls this after load.
    pub fn set_level(&mut self, id: u32, level: u32) -> bool {
        let index = id as usize;
        if index >= self.len {
            return false;
        }
        self.levels[index] = level;
        true
    }

    /// Arm or poll the one deadline on the record `ctx` names.
    ///
    /// Returns [`PollStatus`] as `i32`, or `-1` when `ctx` was not issued here.
    /// A rejected call does not arm a deadline and does not touch the queue.
    pub fn sleep(&mut self, ctx: *mut AppCtx, us: u32) -> i32 {
        let Some(index) = self.index_of(ctx) else {
            return -1;
        };
        let now = self.clock.now();
        if let Some(deadline) = self.deadlines[index] {
            if now >= deadline {
                self.deadlines[index] = None;
                return PollStatus::Ready as i32;
            }
            return PollStatus::Pending as i32;
        }
        if us == 0 {
            return PollStatus::Ready as i32;
        }
        let deadline = now.saturating_add(u64::from(us));
        if now >= deadline {
            return PollStatus::Ready as i32;
        }
        self.deadlines[index] = Some(deadline);
        PollStatus::Pending as i32
    }

    /// Queue each parked record whose deadline is due, in registration order.
    /// An id already queued is not added again. This does not call an image.
    pub fn timer_handler(&mut self) {
        let now = self.clock.now();
        let len = self.len;
        for index in 0..len {
            let Some(deadline) = self.deadlines[index] else {
                continue;
            };
            if now >= deadline {
                self.enqueue(index as u32);
            }
        }
    }

    pub(crate) fn ctx_ptr(&self, id: u32) -> *mut AppCtx {
        self.ctxs.as_ptr().wrapping_add(id as usize) as *mut AppCtx
    }

    /// Pop the earliest id at the highest level. Level 0 keeps append order.
    pub(crate) fn pop_front(&mut self) -> Option<u32> {
        if self.queue_len == 0 {
            return None;
        }
        let mut best = 0;
        let mut best_level = self.levels[self.queue[0] as usize];
        for index in 1..self.queue_len {
            let level = self.levels[self.queue[index] as usize];
            if level > best_level {
                best = index;
                best_level = level;
            }
        }
        let id = self.queue[best];
        self.queue.copy_within(best + 1..self.queue_len, best);
        self.queue_len -= 1;
        self.queue[self.queue_len] = 0;
        Some(id)
    }

    /// Remove the earliest id whose level is above `level`. Same and lower stay queued.
    pub(crate) fn take_higher_than(&mut self, level: u32) -> Option<u32> {
        let mut best: Option<usize> = None;
        let mut best_level = level;
        for index in 0..self.queue_len {
            let id = self.queue[index] as usize;
            if id >= self.len {
                continue;
            }
            let candidate = self.levels[id];
            if candidate > best_level {
                best = Some(index);
                best_level = candidate;
            }
        }
        let best = best?;
        let id = self.queue[best];
        self.queue.copy_within(best + 1..self.queue_len, best);
        self.queue_len -= 1;
        self.queue[self.queue_len] = 0;
        Some(id)
    }

    pub(crate) fn clear_deadline(&mut self, id: u32) {
        let index = id as usize;
        if index < self.len {
            self.deadlines[index] = None;
        }
    }

    /// Drop `id` from the queue. A parked kill uses this. The handler does not call the image.
    pub(crate) fn dequeue(&mut self, id: u32) {
        let mut write = 0;
        for read in 0..self.queue_len {
            if self.queue[read] != id {
                self.queue[write] = self.queue[read];
                write += 1;
            }
        }
        for slot in write..self.queue_len {
            self.queue[slot] = 0;
        }
        self.queue_len = write;
    }

    /// Kill invalidates a context saved from before this call.
    pub(crate) fn bump_generation(&mut self, id: u32) {
        let ctx = self.ctx_ptr(id);
        unsafe {
            (*ctx).generation = (*ctx).generation.wrapping_add(1);
            (*ctx).future = ptr::null_mut();
        }
    }

    pub(crate) fn enqueue(&mut self, id: u32) {
        if self.queue[..self.queue_len].contains(&id) || self.queue_len == QUEUE_CAP {
            return;
        }
        self.queue[self.queue_len] = id;
        self.queue_len += 1;
    }

    pub(crate) fn index_of(&self, ctx: *mut AppCtx) -> Option<usize> {
        if ctx.is_null() || self.len == 0 {
            return None;
        }
        let base = self.ctxs.as_ptr() as usize;
        let ptr = ctx as usize;
        let stride = core::mem::size_of::<AppCtx>();
        if ptr < base || (ptr - base) % stride != 0 {
            return None;
        }
        let index = (ptr - base) / stride;
        if index < self.len {
            Some(index)
        } else {
            None
        }
    }
}

impl Default for Kernel {
    fn default() -> Self {
        Self::new()
    }
}
