//! Step 4 substep 1. A send and a reply recv poll the waiter before the ready queue.

use std::sync::{Mutex, MutexGuard};

use bereg_abi::PollStatus;
use bereg_kernel::Loader;

/// The call fixtures share statics. Tests in this file take the lock so those writes do not cross.
static FIXTURE: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    FIXTURE.lock().unwrap_or_else(|err| err.into_inner())
}

#[test]
fn socket_call_runs_b_before_the_queue() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_CALL_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_COPY", 0u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert_eq!(loader.polls(b), Some(1));

    let a = loader.load(env!("FIXTURE_CALL_A")).expect("A");
    let c = loader.load(env!("FIXTURE_CALL_C")).expect("C");
    assert!(loader.write(a, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(c, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(a, c"OS_APP_COPY", 0u32));
    assert!(loader.write(a, c"OS_APP_TX", u32::from_le_bytes(*b"ping")));
    assert!(loader.write(c, c"OS_APP_ROLE", 2u32));
    assert!(loader.write(b, c"OS_APP_COPY", 0u32));
    assert_eq!(loader.queue(), &[a, c]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(loader.polls(a), Some(2));
    assert_eq!(loader.polls(b), Some(2));
}

#[test]
fn socket_call_copies() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_CALL_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_COPY", 1u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());

    let a = loader.load(env!("FIXTURE_CALL_A")).expect("A");
    let c = loader.load(env!("FIXTURE_CALL_C")).expect("C");
    assert!(loader.write(a, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(c, c"OS_APP_POLLS", 0u32));
    let sent = *b"ping";
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(a, c"OS_APP_COPY", 1u32));
    assert!(loader.write(a, c"OS_APP_TX", u32::from_le_bytes(sent)));
    assert!(loader.write(c, c"OS_APP_ROLE", 2u32));

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert!(loader.queue().contains(&c));
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(loader.packet_free_count(), 8);

    let send_addr = word64(&loader, a, c"OS_APP_ADDR");
    let recv_addr = word64(&loader, b, c"OS_APP_ADDR");
    assert_ne!(send_addr, 0);
    assert_ne!(send_addr, recv_addr);
    assert!(loader.contains_addr(a, send_addr));
    assert!(loader.contains_addr(b, recv_addr));
    assert!(!loader.contains_addr(b, send_addr));
    assert!(!loader.contains_addr(a, recv_addr));
    assert_eq!(word(&loader, a, c"OS_APP_AFTER").to_le_bytes(), *b"XXXX");
    assert_eq!(word(&loader, b, c"OS_APP_RX").to_le_bytes(), sent);
    assert_eq!(word(&loader, a, c"OS_APP_RX").to_le_bytes(), *b"pong");
    assert_eq!(word(&loader, a, c"OS_APP_WORD"), 0xA5A5_11AD);
}

#[test]
fn reply_wakes_the_caller() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_CALL_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_COPY", 1u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());

    let d = loader.load(env!("FIXTURE_CALL_D")).expect("D");
    assert!(loader.write(d, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(d, c"OS_APP_ROLE", 3u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert_eq!(loader.polls(d), Some(1));
    assert!(loader.write(d, c"OS_APP_POLLS", 0u32));

    let a = loader.load(env!("FIXTURE_CALL_A")).expect("A");
    let c = loader.load(env!("FIXTURE_CALL_C")).expect("C");
    assert!(loader.write(a, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(c, c"OS_APP_POLLS", 0u32));
    let sent = *b"ping";
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(a, c"OS_APP_COPY", 1u32));
    assert!(loader.write(a, c"OS_APP_TX", u32::from_le_bytes(sent)));
    assert!(loader.write(c, c"OS_APP_ROLE", 2u32));
    assert_eq!(loader.queue(), &[a, c]);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(word(&loader, b, c"OS_APP_DEST"), a);
    assert_eq!(word(&loader, a, c"OS_APP_RX").to_le_bytes(), *b"pong");
    assert_eq!(word(&loader, b, c"OS_APP_RX").to_le_bytes(), sent);
    assert_eq!(loader.polls(d), Some(0));
    assert_eq!(loader.polls(c), Some(0));
    assert!(!loader.queue().contains(&d));
    assert!(loader.queue().contains(&c));
    assert_eq!(word(&loader, d, c"OS_APP_RX"), 0);
    assert_eq!(loader.packet_free_count(), 8);
}

fn word(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}

fn word64(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u64 {
    unsafe {
        loader
            .atomic_u64(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}
