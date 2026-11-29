//! What an image links. `poll` drives the future stored at `ctx.future`.
//!
//! The kernel does not read that pointer. The future stays in the grant and is
//! updated in place. [`sleep`] calls the vtable once per poll and completes when
//! that call returns [`PollStatus::Ready`].

#![no_std]

use core::future::Future;
use core::pin::Pin;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicPtr, Ordering};
use core::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

use bereg_abi::{
    AppCtx, PollStatus, SOCK_BAD_CAP, SOCK_BAD_NAME, SOCK_CLOSED, SOCK_FULL, SOCK_PENDING,
    SOCK_TOO_BIG, KERNEL_ID, PIN_NOT_READY,
};

pub use bereg_abi::{
    Cap, LendSpan, PinError, SocketKind, BYTE_CAP, PACKET_BYTES, PACKET_CAP,
};

/// Why `socket`, `send`, or `recv` did not finish the copy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SocketError {
    /// The last handle closed an empty ring.
    Closed,
    /// `try_send` found the cap already reached.
    Full,
    /// A datagram longer than [`PACKET_BYTES`].
    TooBig,
    /// Cap type, zero, above the board cap, or a second open that disagrees.
    BadCap,
    /// Empty name, or no ring under that name for `try_send`.
    BadName,
}

impl SocketError {
    /// Vtable integer for this error.
    pub const fn code(self) -> i32 {
        match self {
            SocketError::Closed => SOCK_CLOSED,
            SocketError::Full => SOCK_FULL,
            SocketError::TooBig => SOCK_TOO_BIG,
            SocketError::BadCap => SOCK_BAD_CAP,
            SocketError::BadName => SOCK_BAD_NAME,
        }
    }

    /// Map a vtable integer. [`SOCK_PENDING`] is not an error; callers leave that as pending.
    pub const fn from_code(code: i32) -> Self {
        match code {
            SOCK_CLOSED => SocketError::Closed,
            SOCK_FULL => SocketError::Full,
            SOCK_TOO_BIG => SocketError::TooBig,
            SOCK_BAD_NAME => SocketError::BadName,
            _ => SocketError::BadCap,
        }
    }
}

static CURRENT: AtomicPtr<AppCtx> = AtomicPtr::new(ptr::null_mut());

/// Bytes an image exports for the host test. The kernel does not interpret them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AppReport {
    pub sp: u64,
    pub addr: u64,
    pub before: u32,
    pub after: u32,
    pub abi: u16,
    pub resumed: u32,
}

/// Stack pointer while this function is running.
#[cfg(target_arch = "aarch64")]
pub fn stack_pointer() -> usize {
    let sp: usize;
    unsafe {
        core::arch::asm!("mov {}, sp", out(reg) sp, options(nostack, preserves_flags));
    }
    sp
}

/// Stack pointer while this function is running.
#[cfg(target_arch = "x86_64")]
pub fn stack_pointer() -> usize {
    let sp: usize;
    unsafe {
        core::arch::asm!("mov {}, rsp", out(reg) sp, options(nostack, preserves_flags));
    }
    sp
}

/// Pointer, alignment, and `free` results an alloc test exports.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AllocReport {
    pub addr: u64,
    pub addr2: u64,
    pub align: u32,
    pub class: u32,
    pub free_code: i32,
    pub free_code2: i32,
    pub value: u32,
    pub count: u32,
}

impl AllocReport {
    pub const ZERO: Self = Self {
        addr: 0,
        addr2: 0,
        align: 0,
        class: 0,
        free_code: 0,
        free_code2: 0,
        value: 0,
        count: 0,
    };
}

/// Run `body` with `ctx` current, so [`alloc`], [`free`], and [`GrantBox`] reach this image.
pub fn enter(ctx: *mut AppCtx, body: impl FnOnce()) {
    CURRENT.store(ctx, Ordering::Relaxed);
    body();
    CURRENT.store(ptr::null_mut(), Ordering::Relaxed);
}

/// `alloc` on the current image's vtable. Null when the grant refuses the request.
pub fn alloc(size: u32, align: u32) -> *mut u8 {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() {
        return ptr::null_mut();
    }
    unsafe { ((*(*ctx).vtable).alloc)(ctx, size, align) }
}

