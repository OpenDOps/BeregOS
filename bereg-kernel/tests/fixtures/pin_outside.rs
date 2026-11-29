//! `pins` does not point inside this image.

use bereg_abi::{AppCtx, AppHeader, PinNeed, PollStatus, ABI_VERSION, MAGIC};

extern "C" fn app_poll(_ctx: *mut AppCtx) -> PollStatus {
    PollStatus::Ready
}

#[no_mangle]
pub static OS_APP_HEADER: AppHeader = AppHeader {
    magic: MAGIC,
    abi: ABI_VERSION,
    grant_bytes: 4096,
    window_bytes: 0,
    entry: app_poll,
    pin_count: 1,
    pins: 1 as *const PinNeed,
};
