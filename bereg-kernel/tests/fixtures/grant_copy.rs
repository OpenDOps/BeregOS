//! A sends a grant box. B receives a copy. A then overwrites the box.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

/// `1` allocates, sends, then overwrites the box. `0` awaits recv.
#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_ADDR: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
pub static OS_APP_BYTES: AtomicU32 = AtomicU32::new(0);

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    bereg_api::poll(ctx, || async {
        let sock = bereg_api::socket(SocketKind::Datagram, "control.cmd", Cap::Packets(4)).expect("open");
        if OS_APP_ROLE.load(Ordering::Relaxed) == 1 {
            let mut boxed = bereg_api::GrantBox::new(*b"PING").expect("box");
            OS_APP_ADDR.store(boxed.addr() as u64, Ordering::Relaxed);
            bereg_api::send(&sock, boxed.get()).await.expect("send");
            boxed.get_mut().copy_from_slice(b"XXXX");
            OS_APP_BYTES.store(u32::from_le_bytes(*boxed.get()), Ordering::Relaxed);
            core::mem::forget(boxed);
        } else {
            let mut buf = [0u8; 4];
            OS_APP_ADDR.store(buf.as_ptr() as u64, Ordering::Relaxed);
            bereg_api::recv(&sock, &mut buf).await.expect("recv");
            OS_APP_BYTES.store(u32::from_le_bytes(buf), Ordering::Relaxed);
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
