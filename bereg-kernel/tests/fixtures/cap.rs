//! Opens the cap the test writes. Mode 1 sends two stream chunks. Mode 2 recvs 256 bytes.

use bereg_abi::{AppCtx, AppHeader, PollStatus, ABI_VERSION, MAGIC};
use bereg_api::{Cap, SocketKind};

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

#[no_mangle]
pub static OS_APP_POLLS: AtomicU32 = AtomicU32::new(0);

/// `0` opens and keeps the handle. `1` sends 1000, then 4000. `2` recvs 256.
#[no_mangle]
pub static OS_APP_MODE: AtomicU32 = AtomicU32::new(0);

/// `0` datagram, `1` stream, `2` kernel event.
#[no_mangle]
pub static OS_APP_KIND: AtomicU32 = AtomicU32::new(0);

/// `0` packets, `1` bytes.
#[no_mangle]
pub static OS_APP_CAP_KIND: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_CAP: AtomicU32 = AtomicU32::new(4);

#[no_mangle]
pub static OS_APP_OPEN: AtomicI32 = AtomicI32::new(-1);

#[no_mangle]
pub static OS_APP_SENT: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
pub static OS_APP_LEN: AtomicU32 = AtomicU32::new(0);

static CHUNK_A: [u8; 1000] = [0x11; 1000];
static CHUNK_B: [u8; 4000] = [0x22; 4000];

fn open_cap() -> Cap {
    let limit = OS_APP_CAP.load(Ordering::Relaxed);
    if OS_APP_CAP_KIND.load(Ordering::Relaxed) == 1 {
        Cap::Bytes(limit)
    } else {
        Cap::Packets(limit)
    }
}

fn kind() -> SocketKind {
    match OS_APP_KIND.load(Ordering::Relaxed) {
        1 => SocketKind::Stream,
        2 => SocketKind::KernelEvent,
        _ => SocketKind::Datagram,
    }
}

fn name(kind: SocketKind) -> &'static str {
    match kind {
        SocketKind::Stream => "camera.log",
        SocketKind::KernelEvent => "sensor.temp",
        SocketKind::Datagram => "motion.command",
    }
}

extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus {
    OS_APP_POLLS.fetch_add(1, Ordering::Relaxed);
    let mode = OS_APP_MODE.load(Ordering::Relaxed);
    if mode == 0 {
        bereg_api::enter(ctx, || {
            let kind = kind();
            let code = match bereg_api::socket(kind, name(kind), open_cap()) {
                Ok(sock) => {
                    let id = sock.id();
                    std::mem::forget(sock);
                    id
                }
                Err(err) => err.code(),
            };
            OS_APP_OPEN.store(code, Ordering::Relaxed);
        });
        return PollStatus::Ready;
    }
    bereg_api::poll(ctx, || async {
        let kind = kind();
        let cap = open_cap();
        let sock = bereg_api::socket(kind, name(kind), cap).expect("open");
        if mode == 2 {
            let mut buf = [0u8; 256];
            let message = bereg_api::recv(&sock, &mut buf).await.expect("recv");
            OS_APP_LEN.store(message.len as u32, Ordering::Relaxed);
            return;
        }
        let n = bereg_api::send(&sock, &CHUNK_A).await.expect("first");
        OS_APP_SENT.store(n as u32, Ordering::Relaxed);
        bereg_api::send(&sock, &CHUNK_B).await.expect("second");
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
