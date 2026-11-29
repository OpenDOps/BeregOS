//! A sends on `motion.command` and awaits `motion.status`. B parks on the command.
//! C only sleeps, so a poll of C would move `OS_APP_POLLS`.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

/// `0` receives the command and parks again. `1` sends, then awaits the reply.
/// `2` sleeps. `3` parks on the reply socket.
#[no_mangle]
pub static OS_APP_ROLE: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_TX: AtomicU32 = AtomicU32::new(0);

/// `1` copies the command into B and replies to A's id. `0` parks without a reply.
#[no_mangle]
pub static OS_APP_COPY: AtomicU32 = AtomicU32::new(0);

/// Address of the send buffer, or of B's recv buffer.
#[no_mangle]
pub static OS_APP_ADDR: AtomicU64 = AtomicU64::new(0);

/// Bytes B copied, or the reply bytes A's resumed poll read.
#[no_mangle]
pub static OS_APP_RX: AtomicU32 = AtomicU32::new(0);

/// The send buffer after A overwrites it.
#[no_mangle]
pub static OS_APP_AFTER: AtomicU32 = AtomicU32::new(0);

/// Word A stored in the future before the reply await, read after it resumes.
#[no_mangle]
pub static OS_APP_WORD: AtomicU32 = AtomicU32::new(0);

/// Image id B names on the reply. The loader assigned that id to A.
#[no_mangle]
pub static OS_APP_DEST: AtomicU32 = AtomicU32::new(0);

async fn caller() {
    let command = bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))
        .expect("command");
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    let mut bytes = OS_APP_TX.load(Ordering::Relaxed).to_le_bytes();
    let kept = 0xA5A5_11ADu32;
    if OS_APP_COPY.load(Ordering::Relaxed) == 1 {
        OS_APP_ADDR.store(bytes.as_ptr() as u64, Ordering::Relaxed);
    }
    bereg_api::send(&command, &bytes).await.expect("send");
    if OS_APP_COPY.load(Ordering::Relaxed) == 1 {
        bytes = *b"XXXX";
        OS_APP_AFTER.store(u32::from_le_bytes(bytes), Ordering::Relaxed);
    }
    let mut buf = [0u8; 4];
    let reply = bereg_api::recv(&status, &mut buf).await;
    if OS_APP_COPY.load(Ordering::Relaxed) == 1 {
        reply.expect("reply");
        OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
        OS_APP_WORD.store(kept, Ordering::Relaxed);
        // A parked peer on this ring stays parked. Drop would close the empty ring.
        std::mem::forget(status);
    }
}

async fn sleeper() {
    bereg_api::sleep(10_000).await;
}

async fn status_waiter() {
    let status =
        bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4)).expect("status");
    let mut buf = [0u8; 4];
    bereg_api::recv(&status, &mut buf).await.expect("status");
    OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
}

async fn command_waiter() {
    let command =
        bereg_api::socket(SocketKind::Datagram, "motion.command", Cap::Packets(4)).expect("command");
    let mut buf = [0u8; 4];
    if OS_APP_COPY.load(Ordering::Relaxed) == 1 {
        OS_APP_ADDR.store(buf.as_ptr() as u64, Ordering::Relaxed);
    }
    let message = bereg_api::recv(&command, &mut buf).await;
    if OS_APP_COPY.load(Ordering::Relaxed) == 1 {
        let message = message.expect("command");
        OS_APP_RX.store(u32::from_le_bytes(buf), Ordering::Relaxed);
        OS_APP_DEST.store(message.sender, Ordering::Relaxed);
        let status = bereg_api::socket(SocketKind::Datagram, "motion.status", Cap::Packets(4))
            .expect("status");
        bereg_api::reply(&status, b"pong", message.sender)
            .await
            .expect("reply");
    }
    let _again = bereg_api::recv(&command, &mut buf).await;
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    match OS_APP_ROLE.load(Ordering::Relaxed) {
        1 => bereg_api::poll(ctx, caller),
        2 => bereg_api::poll(ctx, sleeper),
        3 => bereg_api::poll(ctx, status_waiter),
        _ => bereg_api::poll(ctx, command_waiter),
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