/// `free` on the current image's vtable. `0` for null and a live block, `-1` otherwise.
pub fn free(ptr: *mut u8) -> i32 {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() {
        return -1;
    }
    unsafe { ((*(*ctx).vtable).free)(ctx, ptr) }
}

/// Whether entry `index` holds a pin. The image does not learn which catalog pin.
pub fn pin_leased(index: u32) -> Result<bool, PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_leased }) else {
        return Err(PinError::Unavailable);
    };
    let mut out = 0u32;
    let code = call(ctx, index, &mut out);
    if code < 0 {
        Err(PinError::from_code(code))
    } else {
        Ok(out != 0)
    }
}

/// Drive entry `index` to `level`. `level` is [`bereg_abi::PIN_LOW`] or [`bereg_abi::PIN_HIGH`].
pub fn pin_set_level(index: u32, level: u32) -> Result<(), PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_set_level }) else {
        return Err(PinError::Unavailable);
    };
    pin_ok(call(ctx, index, level))
}

/// Arm entry `index` so a later voltage is stored for [`pin_level`].
pub fn pin_listen(index: u32) -> Result<(), PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_listen }) else {
        return Err(PinError::Unavailable);
    };
    pin_ok(call(ctx, index))
}

/// Last voltage stored for entry `index`. [`None`] means no sample has arrived since listen.
pub fn pin_level(index: u32) -> Result<Option<u32>, PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_level }) else {
        return Err(PinError::Unavailable);
    };
    let mut out = 0u32;
    let code = call(ctx, index, &mut out);
    if code == PIN_NOT_READY {
        Ok(None)
    } else if code < 0 {
        Err(PinError::from_code(code))
    } else {
        Ok(Some(out))
    }
}

/// Drop the row for entry `index`.
pub fn pin_remove(index: u32) -> Result<(), PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_remove }) else {
        return Err(PinError::Unavailable);
    };
    pin_ok(call(ctx, index))
}

/// Store `period_us` on pwm entry `index`.
pub fn pin_set_period(index: u32, period_us: u32) -> Result<(), PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_set_period }) else {
        return Err(PinError::Unavailable);
    };
    pin_ok(call(ctx, index, period_us))
}

/// Store `pulse_us` on pwm entry `index`.
pub fn pin_set_pulse(index: u32, pulse_us: u32) -> Result<(), PinError> {
    let ctx = pin_ctx()?;
    let Some(call) = (unsafe { (*(*ctx).vtable).pin_set_pulse }) else {
        return Err(PinError::Unavailable);
    };
    pin_ok(call(ctx, index, pulse_us))
}

fn pin_ok(code: i32) -> Result<(), PinError> {
    if code < 0 {
        Err(PinError::from_code(code))
    } else {
        Ok(())
    }
}

fn pin_ctx() -> Result<*mut AppCtx, PinError> {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() || unsafe { (*ctx).vtable.is_null() } {
        return Err(PinError::Unavailable);
    }
    Ok(ctx)
}

/// One open ring. Drop closes this handle.
pub struct Socket {
    id: i32,
}

impl Socket {
    pub fn id(&self) -> i32 {
        self.id
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        let id = self.id;
        self.id = -1;
        if id < 0 {
            return;
        }
        let ctx = CURRENT.load(Ordering::Relaxed);
        if ctx.is_null() {
            return;
        }
        unsafe { ((*(*ctx).vtable).close)(ctx, id) };
    }
}

/// Open `name` at `cap`. A second open of the same name, kind, and cap returns the same id.
///
/// [`SocketError::BadCap`] when the cap type does not match `kind`, the limit is 0, or the
/// limit is above the board cap. [`SocketError::BadName`] when `name` is empty.
pub fn socket(kind: SocketKind, name: &str, cap: Cap) -> Result<Socket, SocketError> {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() || name.len() > u32::MAX as usize {
        return Err(SocketError::BadName);
    }
    let Some(word) = cap.encode() else {
        return Err(SocketError::BadCap);
    };
    let id = unsafe {
        ((*(*ctx).vtable).open)(ctx, kind as u32, name.as_ptr(), name.len() as u32, word)
    };
    if id < 0 {
        Err(SocketError::from_code(id))
    } else {
        Ok(Socket { id })
    }
}

