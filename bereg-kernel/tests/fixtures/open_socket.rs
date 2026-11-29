//! Opens `"control.cmd"` at `OS_APP_DEPTH` and stores the ring id.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DEPTH: AtomicU32 = AtomicU32::new(4);

#[no_mangle]
pub static OS_APP_OPEN: AtomicI32 = AtomicI32::new(-1);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::enter(ctx, || {
        let depth = OS_APP_DEPTH.load(Ordering::Relaxed);
        let code = match bereg_api::socket(SocketKind::Datagram, "control.cmd", Cap::Packets(depth)) {
            Ok(socket) => socket.id(),
            Err(err) => err.code(),
        };
        OS_APP_OPEN.store(code, Ordering::Relaxed);
    });
    PollStatus::Ready
}

#[no_mangle]
pub static OS_APP_HEADER: AppHeader = AppHeader {
    magic: MAGIC,
    abi: ABI_VERSION,
    _pad_abi: 0,
    grant_bytes: 4096,
    window_bytes: 0,
    entry: app_poll,
    pin_count: 0,
    _pad_pins: bereg_abi::pin_pad(),
    pins: core::ptr::null(),
};
