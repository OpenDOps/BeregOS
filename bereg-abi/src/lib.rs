//! Version 4 of the kernel ABI. Header, context, and the vtable.
//!
//! No loader, no clock, and no `app_poll` body. The kernel and each image include
//! this crate so the field order and the integer values stay the binary contract.

#![no_std]

/// Oldest header `abi` the loader polls. 4 is the first header that carries `pin_count`.
pub const MIN_ABI: u16 = 4;

/// Header `abi` of this kernel. The loader polls `MIN_ABI..=ABI_VERSION`.
///
/// Appending a pin call does not raise this. An entry introduced above an image's
/// `abi` stays null for that image. This number rises for a test that needs an
/// older image to see that null, or for a change that is not an appended entry.
pub const ABI_VERSION: u16 = 4;

/// `abi` at which the current pin calls were introduced. A later call can name a higher number.
pub const PIN_CALL_ABI: u16 = 4;

/// One bit in a [`PinNeed`] mask. Set means the entry accepts pwm.
pub const PIN_PWM: u32 = 1;

/// One bit in a [`PinNeed`] mask. Set means the entry accepts gpio.
pub const PIN_GPIO: u32 = 2;

/// One bit in a [`PinNeed`] mask. Set means the entry accepts pdm.
pub const PIN_PDM: u32 = 4;

/// The bits a [`PinNeed`] may set.
pub const PIN_MODE_MASK: u32 = PIN_PWM | PIN_GPIO | PIN_PDM;

/// `true` when `mode` sets at least one known bit and no other bit.
pub const fn mode_word_is_known(mode: u32) -> bool {
    mode != 0 && mode & !PIN_MODE_MASK == 0
}

/// `true` when the loader polls an image built for `abi`.
pub const fn abi_accepted(abi: u16) -> bool {
    abi >= MIN_ABI && abi <= ABI_VERSION
}

/// The call, or null when this image's `abi` is older than the call.
pub fn pin_entry<T>(image_abi: u16, since: u16, call: T) -> Option<T> {
    if image_abi < since {
        None
    } else {
        Some(call)
    }
}

/// Voltage argument to `pin_set_level`, and the value `pin_level` writes.
pub const PIN_LOW: u32 = 0;

/// Voltage argument to `pin_set_level`, and the value `pin_level` writes.
pub const PIN_HIGH: u32 = 1;

/// Null pin entry, null `out`, or an index outside the image's pin list.
pub const PIN_UNAVAILABLE: i32 = -1;

/// No row for that index.
pub const PIN_UNLEASED: i32 = -2;

/// The call does not apply to that entry's mode, or the level word is not a level.
pub const PIN_MODE: i32 = -3;

/// No sample yet, or no period stored before a pulse.
pub const PIN_NOT_READY: i32 = -4;

/// Off the timer's period list, a retune, or a pulse outside the period.
pub const PIN_CONFLICT: i32 = -5;

/// Why a pin call did not finish. The vtable returns [`PinError::code`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PinError {
    /// Null entry, null `out`, or an index outside the list.
    Unavailable,
    /// No row for that index.
    Unleased,
    /// The call does not apply to that entry's mode, or the level word is not a level.
    Mode,
    /// No sample yet, or no period stored before a pulse.
    NotReady,
    /// Off the allowlist, a timer retune, or a pulse outside the period.
    Conflict,
}

impl PinError {
    /// Vtable integer for this error.
    pub const fn code(self) -> i32 {
        match self {
            PinError::Unavailable => PIN_UNAVAILABLE,
            PinError::Unleased => PIN_UNLEASED,
            PinError::Mode => PIN_MODE,
            PinError::NotReady => PIN_NOT_READY,
            PinError::Conflict => PIN_CONFLICT,
        }
    }

    /// Map a vtable integer. Any other negative code is [`PinError::Unavailable`].
    pub const fn from_code(code: i32) -> Self {
        match code {
            PIN_UNLEASED => PinError::Unleased,
            PIN_MODE => PinError::Mode,
            PIN_NOT_READY => PinError::NotReady,
            PIN_CONFLICT => PinError::Conflict,
            _ => PinError::Unavailable,
        }
    }
}

