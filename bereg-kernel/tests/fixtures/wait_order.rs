//! Awaits `recv`, or sends `OS_APP_SENDS` datagrams. A non-zero gap sleeps between sends.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_CONTINUATIONS: AtomicU32 = AtomicU32::new(0);

/// `1` sends. `0` awaits recv.
#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SENDS: AtomicU32 = AtomicU32::new(1);

/// Sleep between sends, after the first. Zero sends them in one poll.
#[no_mangle]
pub static OS_APP_SLEEP_US: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_TX: AtomicU32 = AtomicU32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let sock = bereg_api::socket(SocketKind::Datagram, "control.cmd", Cap::Packets(4)).expect("open");
        if OS_APP_ROLE.load(Ordering::Relaxed) == 1 {
            let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
            let sends = OS_APP_SENDS.load(Ordering::Relaxed).max(1);
            let gap = OS_APP_SLEEP_US.load(Ordering::Relaxed);
            for index in 0..sends {
                if index > 0 && gap > 0 {
                    bereg_api::sleep(gap).await;
                }
                bereg_api::send(&sock, &bytes).await.expect("send");
            }
        } else {
            let mut buf = [0u8; 4];
            bereg_api::recv(&sock, &mut buf).await.expect("recv");
            OS_APP_CONTINUATIONS.fetch_add(1, Ordering::Relaxed);
        }
    })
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
