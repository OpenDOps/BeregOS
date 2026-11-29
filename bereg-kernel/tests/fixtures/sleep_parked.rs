//! Allocates, sleeps 100 ms, then allocates again and rereads the first box.

use core::ptr;

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::AllocReport;

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_CONTINUATIONS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static mut OS_APP_REPORT: AllocReport = AllocReport::ZERO;

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let first = bereg_api::GrantBox::new(0x1111_2222_u32).unwrap();
        unsafe {
            let report = &mut *ptr::addr_of_mut!(OS_APP_REPORT);
            report.addr = first.addr() as u64;
            report.value = *first.get();
        }
        bereg_api::sleep(100_000).await;
        let second = bereg_api::GrantBox::new(0x3333_4444_u32).unwrap();
        unsafe {
            let report = &mut *ptr::addr_of_mut!(OS_APP_REPORT);
            report.addr2 = second.addr() as u64;
            report.value = *first.get();
        }
        OS_APP_CONTINUATIONS.fetch_add(1, Ordering::Relaxed);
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
