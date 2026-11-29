//! Step 3 substep 5. The kernel stamps the sender. A reply names one waiter.

use std::sync::atomic::Ordering;

use bereg_abi::{PollStatus, KERNEL_ID};
use bereg_kernel::Loader;

fn word(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, symbol)
            .expect("symbol")
            .as_ref()
            .load(Ordering::Relaxed)
    }
}

fn park_two(loader: &mut Loader) {
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
}

#[test]
fn recv_returns_the_sender_id() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_SID_A")).expect("A");
    let b = loader.load(env!("FIXTURE_SID_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(
        b,
        c"OS_APP_TX",
        u32::from_le_bytes([0x10, 0x20, 0x30, 0x40])
    ));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.queue(), &[a]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, a, c"OS_APP_LEN"), 4);
    assert_eq!(
        word(&loader, a, c"OS_APP_RX").to_le_bytes(),
        [0x10, 0x20, 0x30, 0x40]
    );
    assert_eq!(word(&loader, a, c"OS_APP_SENDER"), b);
}

#[test]
fn reply_appends_only_the_named_waiter() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_REPLY_A")).expect("A");
    let c = loader.load(env!("FIXTURE_REPLY_C")).expect("C");
    let b = loader.load(env!("FIXTURE_REPLY_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_ROLE", 2u32));
    assert!(loader.write(b, c"OS_APP_DEST", a));
    assert!(loader.write(b, c"OS_APP_TX", u32::from_le_bytes(*b"rply")));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.queue(), &[b]);
    assert_eq!(loader.polls(c), Some(1));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.queue(), &[a]);
    assert!(!loader.queue().contains(&c));
    assert_eq!(loader.polls(c), Some(1));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, a, c"OS_APP_RX").to_le_bytes(), *b"rply");
    assert_eq!(loader.polls(c), Some(1));
}

#[test]
fn try_send_wakes_the_oldest_waiter() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_TRY_A")).expect("A");
    let b = loader.load(env!("FIXTURE_TRY_B")).expect("B");
    park_two(&mut loader);
    let calls = loader.entry_calls();
    assert_eq!(loader.try_send("control.cmd", &[1, 2, 3, 4]), 4);
    assert_eq!(loader.entry_calls(), calls);
    assert_eq!(loader.polls(a), Some(1));
    assert_eq!(loader.polls(b), Some(1));
    assert_eq!(loader.queue(), &[a]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let sender = word(&loader, a, c"OS_APP_SENDER");
    assert_eq!(sender, KERNEL_ID);
    assert_ne!(sender, a);
    assert_ne!(sender, b);
    assert_eq!(word(&loader, a, c"OS_APP_RX").to_le_bytes(), [1, 2, 3, 4]);
    assert_eq!(loader.polls(b), Some(1));
}