/// One pin an image needs. The list is ordered. `mode` is a mask and carries no catalog id.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PinNeed {
    /// Bits from [`PIN_MODE_MASK`]. A set bit means this entry accepts that mode.
    pub mode: u32,
}

/// `send` or `recv` cannot finish in this poll. A byte count is never negative.
pub const SOCK_PENDING: i32 = -2;

/// `try_send` on a ring that is already at its cap. No packet is checked out.
pub const SOCK_FULL: i32 = -3;

/// `send` or `recv` on a ring whose last handle has closed it.
pub const SOCK_CLOSED: i32 = -4;

/// A datagram longer than [`PACKET_BYTES`]. The ring is unchanged.
pub const SOCK_TOO_BIG: i32 = -5;

/// Cap type, zero, above the board cap, or a second open that disagrees.
pub const SOCK_BAD_CAP: i32 = -6;

/// Empty name, a name past 32 bytes, or no ring under that name for `try_send`.
pub const SOCK_BAD_NAME: i32 = -7;

/// Bytes one pool packet carries. A longer datagram is [`SOCK_TOO_BIG`].
pub const PACKET_BYTES: usize = 1500;

/// Packets one datagram or kernel-event socket may hold.
pub const PACKET_CAP: u32 = 8;

/// Payload bytes one stream may hold.
pub const BYTE_CAP: u32 = 4096;

/// Sender id on a datagram from `try_send`. It matches no loaded image.
pub const KERNEL_ID: u32 = u32::MAX;

/// First four bytes of `OS_APP_HEADER`. ASCII `OSP1`.
///
/// The loader reads this before `abi` and refuses the image when the bytes are
/// not `OSP1`. No grant is reserved. It only marks the slot as an image this
/// kernel knows how to read. The ABI check is the next field.
pub const MAGIC: u32 = 0x4F53_5031;

/// Image stack reserved at the top of a grant. Substep 1 of the step 2 plan.
pub const STACK_BYTES: usize = 1024;

/// How long one `app_poll` may run, in microseconds.
pub const POLL_BUDGET_US: u64 = 1_000;

/// What a cdylib exports as `OS_APP_HEADER`. The loader calls `entry` and does not
/// guess a symbol name.
#[repr(C)]
pub struct AppHeader {
    /// [`MAGIC`]. ASCII `OSP1`. The loader refuses any other value.
    pub magic: u32,
    pub abi: u16,
    pub _pad_abi: u16,
    pub grant_bytes: u32,
    /// Transport window in this image's grant. Zero lends nothing.
    pub window_bytes: u32,
    pub entry: extern "C" fn(*mut AppCtx) -> PollStatus,
    /// Length of [`Self::pins`]. Zero still receives the pin pointers.
    pub pin_count: u16,
    pub _pad_pins: HeaderPad,
    /// Modes, in order. A pointer outside the image is refused.
    pub pins: *const PinNeed,
}

/// Bytes between `pin_count` and `pins`. Two on a 32-bit target, six on a 64-bit target.
#[cfg(target_pointer_width = "32")]
pub type HeaderPad = u16;
/// Bytes between `pin_count` and `pins`. Two on a 32-bit target, six on a 64-bit target.
#[cfg(target_pointer_width = "64")]
pub type HeaderPad = [u16; 3];

/// The padding a header literal stores. It is zero.
pub const fn pin_pad() -> HeaderPad {
    #[cfg(target_pointer_width = "32")]
    {
        0
    }
    #[cfg(target_pointer_width = "64")]
    {
        [0; 3]
    }
}

const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(AppHeader, magic) == 0);
    assert!(offset_of!(AppHeader, abi) == 4);
    assert!(offset_of!(AppHeader, _pad_abi) == 6);
    assert!(offset_of!(AppHeader, grant_bytes) == 8);
    assert!(offset_of!(AppHeader, window_bytes) == 12);
    assert!(offset_of!(AppHeader, entry) == 16);
};
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(offset_of!(AppHeader, pin_count) == 20);
    assert!(offset_of!(AppHeader, _pad_pins) == 22);
    assert!(offset_of!(AppHeader, pins) == 24);
    assert!(size_of::<AppHeader>() == 28);
};
#[cfg(target_pointer_width = "64")]
const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(offset_of!(AppHeader, pin_count) == 24);
    assert!(offset_of!(AppHeader, _pad_pins) == 26);
    assert!(offset_of!(AppHeader, pins) == 32);
    assert!(size_of::<AppHeader>() == 40);
};

