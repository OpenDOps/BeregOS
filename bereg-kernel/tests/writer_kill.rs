//! Step 3 substep 11. A killed writer's datagram stays until `recv` or its timeout.

use std::sync::atomic::Ordering;

use bereg_abi::{PollStatus, SOCK_CLOSED};
use bereg_kernel::Loader;

fn word(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(Ordering::Relaxed)
    }
}

fn bytes(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> [u8; 4] {
    word(loader, id, symbol).to_le_bytes()
}

const SENT: [u8; 4] = [0x11, 0x22, 0x33, 0x44];

fn arm_sender(loader: &mut Loader, id: u32) {
    assert!(loader.write(id, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(id, c"OS_APP_TX", u32::from_le_bytes(SENT)));
}

#[test]
fn killed_writer_keeps_the_datagram() {
    let mut loader = Loader::new();
    assert_eq!(loader.packet_free_count(), 8);
    let writer = loader.load(env!("FIXTURE_KEEP_A")).expect("A");
    let reader = loader.load(env!("FIXTURE_KEEP_B")).expect("B");
    arm_sender(&mut loader, writer);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.packet_free_count(), 7);
    assert!(loader.kill(writer));
    assert_eq!(loader.packet_free_count(), 7);
    assert_eq!(loader.grant_is_zero(writer), Some(true));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, reader, c"OS_APP_LEN"), 4);
    assert_eq!(bytes(&loader, reader, c"OS_APP_RX"), SENT);
    assert_eq!(loader.read::<i32>(reader, c"OS_APP_ERR"), Some(0));
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.grant_is_zero(writer), Some(true));
    assert_eq!(loader.grant_is_zero(reader), Some(false));
}

#[test]
fn datagram_times_out_after_the_writer_is_killed() {
    let mut loader = Loader::new();
    let reader = loader.load(env!("FIXTURE_TIMEOUT_B")).expect("B");
    let writer = loader.load(env!("FIXTURE_TIMEOUT_A")).expect("A");
    arm_sender(&mut loader, writer);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.queue().contains(&reader));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.packet_free_count(), 7);
    assert_eq!(loader.queue(), &[reader]);
    assert!(loader.kill(writer));
    assert_eq!(loader.packet_free_count(), 7);
    assert_eq!(loader.grant_is_zero(writer), Some(true));
    loader.set_datagram_timeout(1_000);
    loader.advance(999);
    assert_eq!(loader.packet_free_count(), 7);
    assert_eq!(loader.queue(), &[reader]);
    loader.advance(1);
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.queue(), &[reader]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.read::<i32>(reader, c"OS_APP_ERR"), Some(SOCK_CLOSED));
    assert_eq!(word(&loader, reader, c"OS_APP_LEN"), 0);
    assert_eq!(loader.grant_is_zero(reader), Some(false));
}
