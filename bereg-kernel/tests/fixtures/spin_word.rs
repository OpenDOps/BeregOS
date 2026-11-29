//! Spins with a live box and one word on the stack.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DROPS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_WORD_ADDR: AtomicU64 = AtomicU64::new(0);

struct DropCount(u32);

impl Drop for DropCount {
    fn drop(&mut self) {
        OS_APP_DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::enter(ctx, || {
        let held = bereg_api::GrantBox::new(DropCount(1)).unwrap();
        let word = AtomicU64::new(0x0123_4567_89AB_CDEF);
        OS_APP_WORD_ADDR.store(&word as *const AtomicU64 as u64, Ordering::Release);
        OS_APP_SPINNING.store(1, Ordering::Release);
        while OS_APP_SPINNING.load(Ordering::Acquire) == 1 {
            core::hint::spin_loop();
        }
        drop(held);
        core::hint::black_box(word.load(Ordering::Relaxed));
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