/// The header is a constant blob. `pins` addresses immutable [`PinNeed`] entries.
unsafe impl Sync for AppHeader {}

/// Pointer and length of a transport window. The bytes stay in the caller's grant.
#[repr(C)]
pub struct LendSpan {
    pub ptr: *mut u8,
    pub len: u32,
}

/// Passed into every vtable call. `future` belongs to `bereg-api`. The kernel does not read it.
///
/// `generation` starts at 0. Kill bumps it. A copy saved before the kill does not
/// match the context now stored for that id, so `free` through the copy returns -1.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct AppCtx {
    pub id: u32,
    pub generation: u32,
    pub vtable: *const Vtable,
    pub future: *mut u8,
}

/// Return from `app_poll` and from `sleep`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PollStatus {
    Ready = 0,
    Pending = 1,
}

/// Datagram, stream, or kernel event. The integer is the vtable `kind`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SocketKind {
    Datagram = 0,
    Stream = 1,
    KernelEvent = 2,
}

/// Cap chosen at `open`. [`Cap::Packets`] counts datagrams. [`Cap::Bytes`] counts payload bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cap {
    /// Unread datagrams. One send counts as one.
    Packets(u32),
    /// Unread payload bytes. A stream send copies until this cap.
    Bytes(u32),
}

impl Cap {
    /// Kind in the high 16 bits, limit in the low 16 bits.
    ///
    /// [`Cap::Packets`] below 65536 is the same word the old depth argument was.
    pub const fn encode(self) -> Option<u32> {
        let (kind, limit) = match self {
            Cap::Packets(limit) => (0, limit),
            Cap::Bytes(limit) => (1, limit),
        };
        if limit > 0xFFFF {
            None
        } else {
            Some((kind << 16) | limit)
        }
    }
}

