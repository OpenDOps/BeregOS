//! Step 3 substep 7. The last handle on an empty ring wakes the parked peer.

use bereg_abi::{PollStatus, SOCK_CLOSED};
use bereg_kernel::Loader;

#[test]
fn close_wakes_peer_and_frees_packets() {
    let mut loader = Loader::new();
    assert_eq!(loader.packet_free_count(), 8);
    let a = loader.load(env!("FIXTURE_CLOSE_A")).expect("A");
    let b = loader.load(env!("FIXTURE_CLOSE_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_ROLE", 1u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.queue().first().copied(), Some(a));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.read::<i32>(a, c"OS_APP_ERR"), Some(SOCK_CLOSED));
    assert_eq!(loader.packet_free_count(), 8);
}
