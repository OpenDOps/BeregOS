//! `pin_count` is 0. The pin entries are filled. Every index is outside the list.

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_PIN_LEASED: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_LEVEL: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_LISTEN: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_REMOVE: AtomicI32 = AtomicI32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::enter(ctx, || {
        OS_APP_PIN_LEASED.store(code(bereg_api::pin_leased(0)), Ordering::Relaxed);
        OS_APP_PIN_LEVEL.store(code(bereg_api::pin_set_level(0, 1)), Ordering::Relaxed);
        OS_APP_PIN_LISTEN.store(code(bereg_api::pin_listen(0)), Ordering::Relaxed);
        OS_APP_PIN_REMOVE.store(code(bereg_api::pin_remove(0)), Ordering::Relaxed);
    });
    PollStatus::Ready
}

fn code<T>(result: Result<T, bereg_api::PinError>) -> i32 {
    if result.is_err() {
        -1
    } else {
        0
    }
}

#[no_mangle]
pub static OS_APP_HEADER: AppHeader = AppHeader {
    magic: MAGIC,
    abi: ABI_VERSION,
    grant_bytes: 4096,
    window_bytes: 0,
    entry: app_poll,
    pin_count: 0,
    pins: core::ptr::null(),
};
