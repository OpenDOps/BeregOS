//! Step 6 gates. Two images, wake order, and alloc through each image's grant.

use bereg_abi::PollStatus;
use bereg_kernel::{AllocReport, Loader};

const CASE_DROP: u32 = 1;
const CASE_ZERO: u32 = 2;
const CASE_ALIGN: u32 = 3;
const CASE_STACK: u32 = 4;
const CASE_FILL: u32 = 5;
const CASE_BIG: u32 = 6;
const CASE_DOUBLE: u32 = 7;
const CASE_FOREIGN: u32 = 8;
const CASE_NULL: u32 = 9;

fn polls(loader: &Loader, id: u32) -> u32 {
    loader.polls(id).expect("poll counter")
}

fn continuations(loader: &Loader, id: u32) -> u32 {
    loader
        .read(id, c"OS_APP_CONTINUATIONS")
        .expect("continuation counter")
}

fn alloc_report(loader: &Loader, id: u32) -> AllocReport {
    loader.read(id, c"OS_APP_REPORT").expect("alloc report")
}

fn set_case(loader: &Loader, id: u32, case: u32) {
    assert!(loader.write(id, c"OS_APP_CASE", case));
}

#[test]
fn two_images_wake_only_the_sleeper() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_WAKE_A")).expect("A");
    let b = loader.load(env!("FIXTURE_WAKE_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 50_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());

    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[a]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 0);
    assert_eq!(polls(&loader, b), 1);

    loader.advance(40_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn equal_deadlines_wake_in_load_order() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_EQ_A")).expect("A");
    let b = loader.load(env!("FIXTURE_EQ_B")).expect("B");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[a, b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, a), 1);
    assert_eq!(continuations(&loader, b), 1);
    assert_eq!(polls(&loader, a), 2);
    assert_eq!(polls(&loader, b), 2);
}

#[test]
fn executor_idles_when_both_are_parked() {
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_IDLE_A")).expect("A");
    let b = loader.load(env!("FIXTURE_IDLE_B")).expect("B");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let now = loader.now();
    let polls_a = polls(&loader, a);
    let polls_b = polls(&loader, b);
    assert_eq!(loader.turn(), None);
    assert_eq!(loader.now(), now);
    assert_eq!(polls(&loader, a), polls_a);
    assert_eq!(polls(&loader, b), polls_b);
}

#[test]
fn parked_image_is_not_killed() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_SLEEP_PARKED")).expect("image");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_budget(), None);
    loader.advance(50_000);
    loader.timer_handler();
    assert!(loader.queue().is_empty());
    assert_eq!(loader.turn(), None);
    assert_eq!(polls(&loader, id), 1);
    assert_eq!(continuations(&loader, id), 0);
    assert_eq!(loader.grant_is_zero(id), Some(false));
    assert_eq!(loader.device_memory().reserved_bytes, 4096);

    loader.advance(50_000);
    loader.timer_handler();
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, id);
    assert_ne!(report.addr2, 0);
    assert_eq!(report.value, 0x1111_2222);
    assert!(loader.contains_addr(id, report.addr));
}

#[test]
fn alloc_and_drop_through_the_vtable() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_DROP")).expect("image");
    set_case(&loader, id, CASE_DROP);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, id);
    assert_ne!(report.addr, 0);
    assert_eq!(report.addr, report.addr2);
    assert!(loader.contains_addr(id, report.addr));
    let (stack, _) = loader.stack_range(id).expect("stack");
    assert!((report.addr as usize) < stack);
}

#[test]
fn size_zero_takes_a_32_byte_block() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_ZERO")).expect("image");
    set_case(&loader, id, CASE_ZERO);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, id);
    assert_ne!(report.addr, 0);
    assert_eq!(report.class, 0);
    assert_eq!(report.free_code, 0);
    let stats = loader.grant_stats(id).expect("stats");
    assert_eq!(stats.freelist_blocks[0], 1);
    assert_eq!(stats.used_blocks, [0; 5]);
}

#[test]
fn alloc_is_8_aligned() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_ALIGN")).expect("image");
    set_case(&loader, id, CASE_ALIGN);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, id);
    assert_ne!(report.addr, 0);
    assert_eq!(report.addr % 8, 0);
    assert_eq!(report.addr2, 0);
    let stats = loader.grant_stats(id).expect("stats");
    let used: u16 = stats.used_blocks.iter().sum();
    assert_eq!(used, 1);
}

#[test]
fn free_of_a_stack_address_is_refused() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_STACK")).expect("image");
    let before = loader.grant_stats(id).expect("stats");
    set_case(&loader, id, CASE_STACK);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, id);
    assert_eq!(report.free_code, -1);
    assert_eq!(report.value, 0xA5A5_A5A5);
    let after = loader.grant_stats(id).expect("stats");
    assert_eq!(after.freelist_blocks, before.freelist_blocks);
}

#[test]
fn alloc_exhausted_returns_null() {
    let mut loader = Loader::new();
    let filler = loader.load(env!("FIXTURE_ALLOC_FILL")).expect("filler");
    let sleeper = loader.load(env!("FIXTURE_EX_SLEEP")).expect("sleeper");
    set_case(&loader, filler, CASE_FILL);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(alloc_report(&loader, filler).count, 51);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[sleeper]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, sleeper), 1);
}

#[test]
fn alloc_too_big_returns_null() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_BIG")).expect("image");
    let before = loader.grant_stats(id).expect("stats");
    set_case(&loader, id, CASE_BIG);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(alloc_report(&loader, id).addr, 0);
    assert_eq!(loader.grant_stats(id).expect("stats"), before);
}

#[test]
fn double_free_is_refused() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_DOUBLE")).expect("image");
    set_case(&loader, id, CASE_DOUBLE);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, id);
    assert_ne!(report.addr, 0);
    assert_eq!(report.free_code, 0);
    assert_eq!(report.free_code2, -1);
    assert_eq!(report.addr, report.addr2);
    let stats = loader.grant_stats(id).expect("stats");
    assert_eq!(stats.freelist_blocks[0], 0);
    assert_eq!(stats.used_blocks[0], 1);
}

#[test]
fn free_of_the_other_grant_is_refused() {
    let mut loader = Loader::new();
    let holder = loader.load(env!("FIXTURE_ALLOC_HOLD")).expect("holder");
    let other = loader.load(env!("FIXTURE_ALLOC_FOREIGN")).expect("other");
    set_case(&loader, other, CASE_FOREIGN);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let held = alloc_report(&loader, holder);
    assert_ne!(held.addr, 0);
    assert!(loader.write(other, c"OS_APP_FOREIGN", held.addr));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report = alloc_report(&loader, other);
    assert_eq!(report.free_code, -1);
    assert_eq!(unsafe { (held.addr as *const u32).read() }, 0x0000_BEEF);
    assert!(loader.contains_addr(holder, held.addr));
    assert!(!loader.contains_addr(other, held.addr));
    assert_eq!(
        loader.grant_stats(other).expect("stats").freelist_blocks,
        [0; 5]
    );
}

#[test]
fn free_null_is_ok() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ALLOC_NULL")).expect("image");
    let before = loader.grant_stats(id).expect("stats");
    set_case(&loader, id, CASE_NULL);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(alloc_report(&loader, id).free_code, 0);
    assert_eq!(loader.grant_stats(id).expect("stats"), before);
}
