//! Sleeps, counts the continuation, then spins until `OS_APP_RELEASE`.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_CONTINUATIONS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RELEASE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SLEEP_US: AtomicU32 = AtomicU32::new(1_000);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    let us = OS_APP_SLEEP_US.load(Ordering::Relaxed);
    bereg_api::poll(ctx, || async move {
        bereg_api::sleep(us).await;
        OS_APP_CONTINUATIONS.fetch_add(1, Ordering::Relaxed);
        OS_APP_SPINNING.store(1, Ordering::Release);
        while OS_APP_RELEASE.load(Ordering::Acquire) == 0 {
            core::hint::spin_loop();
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
