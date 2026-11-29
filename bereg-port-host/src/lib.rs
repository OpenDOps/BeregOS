//! Host stand-in for the chip timer. Time is a `u64` in microseconds.
//!
//! The test moves the clock. Nothing here waits on wall time. The timer
//! interrupt is a signal delivered to the thread inside `app_poll`.

#![no_std]

use core::cell::UnsafeCell;
use core::ffi::c_int;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[cfg(target_os = "macos")]
const TIMER_SIGNAL: c_int = 30;
#[cfg(not(target_os = "macos"))]
const TIMER_SIGNAL: c_int = 10;

#[repr(C)]
struct SigAction {
    handler: usize,
    mask: u32,
    flags: i32,
}

unsafe extern "C" {
    fn sigaction(sig: c_int, action: *const SigAction, old: *mut SigAction) -> c_int;
    fn pthread_self() -> usize;
    fn pthread_kill(thread: usize, sig: c_int) -> c_int;
}

/// Install `handler` as the timer signal. A later call keeps the first handler.
pub fn install_timer_handler(handler: unsafe extern "C" fn(c_int)) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    // SA_NODEFER: a second tick can arrive while the handler is polling a
    // higher image. Without it that tick waits until the handler returns.
    let action = SigAction {
        handler: handler as usize,
        mask: 0,
        flags: 0x0010,
    };
    let rc = unsafe { sigaction(TIMER_SIGNAL, &action, ptr::null_mut()) };
    assert_eq!(rc, 0);
}

/// The calling thread. [`raise_timer`] sends the timer signal there.
pub fn current_thread() -> u64 {
    unsafe { pthread_self() as u64 }
}

/// Deliver the timer signal to `thread`. The handler runs on that thread.
pub fn raise_timer(thread: u64) {
    let rc = unsafe { pthread_kill(thread as usize, TIMER_SIGNAL) };
    assert_eq!(rc, 0);
}

/// Bytes one latched sample can hold. A longer append is refused.
const SAMPLE_CAP: usize = 64;

/// Socket-name cap. Matches the kernel ring name.
const NAME_CAP: usize = 32;

/// `try_send` for one latched sample. The kernel installs this. The port calls it.
pub type SampleDeliver = unsafe extern "C" fn(*const u8, u32, *const u8, u32) -> i32;

struct Slot {
    name: [u8; NAME_CAP],
    name_len: u8,
    bytes: [u8; SAMPLE_CAP],
    len: u16,
}

struct Latch {
    lock: AtomicBool,
    slot: UnsafeCell<Slot>,
}

unsafe impl Sync for Latch {}

static DELIVER: AtomicUsize = AtomicUsize::new(0);

static LATCH: Latch = Latch {
    lock: AtomicBool::new(false),
    slot: UnsafeCell::new(Slot {
        name: [0; NAME_CAP],
        name_len: 0,
        bytes: [0; SAMPLE_CAP],
        len: 0,
    }),
};

/// Keep the first deliver. A later call does not replace it.
pub fn install_sample_deliver(deliver: SampleDeliver) {
    let _ = DELIVER.compare_exchange(0, deliver as usize, Ordering::SeqCst, Ordering::Acquire);
}

/// Latch one sample and hand it to the installed deliver. That call is `try_send`.
///
/// An empty name, a name past [`NAME_CAP`], or a sample past [`SAMPLE_CAP`] is refused
/// and the previous latch stays.
pub fn append_sample(name: &[u8], bytes: &[u8]) -> i32 {
    if name.is_empty() || name.len() > NAME_CAP || bytes.len() > SAMPLE_CAP {
        return -1;
    }
    let deliver = DELIVER.load(Ordering::Acquire);
    if deliver == 0 {
        return -1;
    }
    while LATCH
        .lock
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        core::hint::spin_loop();
    }
    let code = unsafe {
        let slot = &mut *LATCH.slot.get();
        slot.name[..name.len()].copy_from_slice(name);
        slot.name_len = name.len() as u8;
        slot.bytes[..bytes.len()].copy_from_slice(bytes);
        slot.len = bytes.len() as u16;
        let deliver: SampleDeliver = core::mem::transmute(deliver);
        deliver(
            slot.name.as_ptr(),
            u32::from(slot.name_len),
            slot.bytes.as_ptr(),
            u32::from(slot.len),
        )
    };
    LATCH.lock.store(false, Ordering::Release);
    code
}

/// Mock clock. [`MockClock::advance`] moves forward. [`MockClock::set`] may move backward.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MockClock {
    now: u64,
}

impl MockClock {
    pub const fn new() -> Self {
        Self { now: 0 }
    }

    pub fn now(self) -> u64 {
        self.now
    }

    /// Add `us`. Saturates at `u64::MAX`.
    pub fn advance(&mut self, us: u64) {
        self.now = self.now.saturating_add(us);
    }

    /// Replace `now`. A smaller value is a step backward.
    pub fn set(&mut self, now: u64) {
        self.now = now;
    }
}

impl Default for MockClock {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    static GOT: AtomicU32 = AtomicU32::new(0);

    unsafe extern "C" fn deliver(
        name: *const u8,
        name_len: u32,
        bytes: *const u8,
        len: u32,
    ) -> i32 {
        assert_eq!(name_len, 11);
        assert_eq!(len, 4);
        let name = core::slice::from_raw_parts(name, name_len as usize);
        let bytes = core::slice::from_raw_parts(bytes, len as usize);
        assert_eq!(name, b"sensor.temp");
        assert_eq!(bytes, &[0xA1, 0xB2, 0xC3, 0xD4]);
        GOT.store(len, Ordering::SeqCst);
        len as i32
    }

    #[test]
    fn append_sample_calls_deliver() {
        install_sample_deliver(deliver);
        assert_eq!(append_sample(b"sensor.temp", &[0xA1, 0xB2, 0xC3, 0xD4]), 4);
        assert_eq!(GOT.load(Ordering::SeqCst), 4);
        assert_eq!(append_sample(b"", &[1]), -1);
        assert_eq!(GOT.load(Ordering::SeqCst), 4);
    }
}
