//! A lends its transport window. B reads that pointer and writes the last byte.
//!
//! `OS_APP_ROLE`: `0` one `lend` with nothing held, `1` fill and await, `2` sleep,
//! `3` accept the span, `4` send and await a reply, `5` receive and lend back to the sender.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::task::{Context, Poll};

use bereg_abi::{AppCtx, AppHeader, LendSpan, PollStatus, ABI_VERSION, KERNEL_ID, MAGIC};
use bereg_api::{Cap, SocketKind};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DROPS: AtomicU32 = AtomicU32::new(0);

/// `0` calls `lend` once with nothing held. `1` fills the window and awaits.
/// `2` sleeps. `3` accepts the span. `4` sends and awaits a reply. `5` receives
/// and lends back to the sender. `6` lends while holding a box. `7` accepts,
/// writes the last byte, and spins while holding a box.
#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_DEST: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_ASK: AtomicU32 = AtomicU32::new(16);

#[no_mangle]
pub static OS_APP_CODE: AtomicI32 = AtomicI32::new(0);

#[no_mangle]
pub static OS_APP_ADDR: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
pub static OS_APP_LEN: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

/// `1` leaves the completion byte unset.
#[no_mangle]
pub static OS_APP_SKIP: AtomicU32 = AtomicU32::new(0);

/// After the span is held, call `lend` with this length. `0` skips the probe.
#[no_mangle]
pub static OS_APP_PROBE: AtomicU32 = AtomicU32::new(0);

/// `1` sleeps after the completion byte, then calls `lend` on the next poll.
#[no_mangle]
pub static OS_APP_AGAIN: AtomicU32 = AtomicU32::new(0);

/// `1` loops inside the lend until [`OS_APP_GO`] is set.
#[no_mangle]
pub static OS_APP_SPIN: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_SPINNING: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_GO: AtomicU32 = AtomicU32::new(0);

async fn caller() {
    let Some(span) = bereg_api::window() else {
        return;
    };
    OS_APP_ADDR.store(span.ptr as u64, Ordering::Relaxed);
    let last = span.len as usize - 1;
    unsafe {
        *span.ptr = 0x11;
        *span.ptr.add(last) = 0;
    }
    let dest = OS_APP_DEST.load(Ordering::Relaxed);
    let ask = OS_APP_ASK.load(Ordering::Relaxed);
    match bereg_api::lend_to(dest, ask).await {
        Ok(()) => {
            let byte = unsafe { *span.ptr.add(last) };
            OS_APP_RX.store(u32::from(byte), Ordering::Relaxed);
            if byte == 0 {
                StayPending.await;
            }
        }
        Err(code) => OS_APP_CODE.store(code, Ordering::Relaxed),
    }
}

async fn sleeper() {
    bereg_api::sleep(10_000).await;
}

async fn callee() {
    let ask = OS_APP_ASK.load(Ordering::Relaxed);
    let Ok(span) = bereg_api::accept_lend(ask).await else {
        return;
    };
    OS_APP_ADDR.store(span.ptr as u64, Ordering::Relaxed);
    OS_APP_LEN.store(span.len, Ordering::Relaxed);
    if OS_APP_SPIN.load(Ordering::Relaxed) == 1 {
        OS_APP_SPINNING.store(1, Ordering::Release);
        while OS_APP_GO.load(Ordering::Acquire) == 0 {
            core::hint::spin_loop();
        }
    }
    let probe = OS_APP_PROBE.load(Ordering::Relaxed);
    if probe != 0 {
        let mut out = LendSpan {
            ptr: 1 as *mut u8,
            len: 0x1111,
        };
        let code = bereg_api::lend_into(KERNEL_ID, probe, &mut out);
        OS_APP_CODE.store(code, Ordering::Relaxed);
        OS_APP_ADDR.store(out.ptr as u64, Ordering::Relaxed);
        OS_APP_LEN.store(out.len, Ordering::Relaxed);
    }
    if OS_APP_SKIP.load(Ordering::Relaxed) == 0 && span.len > 0 {
        unsafe { *span.ptr.add(span.len as usize - 1) = 0x5A };
    }
    if OS_APP_AGAIN.load(Ordering::Relaxed) == 1 {
        bereg_api::sleep(1).await;
        let (code, again) = bereg_api::lend_now(KERNEL_ID, 16);
        OS_APP_CODE.store(code, Ordering::Relaxed);
        OS_APP_ADDR.store(again.ptr as u64, Ordering::Relaxed);
        OS_APP_LEN.store(again.len, Ordering::Relaxed);
    }
}

async fn send_and_wait() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    bereg_api::send(&command, b"ping").await.expect("send");
    let mut buf = [0u8; 4];
    let _reply = bereg_api::recv(&status, &mut buf).await;
}

async fn recv_then_lend() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let mut buf = [0u8; 4];
    let message = bereg_api::recv(&command, &mut buf).await.expect("command");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
    let _lend = bereg_api::lend_to(message.sender, 16).await;
}

struct DropCount(u32);

impl Drop for DropCount {
    fn drop(&mut self) {
        OS_APP_DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

async fn caller_box() {
    let held = bereg_api::GrantBox::new(DropCount(1)).expect("box");
    caller().await;
    drop(held);
}

async fn callee_box() {
    let ask = OS_APP_ASK.load(Ordering::Relaxed);
    let Ok(span) = bereg_api::accept_lend(ask).await else {
        return;
    };
    let held = bereg_api::GrantBox::new(DropCount(1)).expect("box");
    if OS_APP_SKIP.load(Ordering::Relaxed) == 0 && span.len > 0 {
        unsafe { *span.ptr.add(span.len as usize - 1) = 0x5A };
    }
    OS_APP_SPINNING.store(1, Ordering::Release);
    while OS_APP_GO.load(Ordering::Acquire) == 0 {
        core::hint::spin_loop();
    }
    drop(held);
}

/// A last byte left at 0. This poll does not arm a deadline.
struct StayPending;

impl Future for StayPending {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        Poll::Pending
    }
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    match OS_APP_ROLE.load(Ordering::Relaxed) {
        1 => bereg_api::poll(ctx, caller),
        2 => bereg_api::poll(ctx, sleeper),
        3 => bereg_api::poll(ctx, callee),
        4 => bereg_api::poll(ctx, send_and_wait),
        5 => bereg_api::poll(ctx, recv_then_lend),
        6 => bereg_api::poll(ctx, caller_box),
        7 => bereg_api::poll(ctx, callee_box),
        // A kill longjmps out of `poll` and leaves its context pointer behind.
        // This call has to use the `ctx` just passed in.
        _ => {
            bereg_api::enter(ctx, || {
                let (code, span) = bereg_api::lend_now(KERNEL_ID, 16);
                OS_APP_CODE.store(code, Ordering::Relaxed);
                OS_APP_ADDR.store(span.ptr as u64, Ordering::Relaxed);
                OS_APP_LEN.store(span.len, Ordering::Relaxed);
            });
            PollStatus::Ready
        }
    }
}

#[no_mangle]
pub static OS_APP_HEADER: AppHeader = AppHeader {
    magic: MAGIC,
    abi: ABI_VERSION,
    _pad_abi: 0,
    grant_bytes: 4096,
    window_bytes: 16,
    entry: app_poll,
    pin_count: 0,
    _pad_pins: bereg_abi::pin_pad(),
    pins: core::ptr::null(),
};
