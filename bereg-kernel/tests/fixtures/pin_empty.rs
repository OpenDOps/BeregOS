//! `pin_count` is 0. The pin entries are filled. Every index is outside the list,
//! so each of the seven wrappers returns `Unavailable`.

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_PIN_LEASED: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_SET_LEVEL: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_LISTEN: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_LEVEL: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_REMOVE: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_SET_PERIOD: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_PIN_SET_PULSE: AtomicI32 = AtomicI32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::enter(ctx, || {
        OS_APP_PIN_LEASED.store(code(bereg_api::pin_leased(0)), Ordering::Relaxed);
        OS_APP_PIN_SET_LEVEL.store(code(bereg_api::pin_set_level(0, 1)), Ordering::Relaxed);
        OS_APP_PIN_LISTEN.store(code(bereg_api::pin_listen(0)), Ordering::Relaxed);
        OS_APP_PIN_LEVEL.store(code(bereg_api::pin_level(0)), Ordering::Relaxed);
        OS_APP_PIN_REMOVE.store(code(bereg_api::pin_remove(0)), Ordering::Relaxed);
        OS_APP_PIN_SET_PERIOD.store(code(bereg_api::pin_set_period(0, 20000)), Ordering::Relaxed);
        OS_APP_PIN_SET_PULSE.store(code(bereg_api::pin_set_pulse(0, 1500)), Ordering::Relaxed);
    });
    PollStatus::Ready
}

/// `-1` is `Unavailable`. Any other error is `-9`, so the gate sees a wrong variant.
fn code<T>(result: Result<T, bereg_api::PinError>) -> i32 {
    match result {
        Ok(_) => 0,
        Err(bereg_api::PinError::Unavailable) => -1,
        Err(_) => -9,
    }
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
