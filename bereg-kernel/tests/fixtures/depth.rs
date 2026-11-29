//! Fills a depth-4 datagram socket. Mode 1 then keeps sending.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SENT: AtomicU32 = AtomicU32::new(0);

/// `0` sends a batch, sleeps, then sends once more. `1` sleeps, then loops.
#[no_mangle]
pub static OS_APP_MODE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_BATCH: AtomicU32 = AtomicU32::new(4);

#[no_mangle]
pub static OS_APP_SIZE: AtomicU32 = AtomicU32::new(4);

#[no_mangle]
pub static OS_APP_SLEEP_US: AtomicU32 = AtomicU32::new(1_000);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let sock = bereg_api::socket(SocketKind::Datagram, "control.cmd", Cap::Packets(4)).expect("open");
        let mode = OS_APP_MODE.load(Ordering::Relaxed);
        let gap = OS_APP_SLEEP_US.load(Ordering::Relaxed);
        let size = OS_APP_SIZE.load(Ordering::Relaxed).min(64) as usize;
        let mut payload = [0u8; 64];
        payload[..size].fill(0x5A);
        if mode == 1 {
            bereg_api::sleep(gap).await;
        }
        let batch = OS_APP_BATCH.load(Ordering::Relaxed);
        for _ in 0..batch {
            bereg_api::send(&sock, &payload[..size]).await.expect("send");
            OS_APP_SENT.fetch_add(1, Ordering::Relaxed);
        }
        if mode == 0 {
            bereg_api::sleep(gap).await;
            bereg_api::send(&sock, &payload[..size]).await.expect("send");
        } else {
            loop {
                bereg_api::send(&sock, &payload[..size]).await.expect("send");
                OS_APP_SENT.fetch_add(1, Ordering::Relaxed);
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
