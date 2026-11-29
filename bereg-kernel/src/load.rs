//! Host loader. `dlopen` a cdylib, check `OS_APP_HEADER`, reserve the grant.
//! [`Loader::load`] stores the entry and does not call it. [`Loader::turn`]
//! saves the kernel context, switches to the image stack, calls the entry,
//! and switches back. A failed load `dlclose`s the image and leaves the pool
//! as it was.

use alloc::alloc::{alloc, dealloc, Layout};
use core::ffi::{c_char, c_int, c_void, CStr};
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use bereg_abi::{
    abi_accepted, mode_word_is_known, pin_entry, AppCtx, AppHeader, LendSpan, PinNeed, PollStatus,
    SocketKind, Vtable, ABI_VERSION, BYTE_CAP, KERNEL_ID, MAGIC, PACKET_CAP, PIN_CALL_ABI,
    PIN_UNAVAILABLE, POLL_BUDGET_US,
    SOCK_BAD_CAP, SOCK_BAD_NAME, SOCK_CLOSED, SOCK_FULL, SOCK_PENDING, SOCK_TOO_BIG, STACK_BYTES,
};
use bereg_services::HOST;
use bereg_alloc::{AllocError, Grant, GrantStats, RamPool, Reservation};
use bereg_port_host::{install_sample_deliver, install_timer_handler, raise_timer};

/// No image is on the CPU.
const NO_IMAGE: u32 = u32::MAX;

use crate::packet::{PacketPool, DEPTH_CAP, PACKET_BYTES};
use crate::Kernel;

const RING_CAP: usize = 8;
const NAME_CAP: usize = 32;
const LIVE_NAME: &[u8] = b"os.live";

#[derive(Clone, Copy)]
struct Held {
    ptr: *mut u8,
    len: u16,
    /// Bytes of `ptr` already copied. A datagram leaves this at 0.
    off: u16,
    sender: u32,
    /// When this datagram must leave the ring. `None` until the board sets a timeout.
    deadline: Option<u64>,
}

/// One `os.live` datagram waiting for an image. The packet is kernel memory.
#[derive(Clone, Copy)]
struct LiveDatagram {
    ptr: *mut u8,
    len: u16,
}

struct Ring {
    name: [u8; NAME_CAP],
    name_len: u8,
    kind: u32,
    /// `limit` counts payload bytes. A datagram or kernel event counts packets.
    byte_cap: bool,
    /// Packet count, or unread payload bytes, chosen at open.
    limit: u32,
    /// Slots in `held`. Packet caps use `limit`. Byte caps use [`PACKET_CAP`].
    slots: u32,
    /// Unread payload bytes.
    held_bytes: u32,
    held: [Held; DEPTH_CAP as usize],
    head: u8,
    count: u8,
    /// Images parked in `recv`, oldest first.
    recv_waiters: [u32; RING_CAP],
    recv_len: u8,
    /// Images parked in `send` because the ring is at its depth, oldest first.
    send_waiters: [u32; RING_CAP],
    send_len: u8,
    /// Datagrams `try_send` dropped because the ring was already full.
    drops: u32,
    /// `socket()` calls that have not been dropped.
    handles: u32,
    /// Opens held by each image id.
    holders: [u8; crate::RECORD_CAP],
    /// The last handle closed this empty ring.
    closed: bool,
}

/// Slab of a normal image. The header does not carry this.
const SLAB_BYTES: usize = 2_048;
const REGION_ALIGN: usize = 8;

const RTLD_NOW: c_int = 2;

const HEADER_SYMBOL: &CStr = match CStr::from_bytes_with_nul(b"OS_APP_HEADER\0") {
    Ok(name) => name,
    Err(_) => unreachable!(),
};
const POLLS_SYMBOL: &CStr = match CStr::from_bytes_with_nul(b"OS_APP_POLLS\0") {
    Ok(name) => name,
    Err(_) => unreachable!(),
};

#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
}

/// Why [`Loader::load`] did not keep the image.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    /// `dlopen` returned null.
    Open,
    /// The cdylib has no `OS_APP_HEADER` symbol.
    MissingHeader,
    /// `magic` is not [`MAGIC`].
    BadMagic,
    /// `abi` is outside [`bereg_abi::MIN_ABI`]..=[`ABI_VERSION`].
    WrongAbi,
    /// `pins` lies outside the loaded image, or the mode word is not a known mask.
    Pins,
    /// `entry` is a null pointer.
    NullEntry,
    /// The pool refused `grant_bytes`.
    Pool(AllocError),
    /// `grant_bytes` does not fit a 2048-byte slab and a 1024-byte stack.
    BadSplit,
    /// Eight images are already loaded.
    Full,
}

/// One loaded image. The dylib stays mapped so `entry` remains valid.
///
/// After kill, `grant` is gone and `region` holds the zeroed bytes.
struct Image {
    handle: NonNull<c_void>,
    /// Address of `header.entry`. Non-zero: a null entry is refused before this is stored.
    entry: usize,
    polls: Option<NonNull<AtomicU32>>,
    grant: Option<Grant>,
    reservation: Option<Reservation>,
    region: Option<&'static mut [u8]>,
}

/// `sigjmp_buf` on this host is 196 bytes. The extra bytes keep the alignment.
#[repr(C, align(16))]
struct JmpBuf {
    _bytes: [u8; 256],
}

/// One image send whose waiter is still on the recv list.
///
/// The append waits until `app_poll` returns. A reply `recv` in that poll polls
/// the waiter first, instead of appending it.
#[derive(Clone, Copy)]
struct DeferredSend {
    socket: i32,
    dest: Option<u32>,
}

/// A caller id. The stuck deadline stays the live value. The frame does not keep a copy.
#[derive(Clone, Copy)]
struct CallFrame {
    id: u32,
}

/// A transport window the executor is holding for one callee poll.
#[derive(Clone, Copy)]
struct HeldLend {
    owner: u32,
    callee: u32,
    ptr: *mut u8,
    len: u32,
    live: bool,
}

const CALL_CAP: usize = crate::QUEUE_CAP;
const DEFER_CAP: usize = crate::QUEUE_CAP;
const NO_FRAME: CallFrame = CallFrame { id: NO_IMAGE };
const NO_SEND: DeferredSend = DeferredSend {
    socket: -1,
    dest: None,
};

/// Loads cdylibs into the test pool. [`Loader::turn`] polls the front of the
/// ready queue. A stacked call polls the waiter, then the caller, before that.
pub struct Loader {
    kernel: Kernel,
    pool: RamPool,
    images: [Option<Image>; crate::RECORD_CAP],
    /// One vtable per slot. Pin entries this image's `abi` includes are filled.
    vtables: [Vtable; crate::RECORD_CAP],
    len: usize,
    /// Times [`Grant::new`] ran, including a call that returned `BadSplit`.
    grant_new_calls: u32,
    /// Default stuck budget. An image with no override uses this.
    poll_budget_us: u64,
    /// `Some` replaces [`Self::poll_budget_us`] for that image.
    stuck_budget: [Option<u64>; crate::RECORD_CAP],
    /// `None` is unset: a higher level waits for `.await`. `Some(0)` runs it on the interrupt return.
    switch_budget: [Option<u64>; crate::RECORD_CAP],
    /// Stuck deadline of the image on the CPU. Wall time paused while a higher image runs.
    poll_deadline: AtomicU64,
    deadline_armed: AtomicBool,
    /// Image whose entry armed the live stuck deadline. A blown deadline reclaims this id too.
    armed_by: AtomicU32,
    /// Switch deadline of the image on the CPU. Checked only when a higher level is queued.
    switch_deadline: AtomicU64,
    switch_armed: AtomicBool,
    current: AtomicU32,
    jmp_armed: AtomicBool,
    /// Set only on the `siglongjmp` path.
    jumped: AtomicBool,
    entry_calls: AtomicU32,
    /// `sigjmp_buf` the image on the CPU returns to. A preempted image keeps its own.
    active_jmp: AtomicUsize,
    jmp: JmpBuf,
    preempt_jmp: JmpBuf,
    packets: PacketPool,
    rings: [Option<Ring>; RING_CAP],
    /// A datagram on `os.live` the runtime has not taken. Index is the image id.
    live: [Option<LiveDatagram>; crate::RECORD_CAP],
    /// How long a datagram may sit, in microseconds. `None` means it sits until `recv`.
    datagram_timeout_us: Option<u64>,
    /// Callers pushed by a stacked call. The image on the CPU counts as on this stack.
    call_stack: [CallFrame; CALL_CAP],
    call_len: u8,
    /// Sends from the image on the CPU that have not appended a waiter yet.
    deferred: [DeferredSend; DEFER_CAP],
    deferred_len: u8,
    /// This poll's `recv` returned pending after one of those sends.
    recv_after_send: bool,
    /// The caller's transport window, while the callee poll has not returned.
    held_lend: HeldLend,
    /// This poll awaited a lend whose length fits.
    lend_pending: bool,
    /// Waiter appended because a lend found it already on the call stack.
    /// The pop of that frame removes the queue entry.
    lend_cycle: u32,
    /// The jump out of the image on the CPU was a kill, not a blown deadline.
    kill_jump: bool,
    /// Ids [`Loader::turn`] entered, in order.
    entered: [u32; 16],
    entered_len: u8,
}

impl Loader {
    pub fn new() -> Self {
        arm_signal_stack_hi();
        install_timer_handler(on_timer_switch);
        install_sample_deliver(on_sample);
        Self {
            kernel: Kernel::new(),
            pool: RamPool::new(HOST.ram_bytes, HOST.grant_cap),
            images: [None, None, None, None, None, None, None, None],
            vtables: [EMPTY_VTABLE; crate::RECORD_CAP],
            len: 0,
            grant_new_calls: 0,
            poll_budget_us: POLL_BUDGET_US,
            stuck_budget: [None; crate::RECORD_CAP],
            switch_budget: [None; crate::RECORD_CAP],
            poll_deadline: AtomicU64::new(0),
            deadline_armed: AtomicBool::new(false),
            armed_by: AtomicU32::new(NO_IMAGE),
            switch_deadline: AtomicU64::new(0),
            switch_armed: AtomicBool::new(false),
            current: AtomicU32::new(NO_IMAGE),
            jmp_armed: AtomicBool::new(false),
            jumped: AtomicBool::new(false),
            entry_calls: AtomicU32::new(0),
            active_jmp: AtomicUsize::new(0),
            jmp: JmpBuf { _bytes: [0; 256] },
            preempt_jmp: JmpBuf { _bytes: [0; 256] },
            packets: PacketPool::new(),
            rings: [None, None, None, None, None, None, None, None],
            live: [None; crate::RECORD_CAP],
            datagram_timeout_us: None,
            call_stack: [NO_FRAME; CALL_CAP],
            call_len: 0,
            deferred: [NO_SEND; DEFER_CAP],
            deferred_len: 0,
            recv_after_send: false,
            held_lend: HeldLend {
                owner: NO_IMAGE,
                callee: NO_IMAGE,
                ptr: ptr::null_mut(),
                len: 0,
                live: false,
            },
            lend_pending: false,
            lend_cycle: NO_IMAGE,
            kill_jump: false,
            entered: [0; 16],
            entered_len: 0,
        }
    }

    pub fn now(&self) -> u64 {
        self.kernel.now()
    }

    pub fn advance(&mut self, us: u64) {
        self.kernel.advance(us);
        unsafe { expire_datagrams(self) };
    }

    /// How long a datagram already in a ring, and a later send, may sit.
    ///
    /// The clock starts the interval now. A datagram still held when the clock
    /// passes that instant returns to the pool. An empty ring then closes.
    pub fn set_datagram_timeout(&mut self, us: u64) {
        self.datagram_timeout_us = Some(us);
        unsafe { stamp_datagrams(self) };
    }

    pub fn deadline(&self, id: u32) -> Option<u64> {
        self.kernel.deadline(id)
    }

    pub fn queue(&self) -> &[u32] {
        self.kernel.queue()
    }

