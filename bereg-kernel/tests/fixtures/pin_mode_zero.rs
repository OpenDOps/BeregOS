//! One entry's mode is 0. That is not pwm, gpio, or pdm.

use bereg_abi::{AppCtx, AppHeader, PinNeed, PollStatus, ABI_VERSION, MAGIC};

static PINS: PinNeed = PinNeed { mode: 0 };

extern "C" fn app_poll(_ctx: *mut AppCtx) -> PollStatus {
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
