//! Stores a grant box, awaits 10 ms, then reads that box again.

use core::ptr;

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::AppReport;

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static mut OS_APP_REPORT: AppReport = AppReport {
    sp: 0,
    addr: 0,
    before: 0,
    after: 0,
    abi: 0,
    resumed: 0,
};

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let boxed = bereg_api::GrantBox::new(0xA5A5_A5A5_u32).unwrap();
        unsafe {
            let report = &mut *ptr::addr_of_mut!(OS_APP_REPORT);
            report.addr = boxed.addr() as u64;
            report.before = *boxed.get();
        }
        bereg_api::sleep(10_000).await;
        unsafe {
            let report = &mut *ptr::addr_of_mut!(OS_APP_REPORT);
            report.after = *boxed.get();
            report.resumed = 1;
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