    /// Board level stored for `id`. Unset is 0.
    pub fn level(&self, id: u32) -> Option<u32> {
        self.kernel.level(id)
    }

    /// Packets still in the kernel pool. Open does not change this.
    pub fn packet_free_count(&self) -> usize {
        self.packets.free_count()
    }

    /// Check out one packet. `len` above 1500 is [`AllocError::TooBig`] and checks out nothing.
    pub fn checkout_packet(&mut self, len: usize) -> Result<*mut u8, AllocError> {
        self.packets.checkout(len)
    }

    /// Return a packet from [`Loader::checkout_packet`].
    pub fn release_packet(&mut self, ptr: *mut u8) -> bool {
        self.packets.release(ptr)
    }

    /// True when `ptr` is the start of a packet in this pool.
    pub fn packet_contains(&self, ptr: *const u8) -> bool {
        self.packets.contains(ptr)
    }

    /// Rings stored by open. Two opens of one name count once.
    pub fn socket_count(&self) -> usize {
        self.rings.iter().filter(|ring| ring.is_some()).count()
    }

    /// Packet cap stored for `name`. `None` when the ring is missing or counts bytes.
    pub fn socket_depth(&self, name: &str) -> Option<u32> {
        self.rings.iter().find_map(|slot| {
            let ring = slot.as_ref()?;
            let stored = &ring.name[..ring.name_len as usize];
            (stored == name.as_bytes() && !ring.byte_cap).then_some(ring.limit)
        })
    }

    /// Cap stored for `name`, packet count or payload bytes.
    pub fn socket_cap_limit(&self, name: &str) -> Option<u32> {
        self.ring_named(name).map(|ring| ring.limit)
    }

    /// `Some(true)` when `name` counts payload bytes.
    pub fn socket_counts_bytes(&self, name: &str) -> Option<bool> {
        self.ring_named(name).map(|ring| ring.byte_cap)
    }

    /// Unread payload bytes on `name`.
    pub fn socket_held_bytes(&self, name: &str) -> Option<u32> {
        self.ring_named(name).map(|ring| ring.held_bytes)
    }

    fn ring_named(&self, name: &str) -> Option<&Ring> {
        self.rings.iter().find_map(|slot| {
            let ring = slot.as_ref()?;
            let stored = &ring.name[..ring.name_len as usize];
            (stored == name.as_bytes()).then_some(ring)
        })
    }

    /// Datagrams [`Loader::try_send`] dropped on `name` because the ring was full.
    pub fn socket_drops(&self, name: &str) -> Option<u32> {
        self.rings.iter().find_map(|slot| {
            let ring = slot.as_ref()?;
            let stored = &ring.name[..ring.name_len as usize];
            (stored == name.as_bytes()).then_some(ring.drops)
        })
    }

    /// Push one datagram the way an interrupt will. The sender id is [`KERNEL_ID`].
    ///
    /// This does not call `app_poll`. A full ring checks out nothing, queues nobody,
    /// and adds one to that socket's drop count.
    pub fn try_send(&mut self, name: &str, bytes: &[u8]) -> i32 {
        self.try_send_bytes(name.as_bytes(), bytes)
    }

    /// Latch one sample on the host port. The port delivers it through [`Loader::try_send`].
    ///
    /// This does not call `app_poll`.
    pub fn append_sample(&mut self, name: &str, bytes: &[u8]) -> i32 {
        let loader = self as *mut Loader;
        let prev = tls_get();
        tls_set(loader);
        let code = bereg_port_host::append_sample(name.as_bytes(), bytes);
        tls_set(prev);
        code
    }

    fn try_send_bytes(&mut self, name: &[u8], bytes: &[u8]) -> i32 {
        if bytes.len() > u32::MAX as usize {
            return -1;
        }
        let Some(socket) = self.rings.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|ring| &ring.name[..ring.name_len as usize] == name)
        }) else {
            return SOCK_BAD_NAME;
        };
        unsafe {
            socket_send(
                self,
                KERNEL_ID,
                socket as i32,
                bytes.as_ptr(),
                bytes.len() as u32,
                None,
                false,
            )
        }
    }

    /// Stand-in for the board value. An unknown id is left unchanged.
    pub fn set_level(&mut self, id: u32, level: u32) -> bool {
        self.kernel.set_level(id, level)
    }

    /// Stuck budget for `id`. This is the kill. Unset images use [`Loader::set_poll_budget_us`].
    pub fn set_stuck_budget_us(&mut self, id: u32, us: u64) -> bool {
        let Some(slot) = self.stuck_budget.get_mut(id as usize) else {
            return false;
        };
        if (id as usize) >= self.kernel.len {
            return false;
        }
        *slot = Some(us);
        true
    }

    /// Switch budget for `id`. `None` waits for `.await`. `Some(0)` runs the higher level on the interrupt return.
    pub fn set_switch_budget_us(&mut self, id: u32, us: Option<u64>) -> bool {
        let Some(slot) = self.switch_budget.get_mut(id as usize) else {
            return false;
        };
        if (id as usize) >= self.kernel.len {
            return false;
        }
        *slot = us;
        true
    }

    /// Queue parked images whose sleep deadline is due.
    ///
    /// A higher level inside the switch budget is polled before this returns,
    /// and the preempted image resumes. The stuck budget `siglongjmp`s to the
    /// kernel context saved for that poll and does not return into the image.
    /// The handler does not call `app_poll` for the image already on the CPU.
    pub fn timer_handler(&mut self) {
        unsafe { timer_raw(self as *mut Loader) }
    }

    /// Poll budget of the image on the CPU. `None` after [`Loader::turn`] returns.
    pub fn poll_budget(&self) -> Option<u64> {
        if self.deadline_armed.load(Ordering::Acquire) {
            Some(self.poll_deadline.load(Ordering::Acquire))
        } else {
            None
        }
    }

    /// Default stuck budget for an image with no override. The default is [`POLL_BUDGET_US`].
    pub fn set_poll_budget_us(&mut self, us: u64) {
        self.poll_budget_us = us;
    }

    /// True when the last preemption restored the kernel stack with `siglongjmp`.
    pub fn jumped(&self) -> bool {
        self.jumped.load(Ordering::Acquire)
    }

    /// Times this loader called an image entry. The signal handler does not increment it.
    pub fn entry_calls(&self) -> u32 {
        self.entry_calls.load(Ordering::Acquire)
    }

    /// The context stored for `id`. A copy keeps the generation from this moment.
    pub fn context(&self, id: u32) -> Option<AppCtx> {
        if (id as usize) >= self.kernel.len {
            return None;
        }
        Some(unsafe { *self.kernel.ctx_ptr(id) })
    }

    /// Run `body` with this loader installed, so a vtable call reaches `id`.
    pub fn with_current<R>(&mut self, id: u32, body: impl FnOnce(*mut AppCtx) -> R) -> Option<R> {
        if (id as usize) >= self.kernel.len {
            return None;
        }
        let ctx = self.kernel.ctx_ptr(id);
        tls_set(self);
        let _reset = TlsReset;
        Some(body(ctx))
    }

    /// Address of an exported `AtomicU32`, so a signal can release a spinning image.
    pub fn atomic_u32(&self, id: u32, symbol: &CStr) -> Option<NonNull<AtomicU32>> {
        self.symbol(id, symbol).map(NonNull::cast)
    }

    /// Address of an exported `AtomicU64`.
    pub fn atomic_u64(&self, id: u32, symbol: &CStr) -> Option<NonNull<AtomicU64>> {
        self.symbol(id, symbol).map(NonNull::cast)
    }

    fn symbol(&self, id: u32, symbol: &CStr) -> Option<NonNull<c_void>> {
        let image = self.images.get(id as usize)?.as_ref()?;
        NonNull::new(unsafe { dlsym(image.handle.as_ptr(), symbol.as_ptr()) })
    }

    /// Reclaim `id`. The image on the CPU is abandoned with `siglongjmp` first.
    /// A parked image is reclaimed here, and `jumped` stays false.
    pub fn kill(&mut self, id: u32) -> bool {
        unsafe { kill_raw(self as *mut Loader, id) }
    }

    /// Vtable this image was given. Pin entries its `abi` includes are filled.
    pub fn vtable(&self, id: u32) -> Option<&Vtable> {
        self.images.get(id as usize)?.as_ref()?;
        let vt = unsafe { (*self.kernel.ctx_ptr(id)).vtable };
        if vt.is_null() {
            None
        } else {
            Some(unsafe { &*vt })
        }
    }

    /// `OS_APP_HEADER.abi` of a loaded image.
    pub fn header_abi(&self, id: u32) -> Option<u16> {
        let image = self.images.get(id as usize)?.as_ref()?;
        let sym = unsafe { dlsym(image.handle.as_ptr(), HEADER_SYMBOL.as_ptr()) };
        if sym.is_null() {
            return None;
        }
        Some(unsafe { ptr::addr_of!((*(sym as *const AppHeader)).abi).read() })
    }

    /// True when `addr` points inside this image's grant.
    pub fn contains_addr(&self, id: u32, addr: u64) -> bool {
        self.images
            .get(id as usize)
            .and_then(|slot| slot.as_ref())
            .and_then(|image| image.grant.as_ref())
            .is_some_and(|grant| grant.contains(addr as usize))
    }

    /// Copy a `Copy` symbol out of a loaded image.
    pub fn read<T: Copy>(&self, id: u32, symbol: &CStr) -> Option<T> {
        let image = self.images.get(id as usize)?.as_ref()?;
        let sym = unsafe { dlsym(image.handle.as_ptr(), symbol.as_ptr()) };
        if sym.is_null() {
            return None;
        }
        Some(unsafe { (sym as *const T).read() })
    }

    /// Write a `Copy` value into a symbol of a loaded image.
    pub fn write<T: Copy>(&self, id: u32, symbol: &CStr, value: T) -> bool {
        let Some(image) = self.images.get(id as usize).and_then(|slot| slot.as_ref()) else {
            return false;
        };
        let sym = unsafe { dlsym(image.handle.as_ptr(), symbol.as_ptr()) };
        if sym.is_null() {
            return false;
        }
        unsafe { (sym as *mut T).write(value) };
        true
    }

    /// Stack reservation of a loaded image, start inclusive and end exclusive.
    pub fn stack_range(&self, id: u32) -> Option<(usize, usize)> {
        Some(
            self.images
                .get(id as usize)?
                .as_ref()?
                .grant
                .as_ref()?
                .stack_range(),
        )
    }

    /// True when reclaim has zeroed this grant, or the live region is already zero.
    pub fn grant_is_zero(&self, id: u32) -> Option<bool> {
        let image = self.images.get(id as usize)?.as_ref()?;
        if let Some(region) = image.region.as_ref() {
            return Some(region.iter().all(|byte| *byte == 0));
        }
        Some(image.grant.as_ref()?.is_zeroed())
    }

    /// Write one datagram on `os.live` for `id` and append that image.
    ///
    /// This does not call `app_poll`. The runtime inside [`bereg_api::poll`] takes the
    /// datagram. A poll that returns while it is still held is reclaimed, and that
    /// image is not on the CPU.
    pub fn write_live(&mut self, id: u32, bytes: &[u8]) -> i32 {
        let index = id as usize;
        if index >= crate::RECORD_CAP || index >= self.kernel.len || bytes.len() > PACKET_BYTES {
            return -1;
        }
        let live = self.images[index]
            .as_ref()
            .is_some_and(|image| image.grant.is_some());
        if !live || self.live[index].is_some() {
            return -1;
        }
        let packet = match self.packets.checkout(bytes.len()) {
            Ok(packet) => packet,
            Err(_) => return -1,
        };
        if !bytes.is_empty() {
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), packet, bytes.len()) };
        }
        self.live[index] = Some(LiveDatagram {
            ptr: packet,
            len: bytes.len() as u16,
        });
        self.kernel.enqueue(id);
        bytes.len() as i32
    }

    /// Pop the front id and call its entry on that image's stack.
    ///
    /// A send followed by a reply `recv` in that poll runs the parked waiter
    /// before the ready queue, then polls the caller again. Any other send
    /// appends the waiter when the poll returns. `Pending` leaves the image
    /// off the queue and clears the poll budget. `Ready` is not queued again
    /// and the grant is not reclaimed. An empty queue calls nothing. A poll
    /// that returns with an `os.live` datagram still held for that image is
    /// reclaimed here. The image is already off the CPU, so there is no stack
    /// restore.
    pub fn turn(&mut self) -> Option<PollStatus> {
        unsafe { turn_raw(self as *mut Loader) }
    }

    /// Pool totals. `reserved_bytes` is the sum of grants this loader is holding.
    pub fn device_memory(&self) -> bereg_alloc::DeviceMemory {
        self.pool.device_memory()
    }

    /// Grant counters for a loaded image.
    pub fn grant_stats(&self, id: u32) -> Option<GrantStats> {
        self.images
            .get(id as usize)?
            .as_ref()
            .and_then(|image| image.grant.as_ref().map(Grant::stats))
    }

    /// Write `byte` into the byte after this image's transport window.
    pub fn paint_canary(&self, id: u32, byte: u8) -> Option<()> {
        let grant = self.images.get(id as usize)?.as_ref()?.grant.as_ref()?;
        unsafe { grant.canary_mut().write(byte) };
        Some(())
    }

    /// The byte after this image's transport window.
    pub fn canary(&self, id: u32) -> Option<u8> {
        let grant = self.images.get(id as usize)?.as_ref()?.grant.as_ref()?;
        Some(unsafe { grant.canary_mut().read() })
    }

    /// How many times this loader called [`Grant::new`].
    pub fn grant_new_calls(&self) -> u32 {
        self.grant_new_calls
    }

    /// The image exported an entry and this loader kept the pointer.
    pub fn entry_stored(&self, id: u32) -> bool {
        self.images
            .get(id as usize)
            .and_then(|slot| slot.as_ref())
            .is_some_and(|image| image.entry != 0)
    }

    /// Ids entered by the last [`Loader::turn`], in order.
    ///
    /// A stacked call records the caller, the waiter, and the caller again.
    pub fn poll_order(&self) -> &[u32] {
        &self.entered[..self.entered_len as usize]
    }

    /// `OS_APP_POLLS` in that image, if it exported the counter.
    ///
    /// The loader never calls the entry, so a fresh image reports 0.
    pub fn polls(&self, id: u32) -> Option<u32> {
        let image = self.images.get(id as usize)?.as_ref()?;
        let polls = image.polls?;
        Some(unsafe { polls.as_ref().load(Ordering::Relaxed) })
    }

    /// Open `path`, check the header, and reserve `grant_bytes`.
    ///
    /// Magic is checked first, then `abi`, then a non-null entry, then the
    /// size. Any failure closes the dylib. [`Grant::new`] runs only after
    /// [`RamPool::reserve`] has accepted the size.
    pub fn load(&mut self, path: &str) -> Result<u32, LoadError> {
        let id = self.vacant_id()?;
        let mut path_buf = [0u8; 4096];
        let c_path = c_path(path, &mut path_buf).ok_or(LoadError::Open)?;
        let opened = Opened::open(c_path)?;

        let header = match unsafe { dlsym(opened.handle.as_ptr(), HEADER_SYMBOL.as_ptr()) } {
            ptr if ptr.is_null() => return Err(LoadError::MissingHeader),
            ptr => ptr as *const AppHeader,
        };
        let magic = unsafe { ptr::addr_of!((*header).magic).read() };
        if magic != MAGIC {
            return Err(LoadError::BadMagic);
        }
        let abi = unsafe { ptr::addr_of!((*header).abi).read() };
        if !abi_accepted(abi) {
            return Err(LoadError::WrongAbi);
        }
        let entry = unsafe { ptr::addr_of!((*header).entry).read() };
        let entry_addr = entry as usize;
        if entry_addr == 0 {
            return Err(LoadError::NullEntry);
        }
        let grant_bytes = unsafe { ptr::addr_of!((*header).grant_bytes).read() };
        if grant_bytes == 0 {
            return Err(LoadError::BadSplit);
        }
        let window_bytes = unsafe { ptr::addr_of!((*header).window_bytes).read() } as usize;
        let pin_count = unsafe { ptr::addr_of!((*header).pin_count).read() };
        let pins = unsafe { ptr::addr_of!((*header).pins).read() };
        if !pins_in_image(header.cast(), pins, pin_count) || !modes_are_known(pins, pin_count) {
            return Err(LoadError::Pins);
        }

        let reservation = self.pool.reserve(grant_bytes).map_err(LoadError::Pool)?;
        let region = match allocate(grant_bytes as usize) {
            Ok(region) => region,
            Err(err) => {
                self.pool.release(reservation);
                return Err(err);
            }
        };
        self.grant_new_calls += 1;
        let grant = match Grant::new(region, SLAB_BYTES, STACK_BYTES, window_bytes) {
            Ok(grant) => grant,
            Err((_, region)) => {
                free_region(region);
                self.pool.release(reservation);
                return Err(LoadError::BadSplit);
            }
        };
        // The reservation stays in the image. Kill is what releases it.
        let polls = NonNull::new(
            unsafe { dlsym(opened.handle.as_ptr(), POLLS_SYMBOL.as_ptr()) } as *mut AtomicU32,
        );
        let index = id as usize;
        if let Some(old) = self.images[index].take() {
            old.close();
        }
        self.images[index] = Some(Image {
            handle: opened.into_handle(),
            entry: entry_addr,
            polls,
            grant: Some(grant),
            reservation: Some(reservation),
            region: None,
        });
        self.vtables[index] = vtable_for(abi);
        let ctx = if index == self.len {
            self.len += 1;
            self.kernel.register()
        } else {
            self.kernel.ctx_ptr(id)
        };
        unsafe {
            (*ctx).vtable = ptr::addr_of!(self.vtables[index]);
            (*ctx).future = ptr::null_mut();
        }
        // A reused id does not keep the previous image's level or budgets.
        self.kernel.set_level(id, 0);
        self.stuck_budget[index] = None;
        self.switch_budget[index] = None;
        // First poll waits at the back of the queue. `load` does not call the entry.
        self.kernel.enqueue(id);
        Ok(id)
    }

    fn vacant_id(&self) -> Result<u32, LoadError> {
        for index in 0..crate::RECORD_CAP {
            let free = match &self.images[index] {
                None => true,
                Some(image) => image.grant.is_none(),
            };
            if free {
                return Ok(index as u32);
            }
        }
        Err(LoadError::Full)
    }
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        for slot in &mut self.images {
            if let Some(image) = slot.take() {
                image.close();
            }
        }
    }
}

