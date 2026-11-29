//! Spins until `OS_APP_FLAG`, drops the box, then awaits sleep.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DROPS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_FLAG: AtomicU32 = AtomicU32::new(0);

struct DropCount(u32);

impl Drop for DropCount {
    fn drop(&mut self) {
        OS_APP_DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async move {
        let held = bereg_api::GrantBox::new(DropCount(1)).unwrap();
        OS_APP_SPINNING.store(1, Ordering::Release);
        while OS_APP_FLAG.load(Ordering::Acquire) == 0 {
            core::hint::spin_loop();
        }
        drop(held);
        bereg_api::sleep(10_000).await;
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
