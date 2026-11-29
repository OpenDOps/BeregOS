//! No-push fixtures. Each role is its own future so the image stack stays small.
//!
//! `OS_APP_ROLE`: 0 command waiter, 1 caller, 2 packet waiter, 3 queued image.
//! `OS_APP_SCRIPT` selects the future and stays fixed for every poll of that image.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, RawWaker, RawWakerVTable, Waker};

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

/// Phase the image is spinning in. The test waits on this, then advances `OS_APP_GO`.
#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

/// Spin loops run while this is below the phase they were entered with.
#[no_mangle]
pub static OS_APP_GO: AtomicU32 = AtomicU32::new(0);

const KEPT: u32 = 0xA5A5_11AD;
const CYCLE: u32 = 0xC1C1_E005;

fn spin_until(phase: u32) {
    OS_APP_SPINNING.store(phase, Ordering::Release);
    while OS_APP_GO.load(Ordering::Acquire) < phase {
        core::hint::spin_loop();
    }
}

unsafe fn noop_clone(_: *const ()) -> RawWaker {
    raw_noop()
}
unsafe fn noop_wake(_: *const ()) {}
unsafe fn noop_wake_by_ref(_: *const ()) {}
unsafe fn noop_drop(_: *const ()) {}

fn raw_noop() -> RawWaker {
    static VTABLE: RawWakerVTable =
        RawWakerVTable::new(noop_clone, noop_wake, noop_wake_by_ref, noop_drop);
    RawWaker::new(core::ptr::null(), &VTABLE)
}

fn noop_waker() -> Waker {
    unsafe { Waker::from_raw(raw_noop()) }
}

/// Arm a sleep deadline without parking this poll on it.
fn arm_sleep(us: u32) {
    let mut sleep = core::pin::pin!(bereg_api::sleep(us));
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let _ = std::future::Future::poll(sleep.as_mut(), &mut cx);
}

fn command() -> bereg_api::Socket {
    bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4)).expect("command")
}

fn status() -> bereg_api::Socket {
    bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status")
}

fn net() -> bereg_api::Socket {
    bereg_api::socket(SocketKind::Datagram, "net.packet", Cap::Packets(4)).expect("net")
}

async fn cycle_reply() {
    let command = command();
    let status = status();
    let mut buf = [0u8; 4];
    let message = bereg_api::recv(&command, &mut buf).await.expect("command");
    bereg_api::reply(&status, &CYCLE.to_le_bytes(), message.sender)
        .await
        .expect("reply");
    let _again = bereg_api::recv(&command, &mut buf).await;
}

async fn recv_then_wait() {
    let command = command();
    let mut buf = [0u8; 4];
    let _message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    let _again = bereg_api::recv(&command, &mut buf).await;
}

async fn reply_after_spin() {
    let command = command();
    let mut buf = [0u8; 4];
    let message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    spin_until(1);
    let status = status();
    bereg_api::reply(&status, b"pong", message.sender)
        .await
        .expect("reply");
    let _again = bereg_api::recv(&command, &mut buf).await;
}

async fn arm_and_recv() {
    let command = command();
    arm_sleep(1_000);
    let mut buf = [0u8; 4];
    let _message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
}

async fn cycle_caller() {
    let command = command();
    let status = status();
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    std::mem::forget(command);
    std::mem::forget(status);
}

async fn send_and_wait() {
    let command = command();
    let status = status();
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    let _reply = bereg_api::recv(&status, &mut buf).await;
    std::mem::forget(status);
}

async fn send_only() {
    let command = command();
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
}

async fn spin_then_call() {
    let kept = KEPT;
    spin_until(1);
    let command = command();
    let status = status();
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_WORD.store(kept, Ordering::Relaxed);
    std::mem::forget(command);
    std::mem::forget(status);
}

async fn share() {
    let command = command();
    let status = status();
    let bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    bereg_api::send(&command, &bytes).await.expect("send");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("reply");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    spin_until(1);
    std::mem::forget(command);
    std::mem::forget(status);
}

async fn net_recv() {
    let net = net();
    let mut buf = [0u8; 4];
    let _packet = bereg_api::recv(&net, &mut buf).await.expect("packet");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
}

async fn net_then_spin() {
    let net = net();
    let mut buf = [0u8; 4];
    let _packet = bereg_api::recv(&net, &mut buf).await.expect("packet");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    spin_until(1);
}

async fn sleeper() {
    bereg_api::sleep(10_000).await;
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    let script = OS_APP_SCRIPT.load(Ordering::Relaxed);
    match OS_APP_ROLE.load(Ordering::Relaxed) {
        1 => match script {
            1 => bereg_api::poll(ctx, send_and_wait),
            2 => bereg_api::poll(ctx, send_only),
            3 => bereg_api::poll(ctx, spin_then_call),
            4 => bereg_api::poll(ctx, share),
            _ => bereg_api::poll(ctx, cycle_caller),
        },
        2 => match script {
            1 => bereg_api::poll(ctx, net_then_spin),
            _ => bereg_api::poll(ctx, net_recv),
        },
        3 => bereg_api::poll(ctx, sleeper),
        _ => match script {
            1 => bereg_api::poll(ctx, recv_then_wait),
            2 => bereg_api::poll(ctx, reply_after_spin),
            3 => bereg_api::poll(ctx, arm_and_recv),
            _ => bereg_api::poll(ctx, cycle_reply),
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