impl Image {
    fn close(self) {
        if let Some(grant) = self.grant {
            let region = match grant.into_region() {
                Ok(region) => region,
                Err(grant) => unsafe { grant.reclaim() },
            };
            free_region(region);
        }
        if let Some(region) = self.region {
            free_region(region);
        }
        unsafe { dlclose(self.handle.as_ptr()) };
    }
}

/// Closes the dylib unless [`Opened::into_handle`] took the pointer.
struct Opened {
    handle: NonNull<c_void>,
    close: bool,
}

impl Opened {
    fn open(path: &CStr) -> Result<Self, LoadError> {
        let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW) };
        let Some(handle) = NonNull::new(handle) else {
            return Err(LoadError::Open);
        };
        Ok(Self {
            handle,
            close: true,
        })
    }

    fn into_handle(mut self) -> NonNull<c_void> {
        self.close = false;
        let handle = self.handle;
        core::mem::forget(self);
        handle
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if self.close {
            unsafe { dlclose(self.handle.as_ptr()) };
        }
    }
}

/// `pin_count` 0 with a null list is inside. Any other `pins` must sit in the image.
fn pins_in_image(header: *const u8, pins: *const PinNeed, count: u16) -> bool {
    if count == 0 && pins.is_null() {
        return true;
    }
    if pins.is_null() {
        return false;
    }
    let Some((lo, hi)) = image_bounds(header) else {
        return false;
    };
    let start = pins as usize;
    let bytes = count as usize * core::mem::size_of::<PinNeed>();
    let Some(end) = start.checked_add(bytes) else {
        return false;
    };
    start >= lo && end <= hi
}

/// Each mode word sets at least one known bit and no other bit. A bitwise or of the known bits is a mask.
fn modes_are_known(pins: *const PinNeed, count: u16) -> bool {
    if count == 0 {
        return true;
    }
    let mut index = 0u16;
    while index < count {
        let mode = unsafe { pins.add(index as usize).read_unaligned().mode };
        if !mode_word_is_known(mode) {
            return false;
        }
        index += 1;
    }
    true
}

fn image_bounds(addr: *const u8) -> Option<(usize, usize)> {
    if addr.is_null() {
        return None;
    }
    let mut info = DlInfo {
        dli_fname: ptr::null(),
        dli_fbase: ptr::null_mut(),
        dli_sname: ptr::null(),
        dli_saddr: ptr::null_mut(),
    };
    if unsafe { dladdr(addr.cast(), &mut info) } == 0 || info.dli_fbase.is_null() {
        return None;
    }
    mach_bounds(info.dli_fbase.cast())
}

/// Mapped span of a Mach-O 64 image. `header` is the slid mach header.
fn mach_bounds(header: *const u8) -> Option<(usize, usize)> {
    if read_u32(header, 0) != 0xfeedfacf {
        return None;
    }
    let ncmds = read_u32(header, 16);
    let sizeofcmds = read_u32(header, 20);
    if ncmds == 0 || ncmds > 256 || sizeofcmds > (1 << 20) {
        return None;
    }
    let mut text_vmaddr = None;
    let mut segs = [(0u64, 0u64); 32];
    let mut nseg = 0usize;
    let mut cmd = unsafe { header.add(32) };
    let cmds_end = unsafe { header.add(32 + sizeofcmds as usize) };
    for _ in 0..ncmds {
        if cmd >= cmds_end {
            return None;
        }
        let cmdsize = read_u32(cmd, 4) as usize;
        if cmdsize < 8 || unsafe { cmd.add(cmdsize) } > cmds_end {
            return None;
        }
        if read_u32(cmd, 0) == 0x19 && cmdsize >= 72 && nseg < segs.len() {
            let vmaddr = read_u64(cmd, 24);
            let vmsize = read_u64(cmd, 32);
            let name = unsafe { core::slice::from_raw_parts(cmd.add(8), 16) };
            if text_vmaddr.is_none() && name.starts_with(b"__TEXT") {
                text_vmaddr = Some(vmaddr);
            }
            if vmsize > 0 {
                segs[nseg] = (vmaddr, vmsize);
                nseg += 1;
            }
        }
        cmd = unsafe { cmd.add(cmdsize) };
    }
    let text = text_vmaddr?;
    let slide = (header as usize).checked_sub(text as usize)?;
    let mut lo = usize::MAX;
    let mut hi = 0usize;
    for slot in segs.iter().take(nseg) {
        let start = slide.checked_add(slot.0 as usize)?;
        let stop = start.checked_add(slot.1 as usize)?;
        lo = lo.min(start);
        hi = hi.max(stop);
    }
    if hi > lo {
        Some((lo, hi))
    } else {
        None
    }
}

fn read_u32(ptr: *const u8, off: usize) -> u32 {
    unsafe { (ptr.add(off) as *const u32).read_unaligned() }
}

fn read_u64(ptr: *const u8, off: usize) -> u64 {
    unsafe { (ptr.add(off) as *const u64).read_unaligned() }
}

fn c_path<'a>(path: &str, buf: &'a mut [u8]) -> Option<&'a CStr> {
    let bytes = path.as_bytes();
    if bytes.len() + 1 > buf.len() || bytes.contains(&0) {
        return None;
    }
    buf[..bytes.len()].copy_from_slice(bytes);
    buf[bytes.len()] = 0;
    CStr::from_bytes_with_nul(&buf[..=bytes.len()]).ok()
}

