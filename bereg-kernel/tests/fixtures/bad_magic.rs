//! `magic` is not `OSP1`. The loader refuses this image before the ABI check.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION};

extern "C" fn app_poll(_ctx: *mut AppCtx) -> PollStatus {
    PollStatus::Ready
}

#[no_mangle]
pub static OS_APP_HEADER: AppHeader = AppHeader {
    magic: 0,
    abi: ABI_VERSION,
    _pad_abi: 0,
    grant_bytes: 4096,
    window_bytes: 0,
    entry: app_poll,
    pin_count: 0,
    _pad_pins: bereg_abi::pin_pad(),
    pins: core::ptr::null(),
};
