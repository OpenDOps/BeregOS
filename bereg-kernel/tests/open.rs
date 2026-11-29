//! Step 3 substep 2. Open shares a named ring. ABI 1 is refused.

use bereg_abi::{PollStatus, SOCK_BAD_CAP};
use bereg_kernel::Loader;

fn open_code(loader: &Loader, id: u32) -> i32 {
    loader.read(id, c"OS_APP_OPEN").expect("open result")
}

#[test]
fn two_opens_share_the_ring() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_OPEN_A")).expect("A");
    let b = loader.load(env!("FIXTURE_OPEN_B")).expect("B");
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let a_id = open_code(&loader, a);
    let b_id = open_code(&loader, b);
    assert!(a_id >= 0);
    assert_eq!(a_id, b_id);
    assert_eq!(loader.socket_count(), 1);
    assert_eq!(loader.socket_depth("control.cmd"), Some(4));
    assert_eq!(loader.packet_free_count(), 8);
}

#[test]
fn depth_above_the_cap_is_refused() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_OPEN_DEPTH")).expect("image");
    assert!(loader.write(id, c"OS_APP_DEPTH", 9u32));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(open_code(&loader, id), SOCK_BAD_CAP);
    assert_eq!(loader.packet_free_count(), 8);
    assert!(loader.queue().is_empty());
    assert_eq!(loader.socket_count(), 0);
    assert_eq!(loader.polls(id), Some(1));
}

#[test]
fn abi_1_is_not_polled() {
    let mut loader = Loader::new();
    let neighbor = loader.load(env!("FIXTURE_GOOD")).expect("neighbor");
    let stats = loader.grant_stats(neighbor).expect("grant");
    assert!(loader.load(env!("FIXTURE_ABI_ONE")).is_err());
    assert_eq!(
        loader.grant_stats(neighbor).expect("grant").region_bytes,
        stats.region_bytes
    );
    assert_eq!(loader.polls(neighbor), Some(0));
    assert_eq!(loader.device_memory().reserved_bytes, 4096);
}
