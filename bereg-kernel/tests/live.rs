//! Step 3 substep 10. A poll that does not take `os.live` is reclaimed between polls.

use bereg_abi::PollStatus;
use bereg_kernel::Loader;

fn continuations(loader: &Loader, id: u32) -> u32 {
    loader
        .read(id, c"OS_APP_CONTINUATIONS")
        .expect("continuation counter")
}

#[test]
fn live_datagram_must_be_observed() {
    let mut loader = Loader::new();
    let ignore = loader.load(env!("FIXTURE_LIVE_IGNORE")).expect("ignore");
    let sleeper = loader.load(env!("FIXTURE_LIVE_SLEEP")).expect("sleeper");
    assert!(loader.write(sleeper, c"OS_APP_SLEEP_US", 1_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.grant_is_zero(ignore), Some(false));
    assert_eq!(loader.polls(ignore), Some(1));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    let calls = loader.entry_calls();
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.write_live(ignore, &[1, 2, 3, 4]), 4);
    assert_eq!(loader.entry_calls(), calls);
    assert_eq!(loader.packet_free_count(), 7);
    assert_eq!(loader.queue(), &[ignore]);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.jumped());
    assert_eq!(loader.polls(ignore), Some(2));
    assert_eq!(loader.grant_is_zero(ignore), Some(true));
    assert_eq!(loader.grant_is_zero(sleeper), Some(false));
    assert_eq!(loader.packet_free_count(), 8);
    assert!(!loader.queue().contains(&ignore));
    loader.advance(1_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[sleeper]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, sleeper), 1);
    assert_eq!(loader.grant_is_zero(sleeper), Some(false));
}
