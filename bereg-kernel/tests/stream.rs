//! Step 3 substep 8. A stream recv parks until the first byte, then returns that byte.

use std::sync::atomic::Ordering;

use bereg_abi::PollStatus;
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

#[test]
fn stream_wakes_on_first_byte() {
    let mut loader = Loader::new();
    assert_eq!(loader.packet_free_count(), 8);
    let a = loader.load(env!("FIXTURE_STREAM_A")).expect("A");
    let b = loader.load(env!("FIXTURE_STREAM_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(b, c"OS_APP_TX", 0x5A));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.polls(a), Some(1));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(a), Some(1));
    assert_eq!(loader.polls(b), Some(1));
    assert_eq!(loader.packet_free_count(), 7);
    assert_eq!(loader.queue().first().copied(), Some(a));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, a, c"OS_APP_LEN"), 1);
    assert_eq!(bytes(&loader, a, c"OS_APP_RX"), [0x5A, 0, 0, 0]);
    assert_eq!(loader.packet_free_count(), 8);
}
