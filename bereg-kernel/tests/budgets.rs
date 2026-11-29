//! Step 9 gates. The switch budget preempts. The stuck budget kills.

use std::hint::spin_loop;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread;

use bereg_abi::PollStatus;
use bereg_kernel::{
    current_thread, lock_signal_gate, preempt_acks, reset_preempt, timer_signal, timer_signal_note,
    Loader,
};

const WORD: u64 = 0x0123_4567_89AB_CDEF;

fn polls(loader: &Loader, id: u32) -> u32 {
    loader.polls(id).expect("poll counter")
}

fn continuations(loader: &Loader, id: u32) -> u32 {
    loader
        .read(id, c"OS_APP_CONTINUATIONS")
        .expect("continuation counter")
}

fn drops(loader: &Loader, id: u32) -> u32 {
    loader.read(id, c"OS_APP_DROPS").expect("drop counter")
}

fn spinning(loader: &Loader, id: u32) -> *const AtomicU32 {
    loader
        .atomic_u32(id, c"OS_APP_SPINNING")
        .expect("spin flag")
        .as_ptr()
}

fn u32_at(ptr: usize) -> u32 {
    unsafe { (*(ptr as *const AtomicU32)).load(Ordering::Acquire) }
}

fn store_u32(ptr: usize, value: u32) {
    unsafe { (*(ptr as *mut AtomicU32)).store(value, Ordering::Release) }
}

fn u64_at(ptr: usize) -> u64 {
    unsafe { (*(ptr as *const AtomicU64)).load(Ordering::Acquire) }
}

fn wait_until(flag: impl Fn() -> bool) {
    for _ in 0..100_000_000 {
        if flag() {
            return;
        }
        spin_loop();
    }
    panic!("timed out");
}

fn on_spin(flag: *const AtomicU32, body: impl FnOnce() + Send + 'static) -> thread::JoinHandle<()> {
    let flag = flag as usize;
    thread::spawn(move || {
        let flag = flag as *const AtomicU32;
        wait_until(|| unsafe { (*flag).load(Ordering::Acquire) } != 0);
        body();
    })
}

fn park_higher(loader: &mut Loader, sleeper: u32) {
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(polls(loader, sleeper), 1);
    assert!(loader.queue().is_empty() || !loader.queue().contains(&sleeper));
}

