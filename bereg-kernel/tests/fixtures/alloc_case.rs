//! One alloc case, selected by `OS_APP_CASE` before the poll.
//!
//! 1 drop and alloc again, 2 size zero, 3 alignment, 4 free a stack address,
//! 5 fill the slab, 6 size 1501, 7 double free, 8 free `OS_APP_FOREIGN`, 9 free null.

use core::ptr;

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::AllocReport;

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_CASE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_FOREIGN: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
pub static mut OS_APP_REPORT: AllocReport = AllocReport::ZERO;

fn report() -> *mut AllocReport {
    ptr::addr_of_mut!(OS_APP_REPORT)
}

fn class_of(payload: *mut u8) -> u32 {
    if payload.is_null() {
        return u32::MAX;
    }
    unsafe { payload.sub(8).cast::<u32>().read() }
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    let case = OS_APP_CASE.load(Ordering::Relaxed);
    bereg_api::enter(ctx, || match case {
        1 => {
            let first = bereg_api::GrantBox::new([0u8; 20]).unwrap();
            let addr = first.addr();
            drop(first);
            let second = bereg_api::GrantBox::new([0u8; 20]).unwrap();
            unsafe {
                let report = &mut *report();
                report.addr = addr as u64;
                report.addr2 = second.addr() as u64;
            }
        }
        2 => {
            let payload = bereg_api::alloc(0, 1);
            unsafe {
                let report = &mut *report();
                report.addr = payload as u64;
                report.class = class_of(payload);
                report.free_code = bereg_api::free(payload);
            }
        }
        3 => {
            let payload = bereg_api::alloc(4, 4);
            let rejected = bereg_api::alloc(8, 16);
            unsafe {
                let report = &mut *report();
                report.addr = payload as u64;
                report.addr2 = rejected as u64;
                report.align = (payload as usize % 8) as u32;
            }
        }
        4 => {
            let mut word = 0xA5A5_A5A5_u32;
            let code = bereg_api::free(ptr::addr_of_mut!(word).cast());
            unsafe {
                let report = &mut *report();
                report.free_code = code;
                report.value = word;
            }
        }
        5 => {
            let mut count = 0u32;
            loop {
                if bereg_api::alloc(1, 1).is_null() {
                    break;
                }
                count += 1;
                if count > 100 {
                    break;
                }
            }
            unsafe { (*report()).count = count };
        }
        6 => {
            let payload = bereg_api::alloc(1501, 1);
            unsafe { (*report()).addr = payload as u64 };
        }
        7 => {
            let payload = bereg_api::alloc(20, 1);
            let first = bereg_api::free(payload);
            let second = bereg_api::free(payload);
            let again = bereg_api::alloc(20, 1);
            unsafe {
                let report = &mut *report();
                report.addr = payload as u64;
                report.addr2 = again as u64;
                report.free_code = first;
                report.free_code2 = second;
            }
        }
        8 => {
            let foreign = OS_APP_FOREIGN.load(Ordering::Relaxed) as *mut u8;
            let code = bereg_api::free(foreign);
            unsafe {
                let report = &mut *report();
                report.addr = foreign as u64;
                report.free_code = code;
            }
        }
        9 => {
            let code = bereg_api::free(ptr::null_mut());
            unsafe { (*report()).free_code = code };
        }
        _ => {}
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
