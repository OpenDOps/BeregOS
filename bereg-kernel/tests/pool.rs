//! Step 3 substep 1. The packet pool is not a grant. No image is polled.

use bereg_alloc::AllocError;
use bereg_kernel::Loader;

#[test]
fn checkout_reduces_the_free_count() {
    let mut loader = Loader::new();
    let image = loader.load(env!("FIXTURE_GOOD")).expect("image");
    let before = loader.grant_stats(image).expect("grant");
    assert_eq!(loader.packet_free_count(), 8);
    let packet = loader.checkout_packet(4).expect("packet");
    assert_eq!(loader.packet_free_count(), 7);
    assert!(loader.packet_contains(packet));
    let after = loader.grant_stats(image).expect("grant");
    assert_eq!(after.region_bytes, before.region_bytes);
    assert_eq!(after.slab_used_bytes, before.slab_used_bytes);
    assert_eq!(after.stack_bytes, before.stack_bytes);
    assert_eq!(loader.polls(image), Some(0));
}

#[test]
fn return_restores_the_free_count() {
    let mut loader = Loader::new();
    let first = loader.checkout_packet(4).expect("packet");
    assert!(loader.release_packet(first));
    assert_eq!(loader.packet_free_count(), 8);
    let second = loader.checkout_packet(4).expect("packet");
    assert_eq!(second, first);
    assert_eq!(loader.packet_free_count(), 7);
}

#[test]
fn over_mtu_is_too_big() {
    let mut loader = Loader::new();
    assert_eq!(loader.checkout_packet(1501), Err(AllocError::TooBig));
    assert_eq!(loader.packet_free_count(), 8);
}
