//! Parks on a kernel-event socket. The image only recvs.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_LEN: AtomicU32 = AtomicU32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let sock = bereg_api::socket(SocketKind::KernelEvent, "sensor.temp", Cap::Packets(4)).expect("open");
        let mut buf = [0u8; 4];
        let message = bereg_api::recv(&sock, &mut buf).await.expect("recv");
        OS_APP_LEN.store(message.len as u32, Ordering::Relaxed);
        OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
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