/// Await [`Send`]. A full ring stays pending. A copy that fits completes in this poll.
pub struct Send<'a> {
    socket: i32,
    bytes: &'a [u8],
    /// Bytes already copied. A short copy stays pending and continues here.
    sent: usize,
    dest: Option<u32>,
}

/// Copy `bytes` into the ring. A datagram is one packet. A stream copies until the byte cap.
///
/// A `recv` awaited after this send, in the same `app_poll`, is the reply.
/// The executor then polls that waiter before the ready queue.
pub fn send<'a>(socket: &Socket, bytes: &'a [u8]) -> Send<'a> {
    Send {
        socket: socket.id,
        bytes,
        sent: 0,
        dest: None,
    }
}

/// Copy `bytes` and wake only the waiter `to`.
pub fn reply<'a>(socket: &Socket, bytes: &'a [u8], to: u32) -> Send<'a> {
    Send {
        socket: socket.id,
        bytes,
        sent: 0,
        dest: Some(to),
    }
}

impl Future for Send<'_> {
    type Output = Result<usize, SocketError>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let rest = &this.bytes[this.sent..];
        let code = send_raw(this.socket, rest, this.dest);
        if code == SOCK_PENDING {
            return Poll::Pending;
        }
        if code < 0 {
            return Poll::Ready(Err(SocketError::from_code(code)));
        }
        let n = (code as usize).min(rest.len());
        this.sent += n;
        if n < rest.len() {
            Poll::Pending
        } else {
            Poll::Ready(Ok(this.sent))
        }
    }
}

fn send_raw(socket: i32, bytes: &[u8], dest: Option<u32>) -> i32 {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() || bytes.len() > u32::MAX as usize {
        return -1;
    }
    let dest = match dest {
        Some(id) if id <= i32::MAX as u32 => id as i32,
        Some(_) => return -1,
        None => -1,
    };
    unsafe { ((*(*ctx).vtable).send)(ctx, socket, bytes.as_ptr(), bytes.len() as u32, dest) }
}

/// Bytes copied out of one datagram, and the id the kernel stamped.
pub struct Incoming {
    pub len: usize,
    pub sender: u32,
}

/// Await [`Recv`]. An empty ring stays pending. Waiting bytes are copied into `buf`.
pub struct Recv<'a> {
    socket: i32,
    buf: &'a mut [u8],
}

/// Copy into `buf`, at most `buf.len`. A stream returns the bytes the ring holds, which may be shorter.
pub fn recv<'a>(socket: &Socket, buf: &'a mut [u8]) -> Recv<'a> {
    Recv {
        socket: socket.id,
        buf,
    }
}

impl Future for Recv<'_> {
    type Output = Result<Incoming, SocketError>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let (code, sender) = recv_raw(this.socket, this.buf);
        if code == SOCK_PENDING {
            Poll::Pending
        } else if code < 0 {
            Poll::Ready(Err(SocketError::from_code(code)))
        } else {
            Poll::Ready(Ok(Incoming {
                len: code as usize,
                sender,
            }))
        }
    }
}

fn recv_raw(socket: i32, buf: &mut [u8]) -> (i32, u32) {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() || buf.len() > u32::MAX as usize {
        return (-1, 0);
    }
    let mut sender = 0u32;
    let code = unsafe {
        ((*(*ctx).vtable).recv)(ctx, socket, buf.as_mut_ptr(), buf.len() as u32, &mut sender)
    };
    (code, sender)
}

/// ABI of the kernel that is running. Reads the vtable, not this image's constant.
pub fn abi_version() -> u16 {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() {
        return 0;
    }
    unsafe { ((*(*ctx).vtable).abi_version)(ctx) }
}

/// One `sleep` call. The kernel keeps the deadline; this future does not.
pub struct Sleep {
    us: u32,
}

/// Await [`Sleep`]. `us == 0` completes in this poll.
pub fn sleep(us: u32) -> Sleep {
    Sleep { us }
}

/// This image's transport window. `None` when the header reserved none.
pub fn window() -> Option<LendSpan> {
    let mut out = LendSpan {
        ptr: ptr::null_mut(),
        len: 0,
    };
    if lend_raw(KERNEL_ID, 0, &mut out) != 0 || out.ptr.is_null() || out.len == 0 {
        return None;
    }
    Some(out)
}

