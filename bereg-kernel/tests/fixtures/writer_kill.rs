//! A sends 4 bytes on `"control.cmd"` and returns. B awaits `recv`.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

/// `1` sends `OS_APP_TX`. `0` awaits recv and records the bytes or the error.
#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_TX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_LEN: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_ERR: AtomicI32 = AtomicI32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let sock = bereg_api::socket(SocketKind::Datagram, "control.cmd", Cap::Packets(4)).expect("open");
        if OS_APP_ROLE.load(Ordering::Relaxed) == 1 {
            let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
            bereg_api::send(&sock, &bytes).await.expect("send");
        } else {
            let mut buf = [0u8; 4];
            match bereg_api::recv(&sock, &mut buf).await {
                Ok(message) => {
                    OS_APP_LEN.store(message.len as u32, Ordering::Relaxed);
                    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
                }
                Err(err) => OS_APP_ERR.store(err.code(), Ordering::Relaxed),
            }
        }
    })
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
