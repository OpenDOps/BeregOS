//! Step 3 substep 3. Recv parks. Send copies into a packet and appends the waiter.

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
fn recv_parks_until_send() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_PARK_A")).expect("A");
    let b = loader.load(env!("FIXTURE_PARK_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(
        b,
        c"OS_APP_TX",
        u32::from_le_bytes([0x11, 0x22, 0x33, 0x44])
    ));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.queue().first().copied(), Some(a));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, a, c"OS_APP_LEN"), 4);
    assert_eq!(bytes(&loader, a, c"OS_APP_RX"), [0x11, 0x22, 0x33, 0x44]);
    assert_eq!(loader.packet_free_count(), 8);
}

#[test]
fn datagram_crosses_two_dylibs() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_PING_A")).expect("A");
    let b = loader.load(env!("FIXTURE_PING_B")).expect("B");
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(a, c"OS_APP_TX", u32::from_le_bytes(*b"ping")));
    assert_eq!(loader.polls(b), Some(0));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(a), Some(1));
    assert_eq!(loader.polls(b), Some(0));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(b), Some(1));
    assert_eq!(bytes(&loader, b, c"OS_APP_RX"), *b"ping");
}

#[test]
fn grant_pointer_does_not_cross() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_COPY_A")).expect("A");
    let b = loader.load(env!("FIXTURE_COPY_B")).expect("B");
    let before_a = loader.grant_stats(a).expect("A stats");
    let before_b = loader.grant_stats(b).expect("B stats");
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let addr_a = unsafe {
        loader
            .atomic_u64(a, c"OS_APP_ADDR")
            .expect("A addr")
            .as_ref()
            .load(Ordering::Relaxed)
    };
    let addr_b = unsafe {
        loader
            .atomic_u64(b, c"OS_APP_ADDR")
            .expect("B addr")
            .as_ref()
            .load(Ordering::Relaxed)
    };
    assert_ne!(addr_a, 0);
    assert_ne!(addr_a, addr_b);
    assert!(loader.contains_addr(a, addr_a));
    assert!(loader.contains_addr(b, addr_b));
    assert!(!loader.contains_addr(b, addr_a));
    assert!(!loader.contains_addr(a, addr_b));
    assert_eq!(bytes(&loader, a, c"OS_APP_BYTES"), *b"XXXX");
    assert_eq!(bytes(&loader, b, c"OS_APP_BYTES"), *b"PING");
    let after_a = loader.grant_stats(a).expect("A stats");
    let after_b = loader.grant_stats(b).expect("B stats");
    assert_eq!(after_b.used_blocks, before_b.used_blocks);
    assert_eq!(after_b.slab_used_bytes, before_b.slab_used_bytes);
    assert_eq!(after_a.used_blocks[0], before_a.used_blocks[0] + 1);
    assert_eq!(after_a.used_blocks[1..], before_a.used_blocks[1..]);
    assert!(after_a.slab_used_bytes > before_a.slab_used_bytes);
    assert_eq!(after_a.region_bytes, before_a.region_bytes);
    assert_eq!(after_b.region_bytes, before_b.region_bytes);
}