fn allocate(bytes: usize) -> Result<&'static mut [u8], LoadError> {
    let layout = Layout::from_size_align(bytes, REGION_ALIGN).map_err(|_| LoadError::BadSplit)?;
    let ptr = unsafe { alloc(layout) };
    if ptr.is_null() {
        return Err(LoadError::Pool(AllocError::Exhausted));
    }
    unsafe {
        ptr.write_bytes(0, bytes);
        Ok(core::slice::from_raw_parts_mut(ptr, bytes))
    }
}

fn free_region(region: &'static mut [u8]) {
    let Ok(layout) = Layout::from_size_align(region.len(), REGION_ALIGN) else {
        return;
    };
    unsafe { dealloc(region.as_mut_ptr(), layout) };
}

unsafe fn turn_raw(loader: *mut Loader) -> Option<PollStatus> {
    let id = (*loader).kernel.pop_front()?;
    (*loader).entered_len = 0;
    let status = drive(loader, id, true);
    (*loader).current.store(NO_IMAGE, Ordering::Release);
    (*loader).deadline_armed.store(false, Ordering::Release);
    (*loader).switch_armed.store(false, Ordering::Release);
    tls_set(ptr::null_mut());
    status
}

/// Poll `id`. A qualifying reply `recv` polls the waiter, then `id` again.
///
/// `arm` sets the stuck deadline. A callee and a resumed caller leave that
/// live value in place. The switch deadline stays unarmed for the call,
/// including the caller's resume.
unsafe fn drive(loader: *mut Loader, id: u32, mut arm: bool) -> Option<PollStatus> {
    loop {
        let status = match run_once(loader, id, arm) {
            Err(()) => {
                flush_deferred(loader);
                let kill = (*loader).kill_jump;
                (*loader).kill_jump = false;
                reclaim(loader, id);
                // A blown deadline reclaims this image and the caller that armed
                // it. A kill of the image on the CPU stops at this image. The
                // caller resumes on the time left.
                if kill && (*loader).call_len > 0 {
                    return Some(PollStatus::Pending);
                }
                return None;
            }
            Ok(status) => status,
        };
        arm = false;
        if live_outstanding(loader, id) {
            flush_deferred(loader);
            reclaim(loader, id);
            return Some(status);
        }
        if let Some(waiter) = take_stacked_waiter(loader, id) {
            let frame = push_call(loader, id);
            (*loader).switch_armed.store(false, Ordering::Release);
            let callee = drive(loader, waiter, false);
            pop_call(loader, frame);
            if callee.is_none() {
                // The image on the CPU was reclaimed. The caller that armed the
                // deadline goes with it. A caller that did not arm it is queued.
                let armed = (*loader).armed_by.load(Ordering::Acquire);
                if id == armed {
                    reclaim(loader, id);
                } else {
                    (*loader).kernel.enqueue(id);
                }
                return None;
            }
            continue;
        }
        if let Some(waiter) = take_stacked_lend(loader, id) {
            let frame = push_call(loader, id);
            (*loader).switch_armed.store(false, Ordering::Release);
            let callee = drive(loader, waiter, false);
            drop_lend(loader);
            pop_call(loader, frame);
            if callee.is_none() {
                let armed = (*loader).armed_by.load(Ordering::Acquire);
                if id == armed {
                    reclaim(loader, id);
                } else {
                    (*loader).kernel.enqueue(id);
                }
                return None;
            }
            continue;
        }
        flush_deferred(loader);
        return Some(status);
    }
}

unsafe fn run_once(loader: *mut Loader, id: u32, arm: bool) -> Result<PollStatus, ()> {
    (*loader).deferred_len = 0;
    (*loader).recv_after_send = false;
    (*loader).lend_pending = false;
    if arm {
        arm_clocks(loader, id);
    }
    (*loader).current.store(id, Ordering::Release);
    (*loader).jumped.store(false, Ordering::Release);
    (*loader).entry_calls.fetch_add(1, Ordering::Release);
    let n = (*loader).entered_len as usize;
    if n < (*loader).entered.len() {
        (*loader).entered[n] = id;
        (*loader).entered_len += 1;
    }
    tls_set(loader);
    let (entry, stack, ctx) = image_call(loader, id);
    let code = enter(loader, ptr::addr_of_mut!((*loader).jmp), ctx, stack, entry);
    if (*loader).jumped.load(Ordering::Acquire) {
        Err(())
    } else {
        Ok(status_from(code))
    }
}

unsafe fn push_call(loader: *mut Loader, id: u32) -> CallFrame {
    let frame = CallFrame { id };
    let index = (*loader).call_len as usize;
    (*loader).call_stack[index] = frame;
    (*loader).call_len += 1;
    frame
}

unsafe fn pop_call(loader: *mut Loader, frame: CallFrame) {
    if (*loader).call_len > 0 {
        (*loader).call_len -= 1;
    }
    if (*loader).lend_cycle == frame.id {
        (*loader).kernel.dequeue(frame.id);
        (*loader).lend_cycle = NO_IMAGE;
    }
}

/// The waiter of this poll's one send, when the poll is waiting on a reply.
///
/// The waiter stays off the ready queue. `None` leaves the deferred sends for [`flush_deferred`].
unsafe fn take_stacked_waiter(loader: *mut Loader, caller: u32) -> Option<u32> {
    if !(*loader).recv_after_send || (*loader).deferred_len != 1 {
        return None;
    }
    if (*loader).call_len as usize >= CALL_CAP {
        return None;
    }
    let send = (*loader).deferred[0];
    let ring = ring_mut(loader, send.socket)?;
    let waiter = peek_waiter(ring, send.dest)?;
    if waiter == caller
        || on_call_stack(loader, waiter)
        || (*loader).kernel.queue().contains(&waiter)
    {
        return None;
    }
    let taken = take_waiter(
        &mut (*ring).recv_waiters,
        &mut (*ring).recv_len,
        Some(waiter),
    )?;
    (*loader).deferred_len = 0;
    (*loader).recv_after_send = false;
    Some(taken)
}

/// Owner query, owner lend, or the callee reading the held span.
unsafe fn lend_call(
    loader: *mut Loader,
    id: u32,
    callee: u32,
    len: u32,
    out: *mut LendSpan,
) -> i32 {
    if (*loader).held_lend.live && (*loader).held_lend.callee == id {
        if len > (*loader).held_lend.len || out.is_null() {
            return -1;
        }
        (*out).ptr = (*loader).held_lend.ptr;
        (*out).len = len;
        return 0;
    }
    if callee == KERNEL_ID {
        if len == 0 {
            let Some(grant) = grant_of(loader, id) else {
                return -1;
            };
            let (ptr, window) = grant.window();
            if window == 0 || out.is_null() {
                return -1;
            }
            (*out).ptr = ptr;
            (*out).len = window as u32;
            return 0;
        }
        write_null_span(out);
        return -1;
    }
    let Some(grant) = grant_of(loader, id) else {
        return -1;
    };
    let (ptr, window) = grant.window();
    if len as usize > window || len == 0 {
        return -1;
    }
    if callee != id && image_live(loader, callee) && on_call_stack(loader, callee) {
        // The waiter is already the caller above this poll. Do not push, and
        // do not keep the pointer. Append it once so the pop can run it once.
        if !(*loader).kernel.queue().contains(&callee) {
            (*loader).kernel.enqueue(callee);
            (*loader).lend_cycle = callee;
        }
        return PollStatus::Pending as i32;
    }
    if callee == id
        || !image_live(loader, callee)
        || (*loader).kernel.queue().contains(&callee)
        || (*loader).call_len as usize >= CALL_CAP
    {
        return -1;
    }
    if (*loader).current.load(Ordering::Acquire) != id {
        return -1;
    }
    grant.set_lent(len);
    (*loader).held_lend = HeldLend {
        owner: id,
        callee,
        ptr,
        len,
        live: true,
    };
    (*loader).lend_pending = true;
    PollStatus::Pending as i32
}

unsafe fn grant_of(loader: *mut Loader, id: u32) -> Option<&'static Grant> {
    let grant = (*loader).images.get(id as usize)?.as_ref()?.grant.as_ref()?;
    Some(&*(grant as *const Grant))
}

unsafe fn image_live(loader: *mut Loader, id: u32) -> bool {
    (*loader)
        .images
        .get(id as usize)
        .and_then(|slot| slot.as_ref())
        .is_some_and(|image| image.grant.is_some())
}

unsafe fn write_null_span(out: *mut LendSpan) {
    if !out.is_null() {
        (*out).ptr = ptr::null_mut();
        (*out).len = 0;
    }
}

/// The callee of this poll's lend, when the length fit and that image is parked.
unsafe fn take_stacked_lend(loader: *mut Loader, caller: u32) -> Option<u32> {
    if !(*loader).lend_pending || !(*loader).held_lend.live {
        return None;
    }
    if (*loader).call_len as usize >= CALL_CAP {
        return None;
    }
    let waiter = (*loader).held_lend.callee;
    if (*loader).held_lend.owner != caller
        || waiter == caller
        || on_call_stack(loader, waiter)
        || (*loader).kernel.queue().contains(&waiter)
    {
        return None;
    }
    (*loader).lend_pending = false;
    Some(waiter)
}

/// The callee poll has returned. The pointer does not outlive it.
unsafe fn drop_lend(loader: *mut Loader) {
    let owner = (*loader).held_lend.owner;
    (*loader).held_lend.live = false;
    (*loader).held_lend.ptr = ptr::null_mut();
    (*loader).held_lend.len = 0;
    (*loader).lend_pending = false;
    if owner != NO_IMAGE {
        if let Some(grant) = (*loader).images[owner as usize]
            .as_ref()
            .and_then(|image| image.grant.as_ref())
        {
            grant.set_lent(0);
        }
    }
}

unsafe fn on_call_stack(loader: *mut Loader, id: u32) -> bool {
    let n = (*loader).call_len as usize;
    (&(*loader).call_stack)[..n]
        .iter()
        .any(|frame| frame.id == id)
}

unsafe fn peek_waiter(ring: *const Ring, dest: Option<u32>) -> Option<u32> {
    let n = (*ring).recv_len as usize;
    match dest {
        None => (n > 0).then_some((*ring).recv_waiters[0]),
        Some(id) => (&(*ring).recv_waiters)[..n]
            .iter()
            .copied()
            .find(|waiter| *waiter == id),
    }
}

/// Append every waiter this poll sent to and did not stack.
///
/// A waiter already on the call stack, including the image on the CPU, is not
/// appended. The caller resume copies the datagram that was left in the ring.
unsafe fn flush_deferred(loader: *mut Loader) {
    let n = (*loader).deferred_len as usize;
    (*loader).deferred_len = 0;
    (*loader).recv_after_send = false;
    for send in (&(*loader).deferred)[..n].iter().copied() {
        let Some(ring) = ring_mut(loader, send.socket) else {
            continue;
        };
        if let Some(waiter) =
            take_waiter(&mut (*ring).recv_waiters, &mut (*ring).recv_len, send.dest)
        {
            let current = (*loader).current.load(Ordering::Acquire);
            if waiter != current && !on_call_stack(loader, waiter) {
                (*loader).kernel.enqueue(waiter);
            }
        }
    }
}

fn image_send_defers(loader: *mut Loader, sender: u32, park_on_full: bool) -> bool {
    if !park_on_full {
        return false;
    }
    unsafe {
        (*loader).current.load(Ordering::Acquire) == sender
            && (*loader).jmp_armed.load(Ordering::Acquire)
    }
}

fn note_reply_recv(loader: *mut Loader, id: u32) {
    unsafe {
        if (*loader).deferred_len > 0 && (*loader).current.load(Ordering::Acquire) == id {
            (*loader).recv_after_send = true;
        }
    }
}

