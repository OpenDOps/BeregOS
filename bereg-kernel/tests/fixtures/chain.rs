//! A calls B on `motion.command`. B calls D on `drive.command`.
//!
//! `OS_APP_ROLE`: `0` D receives, replies, then spins. `1` A sends and awaits.
//! `2` B receives, calls D, then reads the reply.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DROPS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_GO: AtomicU32 = AtomicU32::new(0);

/// Four bytes D sends to B before the spin.
const SENT: u32 = 0x1122_3344;

struct DropCount(u32);

impl Drop for DropCount {
    fn drop(&mut self) {
        OS_APP_DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

fn spin() {
    OS_APP_SPINNING.store(1, Ordering::Release);
    while OS_APP_GO.load(Ordering::Acquire) == 0 {
        core::hint::spin_loop();
    }
}

async fn caller() {
    let held = bereg_api::GrantBox::new(DropCount(1)).expect("box");
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    bereg_api::send(&command, &0xA5A5_0001u32.to_le_bytes())
        .await
        .expect("send");
    let mut buf = [0u8; 4];
    let _reply = bereg_api::recv(&status, &mut buf).await;
    drop(held);
    std::mem::forget(status);
}

async fn middle() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let drive =
        bereg_api::socket(SocketKind::Datagram, "drive.command", Cap::Packets(4)).expect("drive");
    let drive_status =
        bereg_api::socket(SocketKind::Datagram, "drive.status", Cap::Packets(4)).expect("status");
    let mut buf = [0u8; 4];
    bereg_api::recv(&command, &mut buf).await.expect("command");
    bereg_api::send(&drive, &0xB0B0_0002u32.to_le_bytes())
        .await
        .expect("send");
    let mut reply = [0u8; 4];
    bereg_api::recv(&drive_status, &mut reply)
        .await
        .expect("reply");
    OS_APP_RX.store(u32::from_le_bytes(reply), Ordering::Relaxed);
    spin();
    std::mem::forget(drive_status);
}

async fn inner() {
    let drive =
        bereg_api::socket(SocketKind::Datagram, "drive.command", Cap::Packets(4)).expect("drive");
    let drive_status =
        bereg_api::socket(SocketKind::Datagram, "drive.status", Cap::Packets(4)).expect("status");
    let mut buf = [0u8; 4];
    let message = bereg_api::recv(&drive, &mut buf).await.expect("command");
    bereg_api::reply(&drive_status, &SENT.to_le_bytes(), message.sender)
        .await
        .expect("reply");
    let held = bereg_api::GrantBox::new(DropCount(1)).expect("box");
    spin();
    drop(held);
    std::mem::forget(drive_status);
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    match OS_APP_ROLE.load(Ordering::Relaxed) {
        1 => bereg_api::poll(ctx, caller),
        2 => bereg_api::poll(ctx, middle),
        _ => bereg_api::poll(ctx, inner),
    }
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
