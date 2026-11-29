//! Spins until `OS_APP_RELEASE` is 1, then allocates one block.

use core::ptr;

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::AllocReport;

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RELEASE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static mut OS_APP_REPORT: AllocReport = AllocReport::ZERO;

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::enter(ctx, || {
        OS_APP_SPINNING.store(1, Ordering::Release);
        while OS_APP_RELEASE.load(Ordering::Acquire) == 0 {
            core::hint::spin_loop();
        }
        let payload = bereg_api::alloc(20, 1);
        unsafe { (*ptr::addr_of_mut!(OS_APP_REPORT)).addr = payload as u64 };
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
