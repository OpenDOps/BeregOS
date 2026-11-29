//! Step 3 substep 4. One send wakes the oldest waiter. Level still picks the next poll.

use bereg_abi::PollStatus;
use bereg_kernel::Loader;

fn continuations(loader: &Loader, id: u32) -> u32 {
    loader
        .read(id, c"OS_APP_CONTINUATIONS")
        .expect("continuation counter")
}

/// A and B park on recv. The sender is still queued.
fn park_waiters(loader: &mut Loader) {
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
}

#[test]
fn wake_order_is_wait_order() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_ORDER_A")).expect("A");
    let b = loader.load(env!("FIXTURE_ORDER_B")).expect("B");
    let sender = loader.load(env!("FIXTURE_ORDER_C")).expect("sender");
    assert!(loader.write(sender, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(sender, c"OS_APP_SENDS", 2u32));
    assert!(loader.write(sender, c"OS_APP_SLEEP_US", 1_000u32));
    park_waiters(&mut loader);
    assert_eq!(loader.queue(), &[sender]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.queue(), &[a]);
    assert_eq!(continuations(&loader, a), 0);
    assert_eq!(continuations(&loader, b), 0);

    // The second send has to run before A. The waiters stay at level 0.
    assert!(loader.set_level(sender, 1));
    loader.advance(1_000);
    loader.timer_handler();
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.queue(), &[a, b]);
    assert_eq!(continuations(&loader, a), 0);
    assert_eq!(continuations(&loader, b), 0);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 0);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn higher_level_waiter_is_polled_first() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_LEVEL_WAIT_A")).expect("A");
    let b = loader.load(env!("FIXTURE_LEVEL_WAIT_B")).expect("B");
    let sender = loader.load(env!("FIXTURE_LEVEL_WAIT_C")).expect("sender");
    assert!(loader.write(sender, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(sender, c"OS_APP_SENDS", 2u32));
    park_waiters(&mut loader);
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.queue(), &[a, b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
    assert_eq!(continuations(&loader, a), 0);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 1);
}