/// One call of `lend`. The kernel return is the first field.
pub fn lend_now(callee: u32, len: u32) -> (i32, LendSpan) {
    let mut out = LendSpan {
        ptr: ptr::null_mut(),
        len: 0,
    };
    let code = lend_raw(callee, len, &mut out);
    (code, out)
}

/// One call of `lend` into the span the caller already filled.
///
/// A refusal that leaves `out` alone keeps whatever bytes were there.
pub fn lend_into(callee: u32, len: u32, out: &mut LendSpan) -> i32 {
    lend_raw(callee, len, out)
}

/// Await a lend of `len` bytes to `callee`. The bytes stay in this image's window.
pub struct LendTo {
    callee: u32,
    len: u32,
    started: bool,
}

/// Pass this image's transport window to `callee` by pointer.
///
/// `Pending` stops this poll. The executor runs `callee`, then this future resumes.
pub fn lend_to(callee: u32, len: u32) -> LendTo {
    LendTo {
        callee,
        len,
        started: false,
    }
}

impl Future for LendTo {
    type Output = Result<(), i32>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        if this.started {
            return Poll::Ready(Ok(()));
        }
        let mut out = LendSpan {
            ptr: ptr::null_mut(),
            len: 0,
        };
        let code = lend_raw(this.callee, this.len, &mut out);
        if code == PollStatus::Pending as i32 {
            this.started = true;
            Poll::Pending
        } else if code < 0 {
            Poll::Ready(Err(code))
        } else {
            Poll::Ready(Ok(()))
        }
    }
}

/// Await the span a caller has lent to this image.
pub struct AcceptLend {
    len: u32,
}

/// Read the transport window a caller passed. The first poll parks when none is held.
pub fn accept_lend(len: u32) -> AcceptLend {
    AcceptLend { len }
}

impl Future for AcceptLend {
    type Output = Result<LendSpan, i32>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut out = LendSpan {
            ptr: ptr::null_mut(),
            len: 0,
        };
        let code = lend_raw(KERNEL_ID, self.len, &mut out);
        if code == 0 {
            Poll::Ready(Ok(out))
        } else {
            Poll::Pending
        }
    }
}

fn lend_raw(callee: u32, len: u32, out: &mut LendSpan) -> i32 {
    let ctx = CURRENT.load(Ordering::Relaxed);
    if ctx.is_null() {
        return -1;
    }
    unsafe { ((*(*ctx).vtable).lend)(ctx, callee, len, out) }
}

