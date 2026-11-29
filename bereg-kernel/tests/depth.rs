//! Step 3 substep 6. Depth is a hard cap. `try_send` on a full ring drops.

use std::sync::atomic::Ordering;

use bereg_abi::{PollStatus, SOCK_FULL};
use bereg_kernel::Loader;

fn sent(loader: &Loader, id: u32) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, c"OS_APP_SENT")
            .expect("sent")
            .as_ref()
            .load(Ordering::Relaxed)
    }
}

fn wake(loader: &mut Loader) {
    loader.advance(1_000);
    loader.timer_handler();
}

#[test]
fn full_ring_parks_send_and_try_send_drops() {
    let mut loader = Loader::new();
    let sender = loader.load(env!("FIXTURE_DEPTH_FULL")).expect("sender");
    assert!(loader.write(sender, c"OS_APP_MODE", 0u32));
    assert!(loader.write(sender, c"OS_APP_BATCH", 4u32));
    assert!(loader.write(sender, c"OS_APP_SIZE", 4u32));
    assert!(loader.write(sender, c"OS_APP_SLEEP_US", 1_000u32));

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(sent(&loader, sender), 4);
    assert_eq!(loader.packet_free_count(), 4);

    wake(&mut loader);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.packet_free_count(), 4);
    assert_eq!(loader.socket_drops("control.cmd"), Some(0));
    let queue: Vec<u32> = loader.queue().to_vec();
    assert_eq!(loader.try_send("control.cmd", &[1, 2, 3, 4]), SOCK_FULL);
    assert_eq!(loader.socket_drops("control.cmd"), Some(1));
    assert_eq!(loader.queue(), queue.as_slice());
    assert_eq!(loader.packet_free_count(), 4);
}

#[test]
fn depth_is_a_hard_cap() {
    let mut loader = Loader::new();
    let sender = loader.load(env!("FIXTURE_DEPTH_CAP")).expect("sender");
    assert!(loader.write(sender, c"OS_APP_MODE", 1u32));
    assert!(loader.write(sender, c"OS_APP_SIZE", 64u32));
    assert!(loader.write(sender, c"OS_APP_SLEEP_US", 1_000u32));

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let before = loader.grant_stats(sender).expect("grant");
    assert_eq!(loader.packet_free_count(), 8);

    wake(&mut loader);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(sent(&loader, sender), 4);
    assert_eq!(loader.packet_free_count(), 4);
    assert_eq!(loader.grant_stats(sender).expect("grant"), before);
}
