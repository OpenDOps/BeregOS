//! `grant_bytes` is the whole test pool, above `grant_cap`.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};

extern "C" fn app_poll(_ctx: *mut AppCtx) -> PollStatus {
    PollStatus::Ready
}

#[no_mangle]
pub static OS_APP_HEADER: AppHeader = AppHeader {
    magic: MAGIC,
    abi: ABI_VERSION,
    grant_bytes: 16_384,
    window_bytes: 0,
    entry: app_poll,
    pin_count: 0,
    pins: core::ptr::null(),
};