impl Future for Sleep {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        let ctx = CURRENT.load(Ordering::Relaxed);
        let code = unsafe { ((*(*ctx).vtable).sleep)(ctx, self.us) };
        if code == PollStatus::Ready as i32 {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// A block from this image's grant. Drop calls the vtable `free`.
pub struct GrantBox<T> {
    ctx: *mut AppCtx,
    ptr: NonNull<T>,
}

impl<T> GrantBox<T> {
    /// Allocate and write `value`. `None` when the vtable returns null.
    pub fn new(value: T) -> Option<Self> {
        let ctx = CURRENT.load(Ordering::Relaxed);
        if ctx.is_null() {
            return None;
        }
        let ptr = unsafe {
            ((*(*ctx).vtable).alloc)(
                ctx,
                core::mem::size_of::<T>() as u32,
                core::mem::align_of::<T>() as u32,
            )
        };
        let ptr = NonNull::new(ptr.cast::<T>())?;
        unsafe { ptr.as_ptr().write(value) };
        Some(Self { ctx, ptr })
    }

    pub fn get(&self) -> &T {
        unsafe { self.ptr.as_ref() }
    }

    pub fn get_mut(&mut self) -> &mut T {
        unsafe { self.ptr.as_mut() }
    }

    pub fn addr(&self) -> usize {
        self.ptr.as_ptr() as usize
    }
}

impl<T> Drop for GrantBox<T> {
    fn drop(&mut self) {
        unsafe {
            ptr::drop_in_place(self.ptr.as_ptr());
            ((*(*self.ctx).vtable).free)(self.ctx, self.ptr.as_ptr().cast());
        }
    }
}

/// Poll the future at `ctx.future`, creating it with `make` on the first call.
///
/// The runtime takes a waiting `os.live` datagram before the future runs. App
/// code does not read that socket. The future is allocated in the image grant.
/// A later call polls that same memory. `Ready` drops it and returns the block.
pub fn poll<F>(ctx: *mut AppCtx, make: impl FnOnce() -> F) -> PollStatus
where
    F: Future<Output = ()>,
{
    if ctx.is_null() {
        return PollStatus::Ready;
    }
    CURRENT.store(ctx, Ordering::Relaxed);
    observe_live();
    let status = unsafe { poll_in_place(ctx, make) };
    CURRENT.store(ptr::null_mut(), Ordering::Relaxed);
    status
}

/// Take this image's `os.live` datagram, if the kernel wrote one. An empty socket is not a wait.
fn observe_live() {
    let Ok(sock) = socket(SocketKind::Datagram, "os.live", Cap::Packets(4)) else {
        return;
    };
    let mut buf = [0u8; 8];
    let _ = recv_raw(sock.id, &mut buf);
}

unsafe fn poll_in_place<F>(ctx: *mut AppCtx, make: impl FnOnce() -> F) -> PollStatus
where
    F: Future<Output = ()>,
{
    if (*ctx).future.is_null() {
        let place = ((*(*ctx).vtable).alloc)(
            ctx,
            core::mem::size_of::<F>() as u32,
            core::mem::align_of::<F>() as u32,
        );
        if place.is_null() {
            return PollStatus::Ready;
        }
        place.cast::<F>().write(make());
        (*ctx).future = place;
    }
    let status = {
        let future = &mut *((*ctx).future as *mut F);
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        Pin::new_unchecked(future).poll(&mut cx)
    };
    match status {
        Poll::Pending => PollStatus::Pending,
        Poll::Ready(()) => {
            let place = (*ctx).future;
            ptr::drop_in_place(place.cast::<F>());
            ((*(*ctx).vtable).free)(ctx, place);
            (*ctx).future = ptr::null_mut();
            PollStatus::Ready
        }
    }
}

fn noop_waker() -> Waker {
    unsafe fn clone(_: *const ()) -> RawWaker {
        raw()
    }
    unsafe fn wake(_: *const ()) {}
    unsafe fn wake_by_ref(_: *const ()) {}
    unsafe fn drop(_: *const ()) {}
    const VTABLE: RawWakerVTable = RawWakerVTable::new(clone, wake, wake_by_ref, drop);
    fn raw() -> RawWaker {
        RawWaker::new(ptr::null(), &VTABLE)
    }
    unsafe { Waker::from_raw(raw()) }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};

    use bereg_abi::{
        AppCtx, LendSpan, Vtable, PIN_CONFLICT, PIN_MODE, PIN_NOT_READY, PIN_UNAVAILABLE,
        PIN_UNLEASED,
    };

    use super::{
        pin_leased, pin_level, pin_listen, pin_remove, pin_set_level, pin_set_period, pin_set_pulse,
        PinError, CURRENT,
    };

    static CALLS: AtomicU32 = AtomicU32::new(0);

    extern "C" fn alloc(_ctx: *mut AppCtx, _size: u32, _align: u32) -> *mut u8 {
        core::ptr::null_mut()
    }

    extern "C" fn free(_ctx: *mut AppCtx, _ptr: *mut u8) -> i32 {
        0
    }

    extern "C" fn sleep(_ctx: *mut AppCtx, _us: u32) -> i32 {
        0
    }

    extern "C" fn abi_version(_ctx: *mut AppCtx) -> u16 {
        0
    }

    extern "C" fn open(
        _ctx: *mut AppCtx,
        _kind: u32,
        _name: *const u8,
        _name_len: u32,
        _cap: u32,
    ) -> i32 {
        -1
    }

    extern "C" fn send(
        _ctx: *mut AppCtx,
        _socket: i32,
        _bytes: *const u8,
        _len: u32,
        _dest: i32,
    ) -> i32 {
        -1
    }

    extern "C" fn recv(
        _ctx: *mut AppCtx,
        _socket: i32,
        _bytes: *mut u8,
        _len: u32,
        _sender: *mut u32,
    ) -> i32 {
        -1
    }

    extern "C" fn close(_ctx: *mut AppCtx, _socket: i32) -> i32 {
        0
    }

    extern "C" fn lend(_ctx: *mut AppCtx, _callee: u32, _len: u32, _out: *mut LendSpan) -> i32 {
        -1
    }

    extern "C" fn boom(_ctx: *mut AppCtx, _index: u32, _value: u32) -> i32 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        0
    }

