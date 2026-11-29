//! `pins` points at a static in this image.

use std::sync::atomic::{AtomicU32, Ordering};

use bereg_abi::{AppCtx, AppHeader, PinNeed, PollStatus, ABI_VERSION, MAGIC, PIN_PWM};

static PINS: PinNeed = PinNeed { mode: PIN_PWM };

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

extern "C" fn app_poll(_ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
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
    pin_count: 1,
    _pad_pins: bereg_abi::pin_pad(),
    pins: &PINS,
};