unsafe fn image_call(
    loader: *mut Loader,
    id: u32,
) -> (extern "C" fn(*mut AppCtx) -> i32, *mut u8, *mut AppCtx) {
    let image = (*loader).images[id as usize]
        .as_ref()
        .expect("queued id is loaded");
    let entry = core::mem::transmute::<usize, extern "C" fn(*mut AppCtx) -> i32>(image.entry);
    let stack = image
        .grant
        .as_ref()
        .expect("queued id is live")
        .initial_stack_pointer();
    let ctx = (*loader).kernel.ctx_ptr(id);
    (entry, stack, ctx)
}

/// Arm the stuck deadline, and the switch deadline when this image has one.
unsafe fn arm_clocks(loader: *mut Loader, id: u32) {
    let now = (*loader).kernel.now();
    let stuck = (*loader).stuck_budget[id as usize].unwrap_or((*loader).poll_budget_us);
    (*loader)
        .poll_deadline
        .store(now.saturating_add(stuck), Ordering::Release);
    (*loader).deadline_armed.store(true, Ordering::Release);
    (*loader).armed_by.store(id, Ordering::Release);
    match (*loader).switch_budget[id as usize] {
        Some(us) => {
            (*loader).switch_armed.store(true, Ordering::Release);
            (*loader)
                .switch_deadline
                .store(now.saturating_add(us), Ordering::Release);
        }
        None => (*loader).switch_armed.store(false, Ordering::Release),
    }
}

/// Save the kernel context, then run `entry` on `stack`.
/// A due stuck budget `siglongjmp`s back to the `sigsetjmp` below.
#[inline(never)]
unsafe fn enter(
    loader: *mut Loader,
    jmp: *mut JmpBuf,
    ctx: *mut AppCtx,
    stack: *mut u8,
    entry: extern "C" fn(*mut AppCtx) -> i32,
) -> i32 {
    (*loader).active_jmp.store(jmp as usize, Ordering::Release);
    core::sync::atomic::compiler_fence(Ordering::SeqCst);
    let rc = sigsetjmp(jmp, 1);
    core::sync::atomic::compiler_fence(Ordering::SeqCst);
    if rc != 0 {
        (*loader).jmp_armed.store(false, Ordering::Release);
        (*loader).jumped.store(true, Ordering::Release);
        // siglongjmp skips the handler's depth decrement.
        HANDLER_DEPTH.fetch_sub(1, Ordering::Relaxed);
        return PollStatus::Pending as i32;
    }
    (*loader).jmp_armed.store(true, Ordering::Release);
    let code = call_on_stack(ctx, stack, entry);
    (*loader).jmp_armed.store(false, Ordering::Release);
    code
}

fn status_from(code: i32) -> PollStatus {
    if code == PollStatus::Ready as i32 {
        PollStatus::Ready
    } else {
        PollStatus::Pending
    }
}

unsafe extern "C" {
    fn sigsetjmp(buf: *mut JmpBuf, savemask: c_int) -> c_int;
    fn siglongjmp(buf: *mut JmpBuf, val: c_int) -> !;
    fn call_on_stack(
        ctx: *mut AppCtx,
        stack: *mut u8,
        entry: extern "C" fn(*mut AppCtx) -> i32,
    ) -> i32;
    fn pthread_key_create(
        key: *mut usize,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn pthread_setspecific(key: usize, value: *const c_void) -> c_int;
    fn pthread_getspecific(key: usize) -> *mut c_void;
}

fn tls_key() -> usize {
    static STATE: AtomicU8 = AtomicU8::new(0);
    static KEY: AtomicUsize = AtomicUsize::new(0);
    if STATE
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let mut key = 0usize;
        unsafe { pthread_key_create(&mut key, None) };
        KEY.store(key, Ordering::Release);
        STATE.store(2, Ordering::Release);
    } else {
        while STATE.load(Ordering::Acquire) != 2 {
            core::hint::spin_loop();
        }
    }
    KEY.load(Ordering::Acquire)
}

fn tls_set(loader: *mut Loader) {
    unsafe { pthread_setspecific(tls_key(), loader.cast()) };
}

/// Clears the loader pointer if `with_current`'s body unwinds.
struct TlsReset;

impl Drop for TlsReset {
    fn drop(&mut self) {
        tls_set(ptr::null_mut());
    }
}

fn tls_get() -> *mut Loader {
    unsafe { pthread_getspecific(tls_key()).cast() }
}

const EMPTY_VTABLE: Vtable = Vtable {
    alloc: v_alloc,
    free: v_free,
    sleep: v_sleep,
    abi_version: v_abi,
    open: v_open,
    send: v_send,
    recv: v_recv,
    close: v_close,
    lend: v_lend,
    pin_leased: None,
    pin_set_level: None,
    pin_listen: None,
    pin_level: None,
    pin_remove: None,
    pin_set_period: None,
    pin_set_pulse: None,
};

fn vtable_for(abi: u16) -> Vtable {
    let mut table = EMPTY_VTABLE;
    table.pin_leased = pin_entry(abi, PIN_CALL_ABI, v_pin_leased);
    table.pin_set_level = pin_entry(abi, PIN_CALL_ABI, v_pin_set_level);
    table.pin_listen = pin_entry(abi, PIN_CALL_ABI, v_pin_listen);
    table.pin_level = pin_entry(abi, PIN_CALL_ABI, v_pin_level);
    table.pin_remove = pin_entry(abi, PIN_CALL_ABI, v_pin_remove);
    table.pin_set_period = pin_entry(abi, PIN_CALL_ABI, v_pin_set_period);
    table.pin_set_pulse = pin_entry(abi, PIN_CALL_ABI, v_pin_set_pulse);
    table
}

extern "C" fn v_alloc(ctx: *mut AppCtx, size: u32, align: u32) -> *mut u8 {
    with_grant(ctx, |grant| grant.alloc_bytes(size, align)).unwrap_or(ptr::null_mut())
}

extern "C" fn v_free(ctx: *mut AppCtx, ptr: *mut u8) -> i32 {
    with_grant(ctx, |grant| grant.free_bytes(ptr)).unwrap_or(-1)
}

extern "C" fn v_sleep(ctx: *mut AppCtx, us: u32) -> i32 {
    let loader = tls_get();
    if loader.is_null() {
        return -1;
    }
    unsafe { (*loader).kernel.sleep(ctx, us) }
}

extern "C" fn v_open(ctx: *mut AppCtx, kind: u32, name: *const u8, name_len: u32, cap: u32) -> i32 {
    let loader = tls_get();
    if loader.is_null() || name.is_null() {
        return -1;
    }
    let Some(id) = (unsafe { (*loader).kernel.index_of(ctx) }) else {
        return -1;
    };
    if name_len as usize > NAME_CAP {
        return SOCK_BAD_NAME;
    }
    let bytes = unsafe { core::slice::from_raw_parts(name, name_len as usize) };
    unsafe { open_ring(loader, id as u32, kind, bytes, cap) }
}

extern "C" fn v_send(ctx: *mut AppCtx, socket: i32, bytes: *const u8, len: u32, dest: i32) -> i32 {
    let loader = tls_get();
    if loader.is_null() || (bytes.is_null() && len > 0) {
        return -1;
    }
    let Some(id) = (unsafe { (*loader).kernel.index_of(ctx) }) else {
        return -1;
    };
    let dest = if dest < 0 { None } else { Some(dest as u32) };
    unsafe { socket_send(loader, id as u32, socket, bytes, len, dest, true) }
}

extern "C" fn v_recv(
    ctx: *mut AppCtx,
    socket: i32,
    bytes: *mut u8,
    len: u32,
    sender: *mut u32,
) -> i32 {
    let loader = tls_get();
    if loader.is_null() || (bytes.is_null() && len > 0) {
        return -1;
    }
    let Some(id) = (unsafe { (*loader).kernel.index_of(ctx) }) else {
        return -1;
    };
    unsafe { socket_recv(loader, id as u32, socket, bytes, len, sender) }
}

