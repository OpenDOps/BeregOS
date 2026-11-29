//! Recv stores the stamped sender. Role 1 sends. Role 2 replies to `OS_APP_DEST`.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

/// `0` awaits recv. `1` sends. `2` replies to `OS_APP_DEST`.
#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_TX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_LEN: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SENDER: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DEST: AtomicU32 = AtomicU32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let sock = bereg_api::socket(SocketKind::Datagram, "control.cmd", Cap::Packets(4)).expect("open");
        let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
        match OS_APP_ROLE.load(Ordering::Relaxed) {
            1 => {
                bereg_api::send(&sock, &bytes).await.expect("send");
            }
            2 => {
                let dest = OS_APP_DEST.load(Ordering::Relaxed);
                bereg_api::reply(&sock, &bytes, dest).await.expect("reply");
            }
            _ => {
                let mut buf = [0u8; 4];
                let message = bereg_api::recv(&sock, &mut buf).await.expect("recv");
                OS_APP_LEN.store(message.len as u32, Ordering::Relaxed);
                OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
                OS_APP_SENDER.store(message.sender, Ordering::Relaxed);
            }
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