    #[test]
    fn null_pin_entry_is_not_called() {
        CALLS.store(0, Ordering::Relaxed);
        let table = Vtable {
            alloc,
            free,
            sleep,
            abi_version,
            open,
            send,
            recv,
            close,
            lend,
            pin_leased: None,
            pin_set_level: None,
            pin_listen: None,
            pin_level: None,
            pin_remove: None,
            pin_set_period: Some(boom),
            pin_set_pulse: Some(boom),
        };
        let mut ctx = AppCtx {
            id: 1,
            generation: 0,
            vtable: &table,
            future: core::ptr::null_mut(),
        };
        CURRENT.store(&mut ctx, Ordering::Relaxed);
        assert_eq!(pin_leased(0), Err(PinError::Unavailable));
        assert_eq!(pin_set_level(0, 1), Err(PinError::Unavailable));
        assert_eq!(pin_listen(0), Err(PinError::Unavailable));
        assert_eq!(pin_remove(0), Err(PinError::Unavailable));
        CURRENT.store(core::ptr::null_mut(), Ordering::Relaxed);
        assert_eq!(CALLS.load(Ordering::Relaxed), 0);
    }

    static PIN_CODE: AtomicI32 = AtomicI32::new(0);
    static PIN_WORD: AtomicU32 = AtomicU32::new(0);

    extern "C" fn pin_flag(_ctx: *mut AppCtx, _index: u32, out: *mut u32) -> i32 {
        let code = PIN_CODE.load(Ordering::Relaxed);
        if code == 0 && !out.is_null() {
            unsafe { *out = PIN_WORD.load(Ordering::Relaxed) };
        }
        code
    }

    extern "C" fn pin_word(_ctx: *mut AppCtx, _index: u32, _word: u32) -> i32 {
        PIN_CODE.load(Ordering::Relaxed)
    }

    extern "C" fn pin_unit(_ctx: *mut AppCtx, _index: u32) -> i32 {
        PIN_CODE.load(Ordering::Relaxed)
    }

    fn coded_table() -> Vtable {
        Vtable {
            alloc,
            free,
            sleep,
            abi_version,
            open,
            send,
            recv,
            close,
            lend,
            pin_leased: Some(pin_flag),
            pin_set_level: Some(pin_word),
            pin_listen: Some(pin_unit),
            pin_level: Some(pin_flag),
            pin_remove: Some(pin_unit),
            pin_set_period: Some(pin_word),
            pin_set_pulse: Some(pin_word),
        }
    }

    #[test]
    fn pin_codes_keep_their_meaning() {
        let table = coded_table();
        let mut ctx = AppCtx {
            id: 1,
            generation: 0,
            vtable: &table,
            future: core::ptr::null_mut(),
        };
        CURRENT.store(&mut ctx, Ordering::Relaxed);

        PIN_CODE.store(0, Ordering::Relaxed);
        PIN_WORD.store(1, Ordering::Relaxed);
        assert_eq!(pin_leased(0), Ok(true));
        assert_eq!(pin_level(0), Ok(Some(1)));

        PIN_CODE.store(PIN_NOT_READY, Ordering::Relaxed);
        assert_eq!(pin_level(0), Ok(None));
        assert_eq!(pin_set_pulse(0, 1500), Err(PinError::NotReady));

        PIN_CODE.store(PIN_UNAVAILABLE, Ordering::Relaxed);
        assert_eq!(pin_set_level(0, 1), Err(PinError::Unavailable));
        PIN_CODE.store(PIN_UNLEASED, Ordering::Relaxed);
        assert_eq!(pin_remove(0), Err(PinError::Unleased));
        PIN_CODE.store(PIN_MODE, Ordering::Relaxed);
        assert_eq!(pin_listen(0), Err(PinError::Mode));
        PIN_CODE.store(PIN_CONFLICT, Ordering::Relaxed);
        assert_eq!(pin_set_period(0, 1000), Err(PinError::Conflict));
        PIN_CODE.store(-9, Ordering::Relaxed);
        assert_eq!(pin_set_period(0, 1000), Err(PinError::Unavailable));

        CURRENT.store(core::ptr::null_mut(), Ordering::Relaxed);
    }
}