extern "C" fn v_pin_leased(_ctx: *mut AppCtx, _index: u32, _out: *mut u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_pin_set_level(_ctx: *mut AppCtx, _index: u32, _level: u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_pin_listen(_ctx: *mut AppCtx, _index: u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_pin_level(_ctx: *mut AppCtx, _index: u32, _out: *mut u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_pin_remove(_ctx: *mut AppCtx, _index: u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_pin_set_period(_ctx: *mut AppCtx, _index: u32, _period_us: u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_pin_set_pulse(_ctx: *mut AppCtx, _index: u32, _pulse_us: u32) -> i32 {
    PIN_UNAVAILABLE
}

extern "C" fn v_lend(ctx: *mut AppCtx, callee: u32, len: u32, out: *mut LendSpan) -> i32 {
    let loader = tls_get();
    if loader.is_null() || ctx.is_null() {
        return -1;
    }
    let Some(id) = (unsafe { (*loader).kernel.index_of(ctx) }) else {
        return -1;
    };
    unsafe { lend_call(loader, id as u32, callee, len, out) }
}

extern "C" fn v_close(ctx: *mut AppCtx, socket: i32) -> i32 {
    let loader = tls_get();
    if loader.is_null() {
        return -1;
    }
    let Some(id) = (unsafe { (*loader).kernel.index_of(ctx) }) else {
        return -1;
    };
    unsafe { socket_close(loader, id as u32, socket) }
}

/// Share an existing ring of the same name, kind, and cap. A bad cap checks out nothing.
unsafe fn open_ring(loader: *mut Loader, holder: u32, kind: u32, name: &[u8], cap: u32) -> i32 {
    if holder as usize >= crate::RECORD_CAP {
        return -1;
    }
    if name.is_empty() || name.contains(&0) {
        return SOCK_BAD_NAME;
    }
    let datagram = kind == SocketKind::Datagram as u32;
    let stream = kind == SocketKind::Stream as u32;
    let event = kind == SocketKind::KernelEvent as u32;
    if !datagram && !stream && !event {
        return SOCK_BAD_CAP;
    }
    let cap_kind = cap >> 16;
    let limit = cap & 0xFFFF;
    let byte_cap = match cap_kind {
        0 => false,
        1 => true,
        _ => return SOCK_BAD_CAP,
    };
    let paired = (byte_cap && stream) || (!byte_cap && (datagram || event));
    if !paired || limit == 0 {
        return SOCK_BAD_CAP;
    }
    if byte_cap {
        if limit > BYTE_CAP {
            return SOCK_BAD_CAP;
        }
    } else if limit > PACKET_CAP {
        return SOCK_BAD_CAP;
    }
    let slots = if byte_cap { PACKET_CAP } else { limit };
    let rings = &mut (*loader).rings;
    for index in 0..rings.len() {
        let Some(ring) = rings[index].as_mut() else {
            continue;
        };
        let stored = &ring.name[..ring.name_len as usize];
        if stored != name {
            continue;
        }
        if ring.kind != kind || ring.byte_cap != byte_cap || ring.limit != limit {
            return SOCK_BAD_CAP;
        }
        if ring.closed {
            if ring.count != 0 || ring.recv_len != 0 || ring.send_len != 0 || ring.handles != 0 {
                return -1;
            }
            ring.closed = false;
            ring.holders = [0; crate::RECORD_CAP];
            ring.drops = 0;
            ring.held_bytes = 0;
        }
        if ring.kind == SocketKind::KernelEvent as u32 {
            let bound = ring.holders.iter().position(|count| *count > 0);
            if bound.is_some() && bound != Some(holder as usize) {
                return SOCK_BAD_CAP;
            }
        }
        ring.holders[holder as usize] = ring.holders[holder as usize].saturating_add(1);
        ring.handles = ring.handles.saturating_add(1);
        return index as i32;
    }
    let Some(index) = rings.iter().position(|slot| slot.is_none()) else {
        return -1;
    };
    let mut stored = [0u8; NAME_CAP];
    stored[..name.len()].copy_from_slice(name);
    let mut holders = [0u8; crate::RECORD_CAP];
    holders[holder as usize] = 1;
    rings[index] = Some(Ring {
        name: stored,
        name_len: name.len() as u8,
        kind,
        byte_cap,
        limit,
        slots,
        held_bytes: 0,
        held: [Held {
            ptr: ptr::null_mut(),
            len: 0,
            off: 0,
            sender: 0,
            deadline: None,
        }; DEPTH_CAP as usize],
        head: 0,
        count: 0,
        recv_waiters: [0; RING_CAP],
        recv_len: 0,
        send_waiters: [0; RING_CAP],
        send_len: 0,
        drops: 0,
        handles: 1,
        holders,
        closed: false,
    });
    index as i32
}

const HELD_NONE: Held = Held {
    ptr: ptr::null_mut(),
    len: 0,
    off: 0,
    sender: 0,
    deadline: None,
};

/// Copy into one packet and append one `recv` waiter. `dest` names that waiter.
/// `None` appends the oldest. A full ring parks `sender` only when `park_on_full` is set.
/// A stream of zero bytes checks out nothing and wakes nobody.
/// An image `send` on a kernel-event socket is refused. `try_send` is the only writer.
unsafe fn socket_send(
    loader: *mut Loader,
    sender: u32,
    socket: i32,
    bytes: *const u8,
    len: u32,
    dest: Option<u32>,
    park_on_full: bool,
) -> i32 {
    let Some(ring) = ring_mut(loader, socket) else {
        return -1;
    };
    let kind = (*ring).kind;
    let event = kind == SocketKind::KernelEvent as u32;
    if kind != SocketKind::Datagram as u32 && kind != SocketKind::Stream as u32 && !event {
        return -1;
    }
    if event && park_on_full {
        return SOCK_BAD_CAP;
    }
    if (*ring).closed {
        return SOCK_CLOSED;
    }
    if (*ring).byte_cap {
        return byte_send(loader, ring, sender, socket, bytes, len, dest, park_on_full);
    }
    if len as usize > PACKET_BYTES {
        return SOCK_TOO_BIG;
    }
    if u32::from((*ring).count) >= (*ring).limit {
        if park_on_full {
            push_waiter(&mut (*ring).send_waiters, &mut (*ring).send_len, sender);
            return SOCK_PENDING;
        }
        (*ring).drops = (*ring).drops.saturating_add(1);
        return SOCK_FULL;
    }
    let packet = match (*loader).packets.checkout(len as usize) {
        Ok(packet) => packet,
        Err(_) => return -1,
    };
    if len > 0 {
        ptr::copy_nonoverlapping(bytes, packet, len as usize);
    }
    let deadline = if kind == SocketKind::Datagram as u32 && !ring_is_live(ring) {
        (*loader)
            .datagram_timeout_us
            .map(|us| (*loader).kernel.now().saturating_add(us))
    } else {
        None
    };
    push_held(
        ring,
        Held {
            ptr: packet,
            len: len as u16,
            off: 0,
            sender,
            deadline,
        },
    );
    (*ring).held_bytes = (*ring).held_bytes.saturating_add(len);
    if image_send_defers(loader, sender, park_on_full) && (*loader).deferred_len < DEFER_CAP as u8 {
        let n = (*loader).deferred_len as usize;
        (*loader).deferred[n] = DeferredSend { socket, dest };
        (*loader).deferred_len += 1;
    } else if let Some(waiter) = take_waiter(&mut (*ring).recv_waiters, &mut (*ring).recv_len, dest)
    {
        (*loader).kernel.enqueue(waiter);
    }
    len as i32
}

/// Copy stream bytes until `len` or the byte cap. A full cap parks an image send.
/// `try_send` copies the chunk only when the whole chunk fits.
unsafe fn byte_send(
    loader: *mut Loader,
    ring: *mut Ring,
    sender: u32,
    socket: i32,
    bytes: *const u8,
    len: u32,
    dest: Option<u32>,
    park_on_full: bool,
) -> i32 {
    if len == 0 {
        return 0;
    }
    if !park_on_full && (*ring).held_bytes.saturating_add(len) > (*ring).limit {
        (*ring).drops = (*ring).drops.saturating_add(1);
        return SOCK_FULL;
    }
    if !park_on_full {
        let Some(extra) = packets_needed(ring, sender, len) else {
            return -1;
        };
        if (*loader).packets.free_count() < extra {
            return -1;
        }
    }
    let copied = copy_bytes(loader, ring, sender, bytes, len);
    if copied > 0 {
        if image_send_defers(loader, sender, park_on_full)
            && (*loader).deferred_len < DEFER_CAP as u8
        {
            let n = (*loader).deferred_len as usize;
            (*loader).deferred[n] = DeferredSend { socket, dest };
            (*loader).deferred_len += 1;
        } else if let Some(waiter) =
            take_waiter(&mut (*ring).recv_waiters, &mut (*ring).recv_len, dest)
        {
            (*loader).kernel.enqueue(waiter);
        }
    }
    if copied < len && park_on_full {
        if copied > 0 || (*ring).held_bytes >= (*ring).limit {
            push_waiter(&mut (*ring).send_waiters, &mut (*ring).send_len, sender);
            if copied == 0 {
                return SOCK_PENDING;
            }
            return copied as i32;
        }
        return -1;
    }
    if copied == 0 && len > 0 {
        return -1;
    }
    copied as i32
}

/// Packets a byte-cap copy of `len` still needs. `None` when the ring has no slot left.
unsafe fn packets_needed(ring: *mut Ring, sender: u32, len: u32) -> Option<usize> {
    let space = tail_space(ring, sender);
    let extra = if (len as usize) <= space {
        0
    } else {
        (len as usize - space).div_ceil(PACKET_BYTES)
    };
    let used = (*ring).count as usize + extra;
    if used > (*ring).slots as usize {
        None
    } else {
        Some(extra)
    }
}

/// Free bytes in the tail packet when that packet belongs to `sender`.
unsafe fn tail_space(ring: *mut Ring, sender: u32) -> usize {
    if (*ring).count == 0 {
        return 0;
    }
    let slots = (*ring).slots as usize;
    let index = ((*ring).head as usize + (*ring).count as usize - 1) % slots;
    if (*ring).held[index].sender != sender {
        return 0;
    }
    PACKET_BYTES.saturating_sub((*ring).held[index].len as usize)
}

unsafe fn append_tail(ring: *mut Ring, src: *const u8, n: u32) {
    let slots = (*ring).slots as usize;
    let index = ((*ring).head as usize + (*ring).count as usize - 1) % slots;
    let off = (*ring).held[index].len as usize;
    ptr::copy_nonoverlapping(src, (*ring).held[index].ptr.add(off), n as usize);
    (*ring).held[index].len += n as u16;
    (*ring).held_bytes += n;
}

/// Copy up to `len` bytes. Stops at the cap, a full slot list, or an empty pool.
unsafe fn copy_bytes(
    loader: *mut Loader,
    ring: *mut Ring,
    sender: u32,
    bytes: *const u8,
    len: u32,
) -> u32 {
    let mut copied = 0u32;
    while copied < len {
        if (*ring).held_bytes >= (*ring).limit {
            break;
        }
        let room = (*ring).limit - (*ring).held_bytes;
        let take = room.min(len - copied);
        let space = tail_space(ring, sender) as u32;
        if space > 0 {
            let n = space.min(take);
            append_tail(ring, bytes.add(copied as usize), n);
            copied += n;
            continue;
        }
        if (*ring).count as u32 >= (*ring).slots || take == 0 {
            break;
        }
        let n = (PACKET_BYTES as u32).min(take);
        let packet = match (*loader).packets.checkout(n as usize) {
            Ok(packet) => packet,
            Err(_) => break,
        };
        ptr::copy_nonoverlapping(bytes.add(copied as usize), packet, n as usize);
        push_held(
            ring,
            Held {
                ptr: packet,
                len: n as u16,
                off: 0,
                sender,
                deadline: None,
            },
        );
        (*ring).held_bytes += n;
        copied += n;
    }
    copied
}

/// Copy out of the ring. An empty ring records `id` and stays pending.
/// A datagram returns one packet. A stream returns the bytes on hand, which may be shorter than `len`.
unsafe fn socket_recv(
    loader: *mut Loader,
    id: u32,
    socket: i32,
    bytes: *mut u8,
    len: u32,
    sender: *mut u32,
) -> i32 {
    let Some(ring) = ring_mut(loader, socket) else {
        return -1;
    };
    if ring_is_live(ring) {
        return take_live(loader, id, bytes, len, sender);
    }
    if (*ring).kind == SocketKind::Stream as u32 {
        return stream_recv(loader, ring, id, bytes, len, sender);
    }
    if (*ring).kind != SocketKind::Datagram as u32 && (*ring).kind != SocketKind::KernelEvent as u32
    {
        return -1;
    }
    if (*ring).closed {
        return SOCK_CLOSED;
    }
    let Some(held) = pop_held(ring) else {
        push_waiter(&mut (*ring).recv_waiters, &mut (*ring).recv_len, id);
        note_reply_recv(loader, id);
        return SOCK_PENDING;
    };
    let n = core::cmp::min(held.len as usize, len as usize);
    if n > 0 {
        ptr::copy_nonoverlapping(held.ptr, bytes, n);
    }
    if !sender.is_null() {
        sender.write(held.sender);
    }
    (*ring).held_bytes = (*ring).held_bytes.saturating_sub(u32::from(held.len));
    (*loader).packets.release(held.ptr);
    if let Some(waiter) = pop_waiter(&mut (*ring).send_waiters, &mut (*ring).send_len) {
        (*loader).kernel.enqueue(waiter);
    }
    n as i32
}

/// Copy the bytes a stream holds, up to `len`. An empty ring records `id` and stays pending.
/// Each packet that this finishes goes back to the pool.
unsafe fn stream_recv(
    loader: *mut Loader,
    ring: *mut Ring,
    id: u32,
    bytes: *mut u8,
    len: u32,
    sender: *mut u32,
) -> i32 {
    if (*ring).closed {
        return SOCK_CLOSED;
    }
    if (*ring).count == 0 {
        push_waiter(&mut (*ring).recv_waiters, &mut (*ring).recv_len, id);
        note_reply_recv(loader, id);
        return SOCK_PENDING;
    };
    let mut copied = 0usize;
    let mut stamped = 0u32;
    let want = len as usize;
    while copied < want && (*ring).count > 0 {
        let slots = (*ring).slots as usize;
        let index = (*ring).head as usize % slots;
        let packet = (*ring).held[index].ptr;
        let packet_len = (*ring).held[index].len as usize;
        let off = (*ring).held[index].off as usize;
        let sender_id = (*ring).held[index].sender;
        let n = core::cmp::min(packet_len.saturating_sub(off), want - copied);
        if copied == 0 {
            stamped = sender_id;
        }
        if n > 0 {
            ptr::copy_nonoverlapping(packet.add(off), bytes.add(copied), n);
            (*ring).held[index].off = (off + n) as u16;
            copied += n;
            (*ring).held_bytes = (*ring).held_bytes.saturating_sub(n as u32);
        }
        if off + n >= packet_len {
            let Some(done) = pop_held(ring) else {
                break;
            };
            (*loader).packets.release(done.ptr);
        }
    }
    if copied > 0 {
        if let Some(waiter) = pop_waiter(&mut (*ring).send_waiters, &mut (*ring).send_len) {
            (*loader).kernel.enqueue(waiter);
        }
    }
    if !sender.is_null() {
        sender.write(stamped);
    }
    copied as i32
}

/// Drop one image's handle. An empty ring with no holder outside the recv list closes and wakes those waiters.
unsafe fn socket_close(loader: *mut Loader, image: u32, socket: i32) -> i32 {
    let Some(ring) = ring_mut(loader, socket) else {
        return -1;
    };
    let _ = take_waiter(
        &mut (*ring).recv_waiters,
        &mut (*ring).recv_len,
        Some(image),
    );
    let _ = take_waiter(
        &mut (*ring).send_waiters,
        &mut (*ring).send_len,
        Some(image),
    );
    if (image as usize) < (*ring).holders.len() && (*ring).holders[image as usize] > 0 {
        (*ring).holders[image as usize] -= 1;
        (*ring).handles = (*ring).handles.saturating_sub(1);
    }
    if (*ring).closed || (*ring).count != 0 || holder_outside_recv(ring) {
        return 0;
    }
    seal_ring(loader, ring);
    0
}

/// Mark the ring closed and append every parked peer. The ring is already empty.
unsafe fn seal_ring(loader: *mut Loader, ring: *mut Ring) {
    if (*ring).closed {
        return;
    }
    (*ring).closed = true;
    let mut wake = [0u32; RING_CAP * 2];
    let mut n = 0;
    while let Some(id) = pop_waiter(&mut (*ring).recv_waiters, &mut (*ring).recv_len) {
        wake[n] = id;
        n += 1;
    }
    while let Some(id) = pop_waiter(&mut (*ring).send_waiters, &mut (*ring).send_len) {
        wake[n] = id;
        n += 1;
    }
    for id in wake[..n].iter().copied() {
        (*loader).kernel.enqueue(id);
    }
}

/// Give datagrams with no deadline the board timeout, measured from now.
unsafe fn stamp_datagrams(loader: *mut Loader) {
    let Some(us) = (*loader).datagram_timeout_us else {
        return;
    };
    let deadline = (*loader).kernel.now().saturating_add(us);
    for slot in 0..RING_CAP {
        let Some(ring) = (*loader).rings[slot].as_mut() else {
            continue;
        };
        let ring = ring as *mut Ring;
        if (*ring).kind != SocketKind::Datagram as u32 || ring_is_live(ring) {
            continue;
        }
        let slots = (*ring).slots as usize;
        let count = (*ring).count as usize;
        let head = (*ring).head as usize;
        for step in 0..count {
            let index = (head + step) % slots;
            if (*ring).held[index].deadline.is_none() {
                (*ring).held[index].deadline = Some(deadline);
            }
        }
    }
}

/// Return datagrams whose sit-time has passed. An empty ring closes and wakes a parked peer.
unsafe fn expire_datagrams(loader: *mut Loader) {
    let now = (*loader).kernel.now();
    for slot in 0..RING_CAP {
        let Some(ring) = (*loader).rings[slot].as_mut() else {
            continue;
        };
        let ring = ring as *mut Ring;
        if (*ring).kind != SocketKind::Datagram as u32 || (*ring).closed || ring_is_live(ring) {
            continue;
        }
        let count = (*ring).count;
        let mut kept = [HELD_NONE; DEPTH_CAP as usize];
        let mut keep = 0usize;
        let mut released = false;
        for _ in 0..count {
            let Some(held) = pop_held(ring) else {
                break;
            };
            if held.deadline.is_some_and(|deadline| now >= deadline) {
                (*loader).packets.release(held.ptr);
                (*ring).held_bytes = (*ring).held_bytes.saturating_sub(u32::from(held.len));
                released = true;
            } else {
                kept[keep] = held;
                keep += 1;
            }
        }
        for held in kept.into_iter().take(keep) {
            push_held(ring, held);
        }
        if released && (*ring).count == 0 {
            seal_ring(loader, ring);
        }
    }
}

/// True when an image still holds a handle and is not parked in `recv`.
unsafe fn holder_outside_recv(ring: *mut Ring) -> bool {
    let holders = (*ring).holders;
    let n = (*ring).recv_len as usize;
    let waiters = (*ring).recv_waiters;
    holders
        .iter()
        .enumerate()
        .any(|(index, count)| *count > 0 && !waiters[..n].contains(&(index as u32)))
}

unsafe fn ring_mut(loader: *mut Loader, socket: i32) -> Option<*mut Ring> {
    if socket < 0 || socket as usize >= RING_CAP {
        return None;
    }
    (*loader).rings[socket as usize]
        .as_mut()
        .map(|ring| ring as *mut Ring)
}

unsafe fn push_held(ring: *mut Ring, held: Held) {
    let slots = (*ring).slots as usize;
    let index = ((*ring).head as usize + (*ring).count as usize) % slots;
    (*ring).held[index] = held;
    (*ring).count += 1;
}

unsafe fn pop_held(ring: *mut Ring) -> Option<Held> {
    if (*ring).count == 0 {
        return None;
    }
    let slots = (*ring).slots as usize;
    let index = (*ring).head as usize % slots;
    let held = (*ring).held[index];
    (*ring).held[index] = HELD_NONE;
    (*ring).head = (((*ring).head as usize + 1) % slots) as u8;
    (*ring).count -= 1;
    Some(held)
}

fn push_waiter(list: &mut [u32], len: &mut u8, id: u32) {
    if list[..*len as usize].contains(&id) {
        return;
    }
    if *len as usize >= list.len() {
        return;
    }
    list[*len as usize] = id;
    *len += 1;
}

fn pop_waiter(list: &mut [u32], len: &mut u8) -> Option<u32> {
    take_waiter(list, len, None)
}

/// `dest` removes that id. `None` removes the oldest.
fn take_waiter(list: &mut [u32], len: &mut u8, dest: Option<u32>) -> Option<u32> {
    let n = *len as usize;
    let index = match dest {
        None => (n > 0).then_some(0)?,
        Some(id) => list[..n].iter().position(|waiter| *waiter == id)?,
    };
    let id = list[index];
    list.copy_within(index + 1..n, index);
    *len -= 1;
    Some(id)
}

extern "C" fn v_abi(ctx: *mut AppCtx) -> u16 {
    let loader = tls_get();
    if loader.is_null() {
        return 0;
    }
    if unsafe { (*loader).kernel.index_of(ctx).is_none() } {
        return 0;
    }
    ABI_VERSION
}

fn with_grant<R>(ctx: *mut AppCtx, body: impl FnOnce(&Grant) -> R) -> Option<R> {
    let loader = tls_get();
    if loader.is_null() || ctx.is_null() {
        return None;
    }
    unsafe {
        let id = (*ctx).id as usize;
        if id >= (*loader).kernel.len {
            return None;
        }
        let live = (*loader).kernel.ctx_ptr(id as u32);
        if (*ctx).generation != (*live).generation {
            return None;
        }
        if (*loader).kernel.index_of(ctx) != Some(id) {
            return None;
        }
        let grant = (*loader).images[id].as_ref()?.grant.as_ref()?;
        Some(body(grant))
    }
}

static ADVANCE_US: AtomicU64 = AtomicU64::new(0);
static KILL_ID: AtomicU32 = AtomicU32::new(NO_IMAGE);
static RELEASE_FLAG: AtomicUsize = AtomicUsize::new(0);
static NOTE_FLAG: AtomicUsize = AtomicUsize::new(0);
static CLOCK_VIEW: AtomicUsize = AtomicUsize::new(0);
static LEND_VIEW: AtomicUsize = AtomicUsize::new(0);
static PREEMPT_ACKS: AtomicU32 = AtomicU32::new(0);

const WAKE_NAME_CAP: usize = 32;
const WAKE_BYTES_CAP: usize = 16;
static WAKE_NAME: [AtomicU8; WAKE_NAME_CAP] = [const { AtomicU8::new(0) }; WAKE_NAME_CAP];
static WAKE_BYTES: [AtomicU8; WAKE_BYTES_CAP] = [const { AtomicU8::new(0) }; WAKE_BYTES_CAP];
static WAKE_NAME_LEN: AtomicU32 = AtomicU32::new(0);
static WAKE_BYTES_LEN: AtomicU32 = AtomicU32::new(0);

/// Grant counters sampled on the image thread while a lend is in progress.
pub struct LendView {
    pub owner_window: AtomicU32,
    pub owner_lent: AtomicU32,
    pub callee_lent: AtomicU32,
    pub callee_slab: AtomicU32,
    pub reserved: AtomicU32,
}

/// Raise the timer signal and sample the lend that is in progress.
pub fn timer_signal_lend(thread: u64, view: *mut LendView) {
    LEND_VIEW.store(view as usize, Ordering::SeqCst);
    timer_signal_note(thread, 0, ptr::null_mut());
}

/// Deadline, clock, and switch flag sampled on the image thread around one signal.
pub struct ClockView {
    pub before_deadline: AtomicU64,
    pub before_now: AtomicU64,
    pub before_switch: AtomicU32,
    pub after_deadline: AtomicU64,
    pub after_now: AtomicU64,
    pub after_switch: AtomicU32,
}
static SIGNAL_GATE: AtomicBool = AtomicBool::new(false);

/// Held across a test that sends the timer signal. The signal globals are process-wide.
pub struct SignalGate;

/// One test at a time may arm [`timer_signal`] or [`kill_signal`].
pub fn lock_signal_gate() -> SignalGate {
    while SIGNAL_GATE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        core::hint::spin_loop();
    }
    SignalGate
}

impl Drop for SignalGate {
    fn drop(&mut self) {
        SIGNAL_GATE.store(false, Ordering::Release);
    }
}

/// Clear a preempt request left by an earlier test.
pub fn reset_preempt() {
    ADVANCE_US.store(0, Ordering::SeqCst);
    KILL_ID.store(NO_IMAGE, Ordering::SeqCst);
    RELEASE_FLAG.store(0, Ordering::SeqCst);
    NOTE_FLAG.store(0, Ordering::SeqCst);
    CLOCK_VIEW.store(0, Ordering::SeqCst);
    LEND_VIEW.store(0, Ordering::SeqCst);
    PREEMPT_ACKS.store(0, Ordering::SeqCst);
    WAKE_NAME_LEN.store(0, Ordering::SeqCst);
    WAKE_BYTES_LEN.store(0, Ordering::SeqCst);
}

/// How many signals have returned into the image. A `siglongjmp` does not count.
pub fn preempt_acks() -> u32 {
    PREEMPT_ACKS.load(Ordering::SeqCst)
}

/// Advance the clock by `us` and run [`Loader::timer_handler`] on `thread`.
pub fn timer_signal(thread: u64, us: u64) {
    timer_signal_note(thread, us, ptr::null_mut());
}

/// [`timer_signal_note`], and record the live clocks before and after the handler.
pub fn timer_signal_view(thread: u64, us: u64, note: *mut AtomicU32, view: *mut ClockView) {
    CLOCK_VIEW.store(view as usize, Ordering::SeqCst);
    timer_signal_note(thread, us, note);
}

/// Deliver one datagram from the timer signal, then run the handler.
///
/// The copy happens on the image thread, before the switch check, so a parked
/// waiter is queued in time for a due switch budget. `view` may be null.
pub fn timer_signal_send(thread: u64, us: u64, name: &[u8], bytes: &[u8], view: *mut ClockView) {
    if !name.is_empty() && name.len() <= WAKE_NAME_CAP && bytes.len() <= WAKE_BYTES_CAP {
        for (index, byte) in name.iter().enumerate() {
            WAKE_NAME[index].store(*byte, Ordering::Relaxed);
        }
        for (index, byte) in bytes.iter().enumerate() {
            WAKE_BYTES[index].store(*byte, Ordering::Relaxed);
        }
        WAKE_BYTES_LEN.store(bytes.len() as u32, Ordering::Relaxed);
        WAKE_NAME_LEN.store(name.len() as u32, Ordering::Release);
    }
    CLOCK_VIEW.store(view as usize, Ordering::SeqCst);
    timer_signal_note(thread, us, ptr::null_mut());
}

/// [`timer_signal`], then store 1 into `note` before the image runs again.
pub fn timer_signal_note(thread: u64, us: u64, note: *mut AtomicU32) {
    NOTE_FLAG.store(note as usize, Ordering::SeqCst);
    ADVANCE_US.store(us, Ordering::SeqCst);
    KILL_ID.store(NO_IMAGE, Ordering::SeqCst);
    raise_timer(thread);
}

/// Kill `id` on `thread`. `release` is stored as 1 after a parked kill returns.
pub fn kill_signal(thread: u64, id: u32, release: *mut AtomicU32) {
    RELEASE_FLAG.store(release as usize, Ordering::SeqCst);
    KILL_ID.store(id, Ordering::SeqCst);
    ADVANCE_US.store(0, Ordering::SeqCst);
    raise_timer(thread);
}

unsafe extern "C" fn on_sample(name: *const u8, name_len: u32, bytes: *const u8, len: u32) -> i32 {
    let loader = tls_get();
    if loader.is_null() || name.is_null() || (bytes.is_null() && len > 0) {
        return -1;
    }
    let name = core::slice::from_raw_parts(name, name_len as usize);
    let bytes = if len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(bytes, len as usize)
    };
    (*loader).try_send_bytes(name, bytes)
}

/// One 16 KiB slice per nested tick. Three slices fit.
const SIGNAL_STACK_BYTES: usize = 16 * 1024 * 4;

#[repr(C, align(16))]
struct SignalStack(core::cell::UnsafeCell<[u8; SIGNAL_STACK_BYTES]>);
unsafe impl Sync for SignalStack {}

static SIGNAL_STACK: SignalStack = SignalStack(core::cell::UnsafeCell::new([0; SIGNAL_STACK_BYTES]));

/// Exclusive end of [`SIGNAL_STACK`]. The asm handler reads this.
#[no_mangle]
pub static SIGNAL_STACK_HI: AtomicUsize = AtomicUsize::new(0);

/// Nested timer signals. The asm handler and [`enter`] share it.
#[no_mangle]
pub static HANDLER_DEPTH: AtomicU32 = AtomicU32::new(0);

fn arm_signal_stack_hi() {
    let hi = SIGNAL_STACK.0.get() as usize + SIGNAL_STACK_BYTES;
    SIGNAL_STACK_HI.store(hi, Ordering::Release);
}

unsafe extern "C" {
    fn on_timer_switch(sig: c_int);
}

/// Timer signal body. [`on_timer_switch`] runs this on the signal stack.
#[no_mangle]
pub unsafe extern "C" fn timer_entry(_ctx: *mut AppCtx) -> i32 {
    let loader = tls_get();
    if loader.is_null() {
        return 0;
    }
    let view = CLOCK_VIEW.swap(0, Ordering::SeqCst) as *mut ClockView;
    if !view.is_null() {
        fill_clock(loader, view, true);
    }
    let lend_view = LEND_VIEW.swap(0, Ordering::SeqCst) as *mut LendView;
    if !lend_view.is_null() {
        fill_lend(loader, lend_view);
    }
    let us = ADVANCE_US.swap(0, Ordering::SeqCst);
    if us != 0 {
        (*loader).kernel.advance(us);
    }
    let note = NOTE_FLAG.swap(0, Ordering::SeqCst) as *mut AtomicU32;
    if !note.is_null() {
        (*note).store(1, Ordering::Release);
    }
    let kill = KILL_ID.swap(NO_IMAGE, Ordering::SeqCst);
    let release = RELEASE_FLAG.swap(0, Ordering::SeqCst) as *mut AtomicU32;
    if kill != NO_IMAGE {
        kill_raw(loader, kill);
        if !release.is_null() {
            (*release).store(1, Ordering::Release);
        }
        PREEMPT_ACKS.fetch_add(1, Ordering::SeqCst);
        return 0;
    }
    deliver_wake(loader);
    timer_raw(loader);
    if !view.is_null() {
        fill_clock(loader, view, false);
    }
    PREEMPT_ACKS.fetch_add(1, Ordering::SeqCst);
    0
}

/// `try_send` the datagram latched by [`timer_signal_send`]. One signal, one datagram.
unsafe fn deliver_wake(loader: *mut Loader) {
    let name_len = WAKE_NAME_LEN.swap(0, Ordering::Acquire) as usize;
    if name_len == 0 || name_len > WAKE_NAME_CAP {
        return;
    }
    let byte_len = WAKE_BYTES_LEN.swap(0, Ordering::Relaxed) as usize;
    let byte_len = byte_len.min(WAKE_BYTES_CAP);
    let mut name = [0u8; WAKE_NAME_CAP];
    let mut bytes = [0u8; WAKE_BYTES_CAP];
    for index in 0..name_len {
        name[index] = WAKE_NAME[index].load(Ordering::Relaxed);
    }
    for index in 0..byte_len {
        bytes[index] = WAKE_BYTES[index].load(Ordering::Relaxed);
    }
    (*loader).try_send_bytes(&name[..name_len], &bytes[..byte_len]);
}

unsafe fn fill_lend(loader: *mut Loader, view: *mut LendView) {
    let reserved = (*loader).pool.device_memory().reserved_bytes;
    (*view).reserved.store(reserved, Ordering::Release);
    let current = (*loader).current.load(Ordering::Acquire);
    if let Some(stats) = stats_of(loader, current) {
        (*view).callee_lent.store(stats.lent_bytes, Ordering::Release);
        (*view).callee_slab.store(stats.slab_used_bytes, Ordering::Release);
    }
    if (*loader).held_lend.live {
        let owner = (*loader).held_lend.owner;
        if let Some(stats) = stats_of(loader, owner) {
            (*view).owner_window.store(stats.window_bytes, Ordering::Release);
            (*view).owner_lent.store(stats.lent_bytes, Ordering::Release);
        }
    }
}

unsafe fn stats_of(loader: *mut Loader, id: u32) -> Option<GrantStats> {
    (*loader)
        .images
        .get(id as usize)?
        .as_ref()?
        .grant
        .as_ref()
        .map(Grant::stats)
}

unsafe fn fill_clock(loader: *mut Loader, view: *mut ClockView, before: bool) {
    let deadline = if (*loader).deadline_armed.load(Ordering::Acquire) {
        (*loader).poll_deadline.load(Ordering::Acquire)
    } else {
        0
    };
    let now = (*loader).kernel.now();
    let switch = u32::from((*loader).switch_armed.load(Ordering::Acquire));
    if before {
        (*view).before_deadline.store(deadline, Ordering::Release);
        (*view).before_now.store(now, Ordering::Release);
        (*view).before_switch.store(switch, Ordering::Release);
    } else {
        (*view).after_deadline.store(deadline, Ordering::Release);
        (*view).after_now.store(now, Ordering::Release);
        (*view).after_switch.store(switch, Ordering::Release);
    }
}

unsafe fn timer_raw(loader: *mut Loader) {
    expire_datagrams(loader);
    (*loader).kernel.timer_handler();
    let id = (*loader).current.load(Ordering::Acquire);
    if id == NO_IMAGE || !(*loader).jmp_armed.load(Ordering::Acquire) {
        return;
    }
    if !(*loader).deadline_armed.load(Ordering::Acquire) {
        return;
    }
    let now = (*loader).kernel.now();
    if now >= (*loader).poll_deadline.load(Ordering::Acquire) {
        jump_out(loader);
    }
    if !(*loader).switch_armed.load(Ordering::Acquire) {
        return;
    }
    if now < (*loader).switch_deadline.load(Ordering::Acquire) {
        return;
    }
    let level = (*loader).kernel.level(id).unwrap_or(0);
    let Some(higher) = (*loader).kernel.take_higher_than(level) else {
        return;
    };
    preempt(loader, id, higher);
}

/// Leave `current`'s stack in place, poll `higher`, then arm `current`'s stuck time again.
unsafe fn preempt(loader: *mut Loader, current: u32, higher: u32) {
    let saved_stuck = (*loader).poll_deadline.load(Ordering::Acquire);
    let saved_switch = (*loader).switch_deadline.load(Ordering::Acquire);
    let saved_switch_on = (*loader).switch_armed.load(Ordering::Acquire);
    let saved_armed_by = (*loader).armed_by.load(Ordering::Acquire);
    let saved_jmp = (*loader).active_jmp.load(Ordering::Acquire);
    let started = (*loader).kernel.now();
    let (entry, stack, ctx) = image_call(loader, higher);
    arm_clocks(loader, higher);
    (*loader).current.store(higher, Ordering::Release);
    (*loader).jumped.store(false, Ordering::Release);
    (*loader).entry_calls.fetch_add(1, Ordering::Release);
    let _code = enter(
        loader,
        ptr::addr_of_mut!((*loader).preempt_jmp),
        ctx,
        stack,
        entry,
    );
    if (*loader).jumped.load(Ordering::Acquire) {
        reclaim(loader, higher);
    }
    let gap = (*loader).kernel.now().saturating_sub(started);
    (*loader)
        .poll_deadline
        .store(saved_stuck.saturating_add(gap), Ordering::Release);
    (*loader)
        .switch_deadline
        .store(saved_switch.saturating_add(gap), Ordering::Release);
    (*loader)
        .switch_armed
        .store(saved_switch_on, Ordering::Release);
    (*loader)
        .armed_by
        .store(saved_armed_by, Ordering::Release);
    (*loader).deadline_armed.store(true, Ordering::Release);
    (*loader).current.store(current, Ordering::Release);
    (*loader).jumped.store(false, Ordering::Release);
    (*loader).active_jmp.store(saved_jmp, Ordering::Release);
    (*loader).jmp_armed.store(true, Ordering::Release);
}

unsafe fn jump_out(loader: *mut Loader) -> ! {
    (*loader).jumped.store(true, Ordering::Release);
    let buf = (*loader).active_jmp.load(Ordering::Acquire) as *mut JmpBuf;
    siglongjmp(buf, 1);
}

unsafe fn kill_raw(loader: *mut Loader, id: u32) -> bool {
    let index = id as usize;
    if index >= crate::RECORD_CAP {
        return false;
    }
    let live = (*loader).images[index]
        .as_ref()
        .is_some_and(|image| image.grant.is_some());
    if !live {
        return false;
    }
    let current = (*loader).current.load(Ordering::Acquire);
    if current == id && (*loader).jmp_armed.load(Ordering::Acquire) {
        (*loader).kill_jump = true;
        jump_out(loader);
    }
    reclaim(loader, id);
    true
}

fn live_outstanding(loader: *mut Loader, id: u32) -> bool {
    let index = id as usize;
    index < crate::RECORD_CAP && unsafe { (*loader).live[index].is_some() }
}

fn ring_is_live(ring: *const Ring) -> bool {
    unsafe {
        let ring = &*ring;
        let len = ring.name_len as usize;
        len == LIVE_NAME.len() && &ring.name[..len] == LIVE_NAME
    }
}

/// Copy out the datagram `write_live` stored for `id`. An image with none is not parked.
unsafe fn take_live(
    loader: *mut Loader,
    id: u32,
    bytes: *mut u8,
    len: u32,
    sender: *mut u32,
) -> i32 {
    let index = id as usize;
    if index >= crate::RECORD_CAP {
        return -1;
    }
    let Some(datagram) = (*loader).live[index].take() else {
        return 0;
    };
    let n = core::cmp::min(datagram.len as usize, len as usize);
    if n > 0 {
        ptr::copy_nonoverlapping(datagram.ptr, bytes, n);
    }
    if !sender.is_null() {
        sender.write(KERNEL_ID);
    }
    (*loader).packets.release(datagram.ptr);
    n as i32
}

unsafe fn release_live(loader: *mut Loader, id: u32) {
    let index = id as usize;
    if index >= crate::RECORD_CAP {
        return;
    }
    if let Some(datagram) = (*loader).live[index].take() {
        (*loader).packets.release(datagram.ptr);
    }
}

unsafe fn reclaim(loader: *mut Loader, id: u32) {
    // A datagram this image already copied into a ring stays until `recv` or its timeout.
    release_live(loader, id);
    let index = id as usize;
    (*loader).kernel.clear_deadline(id);
    (*loader).kernel.dequeue(id);
    (*loader).kernel.bump_generation(id);
    let Some(image) = (*loader).images[index].as_mut() else {
        return;
    };
    if let Some(reservation) = image.reservation.take() {
        (*loader).pool.release(reservation);
    }
    let Some(grant) = image.grant.take() else {
        return;
    };
    image.region = Some(grant.reclaim());
}
