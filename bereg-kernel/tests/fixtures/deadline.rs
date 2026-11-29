//! Shared-deadline fixtures. Each role is its own future so the image stack stays small.
//!
//! `OS_APP_ROLE`: 0 command waiter, 1 caller, 2 higher image.
//! `OS_APP_SCRIPT` selects the future and stays fixed for every poll of that image.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SCRIPT: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_TX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_WORD: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DROPS: AtomicU32 = AtomicU32::new(0);

/// Phase the image is spinning in. The test waits on this, then advances `OS_APP_GO`.
#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

/// Spin loops run while this is below the phase they were entered with.
#[no_mangle]
pub static OS_APP_GO: AtomicU32 = AtomicU32::new(0);

const KEPT: u32 = 0xA5A5_11AD;

struct DropCount(u32);

impl Drop for DropCount {
    fn drop(&mut self) {
        OS_APP_DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

fn spin_until(phase: u32) {
    OS_APP_SPINNING.store(phase, Ordering::Release);
    while OS_APP_GO.load(Ordering::Acquire) < phase {
        core::hint::spin_loop();
    }
}

fn hold_and_spin() {
    let held = bereg_api::GrantBox::new(DropCount(1)).expect("box");
    spin_until(1);
    drop(held);
}

async fn share() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    let kept = KEPT;
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    OS_APP_WORD.store(kept, Ordering::Relaxed);
    spin_until(1);
    std::mem::forget(status);
}

async fn kill_before_send() {
    hold_and_spin();
}

async fn kill_after_send() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    hold_and_spin();
}

async fn kill_after_reply() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    let kept = KEPT;
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    OS_APP_WORD.store(kept, Ordering::Relaxed);
    std::mem::forget(status);
    hold_and_spin();
}

async fn preempt_then_call() {
    let kept = KEPT;
    spin_until(1);
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    OS_APP_WORD.store(kept, Ordering::Relaxed);
    spin_until(2);
    std::mem::forget(status);
}

async fn preempt_twice() {
    let kept = KEPT;
    spin_until(1);
    spin_until(2);
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_WORD.store(kept, Ordering::Relaxed);
    std::mem::forget(status);
}

async fn reply_after_spin() {
    let command =
        bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4)).expect("command");
    let mut buf = [0u8; 4];
    let message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    spin_until(1);
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    bereg_api::reply(&status, b"pong", message.sender)
        .await
        .expect("reply");
    let _again = bereg_api::recv(&command, &mut buf).await;
}

async fn kill_after_recv() {
    let command =
        bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4)).expect("command");
    let mut buf = [0u8; 4];
    let _message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    hold_and_spin();
}

async fn read_and_park() {
    let command =
        bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4)).expect("command");
    let mut buf = [0u8; 4];
    let _message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    let _again = bereg_api::recv(&command, &mut buf).await;
}

async fn sleeper() {
    bereg_api::sleep(10_000).await;
}

/// Parked on a 1 ms sleep. The preempt continuation is the spin.
async fn preempt_once() {
    bereg_api::sleep(1_000).await;
    spin_until(1);
}

/// Parked on a 1 ms sleep. Each preempt continuation spins, and the first one sleeps again.
async fn preempt_twice_c() {
    bereg_api::sleep(1_000).await;
    spin_until(1);
    bereg_api::sleep(1_000).await;
    spin_until(2);
}

async fn short_sleep() {
    bereg_api::sleep(1_000).await;
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    let script = OS_APP_SCRIPT.load(Ordering::Relaxed);
    match OS_APP_ROLE.load(Ordering::Relaxed) {
        1 => match script {
            1 => bereg_api::poll(ctx, kill_before_send),
            2 => bereg_api::poll(ctx, kill_after_send),
            3 => bereg_api::poll(ctx, kill_after_reply),
            4 => bereg_api::poll(ctx, preempt_then_call),
            5 => bereg_api::poll(ctx, preempt_twice),
            _ => bereg_api::poll(ctx, share),
        },
        2 => match script {
            1 => bereg_api::poll(ctx, preempt_once),
            2 => bereg_api::poll(ctx, preempt_twice_c),
            3 => bereg_api::poll(ctx, short_sleep),
            _ => bereg_api::poll(ctx, sleeper),
        },
        _ => match script {
            1 => bereg_api::poll(ctx, kill_after_recv),
            3 => bereg_api::poll(ctx, read_and_park),
            _ => bereg_api::poll(ctx, reply_after_spin),
        },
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
