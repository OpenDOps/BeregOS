//! Step 8 gates. Highest board level is polled first. One level stays FIFO.

use bereg_abi::PollStatus;
use bereg_kernel::Loader;

fn continuations(loader: &Loader, id: u32) -> u32 {
    loader
        .read(id, c"OS_APP_CONTINUATIONS")
        .expect("continuation counter")
}

/// Park both images. Their first polls were queued at level 0, in load order.
fn park(loader: &mut Loader) {
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
}

#[test]
fn higher_level_is_polled_first() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_HIGHER_A")).expect("A");
    let b = loader.load(env!("FIXTURE_HIGHER_B")).expect("B");
    park(&mut loader);
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));
    assert_eq!(loader.level(a), Some(0));
    assert_eq!(loader.level(b), Some(1));

    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[a, b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
    assert_eq!(continuations(&loader, a), 0);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn same_level_stays_in_load_order() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_SAME_A")).expect("A");
    let b = loader.load(env!("FIXTURE_SAME_B")).expect("B");
    park(&mut loader);
    assert!(loader.set_level(a, 1));
    assert!(loader.set_level(b, 1));

    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[a, b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 0);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn lower_level_waits_behind_a_queued_higher_one() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_BEHIND_A")).expect("A");
    let b = loader.load(env!("FIXTURE_BEHIND_B")).expect("B");
    assert!(loader.write(a, c"OS_APP_SLEEP_US", 20_000u32));
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 10_000u32));
    park(&mut loader);
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));

    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[b]);

    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[b, a]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
    assert_eq!(continuations(&loader, a), 0);
    assert_eq!(loader.level(a), Some(0));
    assert_eq!(loader.queue(), &[a]);
}