/// Calls an image can make. `try_send` is not here. The kernel calls that.
///
/// The pin entries are filled for every loaded image, including `pin_count` 0.
/// An entry introduced above that image's `abi` stays null. The index is the
/// position in that image's pin list. No entry takes a catalog id, a pad, or a
/// config row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vtable {
    pub alloc: extern "C" fn(*mut AppCtx, size: u32, align: u32) -> *mut u8,
    pub free: extern "C" fn(*mut AppCtx, *mut u8) -> i32,
    pub sleep: extern "C" fn(*mut AppCtx, us: u32) -> i32,
    /// ABI of the kernel that is running. Not the number this image was built for.
    pub abi_version: extern "C" fn(*mut AppCtx) -> u16,
    /// Open `name` at `cap`. `cap` is [`Cap::encode`]. The returned id is the ring.
    /// A second open of the same name, kind, and cap returns that id.
    pub open:
        extern "C" fn(*mut AppCtx, kind: u32, name: *const u8, name_len: u32, cap: u32) -> i32,
    /// Copy `len` bytes in. `dest` below 0 wakes the oldest waiter. A non-negative `dest` wakes only that image.
    pub send: extern "C" fn(*mut AppCtx, socket: i32, bytes: *const u8, len: u32, dest: i32) -> i32,
    /// Copy out at most `len` bytes. `sender` receives the image id the kernel stamped.
    pub recv:
        extern "C" fn(*mut AppCtx, socket: i32, bytes: *mut u8, len: u32, sender: *mut u32) -> i32,
    /// Drop one handle. The last handle on an empty ring wakes a parked peer.
    pub close: extern "C" fn(*mut AppCtx, socket: i32) -> i32,
    /// Pass the caller's transport window by pointer, or read the span a lend holds.
    ///
    /// The caller names `callee`. A length that fits returns [`PollStatus::Pending`]
    /// and the executor polls that image. The callee receives the pointer and length
    /// in `out` and returns 0. [`KERNEL_ID`] with `len == 0` reads this image's window
    /// and does not suspend. A length past the window returns -1 and leaves `out`
    /// unchanged. A call with no lend held writes a null span and returns -1.
    pub lend: extern "C" fn(*mut AppCtx, callee: u32, len: u32, out: *mut LendSpan) -> i32,
    /// Writes 1 or 0. Null when this image's `abi` is older than the call.
    pub pin_leased: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
    /// Drives the bound pin to [`PIN_LOW`] or [`PIN_HIGH`]. Null when this image's `abi` is older than the call.
    pub pin_set_level: Option<extern "C" fn(*mut AppCtx, index: u32, level: u32) -> i32>,
    /// Arms a leased gpio entry. Null when this image's `abi` is older than the call.
    pub pin_listen: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
    /// Writes the stored voltage. Null when this image's `abi` is older than the call.
    pub pin_level: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
    /// Drops that entry's row. Null when this image's `abi` is older than the call.
    pub pin_remove: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
    /// Stores a period on a leased pwm entry. Null when this image's `abi` is older than the call.
    pub pin_set_period: Option<extern "C" fn(*mut AppCtx, index: u32, period_us: u32) -> i32>,
    /// Stores a pulse on a leased pwm entry. Null when this image's `abi` is older than the call.
    pub pin_set_pulse: Option<extern "C" fn(*mut AppCtx, index: u32, pulse_us: u32) -> i32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn abi_version(_ctx: *mut AppCtx) -> u16 {
        ABI_VERSION
    }

    extern "C" fn alloc(_ctx: *mut AppCtx, _size: u32, _align: u32) -> *mut u8 {
        core::ptr::null_mut()
    }

    extern "C" fn free(_ctx: *mut AppCtx, _ptr: *mut u8) -> i32 {
        0
    }

    extern "C" fn sleep(_ctx: *mut AppCtx, _us: u32) -> i32 {
        PollStatus::Ready as i32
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

    #[test]
    fn abi_constants() {
        assert_eq!(MIN_ABI, 4);
        assert_eq!(ABI_VERSION, 4);
        assert!(abi_accepted(ABI_VERSION));
        assert!(!abi_accepted(MIN_ABI - 1));
        assert!(!abi_accepted(ABI_VERSION + 1));
        assert!(pin_entry(MIN_ABI, PIN_CALL_ABI, 1u8).is_some());
        assert!(mode_word_is_known(PIN_PWM | PIN_GPIO));
        assert!(!mode_word_is_known(0));
        assert!(!mode_word_is_known(8));
        assert_eq!(SOCK_PENDING, -2);
        assert_eq!(SOCK_FULL, -3);
        assert_eq!(SOCK_CLOSED, -4);
        assert_eq!(SOCK_TOO_BIG, -5);
        assert_eq!(SOCK_BAD_CAP, -6);
        assert_eq!(SOCK_BAD_NAME, -7);
        assert_eq!(PACKET_BYTES, 1500);
        assert_eq!(PACKET_CAP, 8);
        assert_eq!(BYTE_CAP, 4096);
        assert_eq!(Cap::Packets(4).encode(), Some(4));
        assert_eq!(Cap::Bytes(4096).encode(), Some((1 << 16) | 4096));
        assert_eq!(Cap::Packets(0x1_0000).encode(), None);
        assert_eq!(KERNEL_ID, u32::MAX);
        assert_eq!(MAGIC, 0x4F53_5031);
        assert_eq!(PollStatus::Ready as i32, 0);
        assert_eq!(PollStatus::Pending as i32, 1);
        assert_eq!(SocketKind::Datagram as u32, 0);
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
            pin_set_period: None,
            pin_set_pulse: None,
        };
        assert_eq!((table.abi_version)(core::ptr::null_mut()), 4);
    }

    #[test]
    fn older_abi_nulls_the_new_entry() {
        assert!(pin_entry(MIN_ABI, ABI_VERSION + 1, 1u8).is_none());
        assert_eq!(pin_entry(ABI_VERSION + 1, ABI_VERSION + 1, 1u8), Some(1));
        assert_eq!(ABI_VERSION, 4);
    }
}
