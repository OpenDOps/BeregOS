//! One entry accepts pwm or gpio. The row binds one of those modes.

use bereg_abi::{AppCtx, AppHeader, PinNeed, PollStatus, ABI_VERSION, MAGIC, PIN_GPIO, PIN_PWM};

static PINS: PinNeed = PinNeed {
    mode: PIN_PWM | PIN_GPIO,
};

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