#[test]
fn await_inside_the_switch_budget_hands_off() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_AWAIT_A")).expect("A");
    let b = loader.load(env!("FIXTURE_AWAIT_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));
    assert!(loader.set_switch_budget_us(a, Some(5_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    park_higher(&mut loader, b);

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let note = loader.atomic_u32(a, c"OS_APP_FLAG").expect("flag").as_ptr() as usize;
    let handle = on_spin(flag, move || {
        timer_signal_note(thread, 1_000, note as *mut AtomicU32);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    handle.join().expect("signal thread");
    assert!(!loader.jumped());
    assert_eq!(drops(&loader, a), 1);
    assert_eq!(loader.grant_is_zero(a), Some(false));
    assert_eq!(polls(&loader, a), 1);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn switch_budget_preempts_without_killing() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_PREEMPT_A")).expect("A");
    let b = loader.load(env!("FIXTURE_PREEMPT_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    park_higher(&mut loader, b);
    let (stack_lo, stack_hi) = loader.stack_range(a).expect("stack");

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let drops_ptr = loader
        .atomic_u32(a, c"OS_APP_DROPS")
        .expect("drops")
        .as_ptr() as usize;
    let polls_ptr = loader
        .atomic_u32(a, c"OS_APP_POLLS")
        .expect("polls")
        .as_ptr() as usize;
    let cont_ptr = loader
        .atomic_u32(b, c"OS_APP_CONTINUATIONS")
        .expect("continuations")
        .as_ptr() as usize;
    let word_ptr = loader
        .atomic_u64(a, c"OS_APP_WORD_ADDR")
        .expect("word")
        .as_ptr() as usize;
    let handle = on_spin(flag, move || {
        timer_signal(thread, 1_000);
        wait_until(|| preempt_acks() >= 1);
        assert_eq!(u32_at(drops_ptr), 0);
        assert_eq!(u32_at(polls_ptr), 1);
        assert_eq!(u32_at(cont_ptr), 1);
        let addr = u64_at(word_ptr);
        assert!(addr >= stack_lo as u64);
        assert!(addr + 8 <= stack_hi as u64);
        assert_eq!(u64_at(addr as usize), WORD);
        timer_signal(thread, 4_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(drops(&loader, a), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(polls(&loader, a), 1);
}

#[test]
fn switch_budget_zero_runs_on_the_interrupt_return() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_ZERO_A")).expect("A");
    let b = loader.load(env!("FIXTURE_ZERO_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));
    assert!(loader.set_switch_budget_us(a, Some(0)));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    park_higher(&mut loader, b);

    let thread = current_thread();
    let flag = spinning(&loader, a) as usize;
    let cont = loader
        .atomic_u32(b, c"OS_APP_CONTINUATIONS")
        .expect("continuations")
        .as_ptr() as usize;
    let handle = on_spin(flag as *const AtomicU32, move || {
        timer_signal(thread, 1_000);
        wait_until(|| u32_at(cont) == 1);
        store_u32(flag, 0);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert!(!loader.jumped());
    assert_eq!(polls(&loader, a), 1);
    assert_eq!(loader.grant_is_zero(a), Some(false));
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn same_level_waits_for_await() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_LEVEL_SLEEP")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let a = loader.load(env!("FIXTURE_LEVEL_SPIN")).expect("A");
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 0));
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let cont = loader
        .atomic_u32(b, c"OS_APP_CONTINUATIONS")
        .expect("continuations")
        .as_ptr() as usize;
    let handle = on_spin(flag, move || {
        timer_signal(thread, 1_000);
        wait_until(|| preempt_acks() >= 1);
        assert_eq!(u32_at(cont), 0);
        timer_signal(thread, 4_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.queue(), &[b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn lower_level_does_not_arm_the_switch_budget() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_LOWER_SLEEP")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let a = loader.load(env!("FIXTURE_LOWER_SPIN")).expect("A");
    assert!(loader.set_level(a, 1));
    assert!(loader.set_level(b, 0));
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let cont = loader
        .atomic_u32(b, c"OS_APP_CONTINUATIONS")
        .expect("continuations")
        .as_ptr() as usize;
    let handle = on_spin(flag, move || {
        timer_signal(thread, 1_000);
        wait_until(|| preempt_acks() >= 1);
        assert_eq!(u32_at(cont), 0);
        timer_signal(thread, 4_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(loader.queue(), &[b]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, b), 1);
}

#[test]
fn no_waiter_ignores_the_switch_budget() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_ALONE")).expect("A");
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    let (stack_lo, stack_hi) = loader.stack_range(a).expect("stack");

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let word_ptr = loader
        .atomic_u64(a, c"OS_APP_WORD_ADDR")
        .expect("word")
        .as_ptr() as usize;
    let handle = on_spin(flag, move || {
        timer_signal(thread, 1_000);
        wait_until(|| preempt_acks() >= 1);
        let addr = u64_at(word_ptr);
        assert!(addr >= stack_lo as u64 && addr + 8 <= stack_hi as u64);
        assert_eq!(u64_at(addr as usize), WORD);
        timer_signal(thread, 4_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(loader.grant_is_zero(a), Some(true));
}

#[test]
fn preempted_time_does_not_count() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_GAP_A")).expect("A");
    let b = loader.load(env!("FIXTURE_GAP_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    assert!(loader.set_stuck_budget_us(b, 5_000));
    park_higher(&mut loader, b);

    let thread = current_thread();
    let flag = spinning(&loader, a) as usize;
    let b_spin = spinning(&loader, b) as usize;
    let release = loader
        .atomic_u32(b, c"OS_APP_RELEASE")
        .expect("release")
        .as_ptr() as usize;
    let polls_ptr = loader
        .atomic_u32(a, c"OS_APP_POLLS")
        .expect("polls")
        .as_ptr() as usize;
    let handle = on_spin(flag as *const AtomicU32, move || {
        timer_signal(thread, 1_000);
        wait_until(|| u32_at(b_spin) != 0);
        timer_signal(thread, 4_000);
        wait_until(|| preempt_acks() >= 1);
        store_u32(release, 1);
        wait_until(|| preempt_acks() >= 2);
        timer_signal(thread, 3_000);
        wait_until(|| preempt_acks() >= 3);
        assert_eq!(u32_at(polls_ptr), 1);
        store_u32(flag, 0);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert!(!loader.jumped());
    assert_eq!(polls(&loader, a), 1);
    assert_eq!(loader.grant_is_zero(a), Some(false));
    assert_eq!(loader.grant_is_zero(b), Some(false));
}

#[test]
fn stuck_budget_kills_after_resume() {
    let _guard = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let a = loader.load(env!("FIXTURE_RESUME_A")).expect("A");
    let b = loader.load(env!("FIXTURE_RESUME_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_SLEEP_US", 1_000u32));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_level(b, 1));
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    assert!(loader.set_stuck_budget_us(b, 5_000));
    park_higher(&mut loader, b);

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let b_spin = spinning(&loader, b) as usize;
    let release = loader
        .atomic_u32(b, c"OS_APP_RELEASE")
        .expect("release")
        .as_ptr() as usize;
    let handle = on_spin(flag, move || {
        timer_signal(thread, 1_000);
        wait_until(|| u32_at(b_spin) != 0);
        store_u32(release, 1);
        wait_until(|| preempt_acks() >= 1);
        timer_signal(thread, 4_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(drops(&loader, a), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.grant_is_zero(b), Some(false));
    assert!(!loader.queue().contains(&a));
    let seen = polls(&loader, a);
    assert_eq!(loader.turn(), None);
    assert_eq!(polls(&loader, a), seen);
}
