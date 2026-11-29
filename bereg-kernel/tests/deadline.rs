//! Step 4 substep 4. One live stuck deadline, and a blown budget at each position.

use std::hint::spin_loop;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;

use bereg_abi::PollStatus;
use bereg_kernel::{
    current_thread, lock_signal_gate, preempt_acks, reset_preempt, timer_signal, timer_signal_view,
    ClockView, Loader,
};

static FIXTURE: Mutex<()> = Mutex::new(());

const KEPT: u32 = 0xA5A5_11AD;
const SENT: u32 = 0x1122_3344;

fn lock() -> MutexGuard<'static, ()> {
    FIXTURE.lock().unwrap_or_else(|err| err.into_inner())
}

fn word(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(Ordering::Relaxed)
    }
}

fn spinning(loader: &Loader, id: u32) -> *const AtomicU32 {
    loader
        .atomic_u32(id, c"OS_APP_SPINNING")
        .expect("spin")
        .as_ptr()
}

fn go_ptr(loader: &Loader, id: u32) -> usize {
    loader.atomic_u32(id, c"OS_APP_GO").expect("go").as_ptr() as usize
}

fn u32_at(ptr: usize) -> u32 {
    unsafe { (*(ptr as *const AtomicU32)).load(Ordering::Acquire) }
}

fn store_u32(ptr: usize, value: u32) {
    unsafe { (*(ptr as *mut AtomicU32)).store(value, Ordering::Release) }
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

fn clock_view() -> ClockView {
    ClockView {
        before_deadline: AtomicU64::new(0),
        before_now: AtomicU64::new(0),
        before_switch: AtomicU32::new(0),
        after_deadline: AtomicU64::new(0),
        after_now: AtomicU64::new(0),
        after_switch: AtomicU32::new(0),
    }
}

fn zero(loader: &Loader, id: u32) {
    for symbol in [
        c"OS_APP_POLLS",
        c"OS_APP_DROPS",
        c"OS_APP_RX",
        c"OS_APP_WORD",
        c"OS_APP_SPINNING",
        c"OS_APP_GO",
    ] {
        assert!(loader.write(id, symbol, 0u32));
    }
}

fn park_b(loader: &mut Loader, script: u32) -> u32 {
    let b = loader.load(env!("FIXTURE_DEADLINE_B")).expect("B");
    zero(loader, b);
    assert!(loader.write(b, c"OS_APP_SCRIPT", script));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    zero(loader, b);
    assert!(loader.write(b, c"OS_APP_SCRIPT", script));
    b
}

fn load_caller(loader: &mut Loader, script: u32) -> u32 {
    let a = loader.load(env!("FIXTURE_DEADLINE_A")).expect("A");
    zero(loader, a);
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(a, c"OS_APP_SCRIPT", script));
    assert!(loader.write(a, c"OS_APP_TX", SENT));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    a
}

fn load_c(loader: &mut Loader, script: u32, level: u32) -> u32 {
    let c = loader.load(env!("FIXTURE_DEADLINE_C")).expect("C");
    zero(loader, c);
    assert!(loader.write(c, c"OS_APP_ROLE", 2u32));
    assert!(loader.write(c, c"OS_APP_SCRIPT", script));
    assert!(loader.set_level(c, level));
    c
}

/// C's first poll parks on its sleep, so a later signal is what queues it.
fn park_c(loader: &mut Loader, script: u32) -> u32 {
    let c = load_c(loader, script, 1);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    zero(loader, c);
    assert!(loader.write(c, c"OS_APP_ROLE", 2u32));
    assert!(loader.write(c, c"OS_APP_SCRIPT", script));
    c
}

fn signal_view(thread: u64, us: u64, view: &ClockView, ack: &mut u32) {
    timer_signal_view(thread, us, std::ptr::null_mut(), view as *const ClockView as *mut ClockView);
    *ack += 1;
    let target = *ack;
    wait_until(|| preempt_acks() >= target);
}

#[test]
fn deadline_is_shared() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 3);
    let a = load_caller(&mut loader, 0);
    assert!(loader.set_switch_budget_us(a, Some(0)));
    assert_eq!(loader.queue(), &[a]);

    let thread = current_thread();
    let b_spin = spinning(&loader, b);
    let a_spin = spinning(&loader, a) as usize;
    let b_go = go_ptr(&loader, b);
    let a_go = go_ptr(&loader, a);
    let handle = on_spin(b_spin, move || {
        let mut ack = 0;
        let during_b = clock_view();
        signal_view(thread, 1_000, &during_b, &mut ack);
        assert_eq!(during_b.before_switch.load(Ordering::Acquire), 0);
        assert_eq!(during_b.after_switch.load(Ordering::Acquire), 0);
        assert_eq!(
            during_b.before_deadline.load(Ordering::Acquire),
            during_b.before_now.load(Ordering::Acquire) + 5_000
        );
        assert_eq!(
            during_b.after_deadline.load(Ordering::Acquire),
            during_b.before_deadline.load(Ordering::Acquire)
        );
        assert_eq!(
            during_b.after_now.load(Ordering::Acquire),
            during_b.before_now.load(Ordering::Acquire) + 1_000
        );
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        let during_a = clock_view();
        signal_view(thread, 0, &during_a, &mut ack);
        assert_eq!(
            during_a.before_deadline.load(Ordering::Acquire),
            during_b.before_deadline.load(Ordering::Acquire)
        );
        assert_eq!(
            during_a.before_now.load(Ordering::Acquire),
            during_b.after_now.load(Ordering::Acquire)
        );
        assert_eq!(
            during_a.before_deadline.load(Ordering::Acquire)
                - during_a.before_now.load(Ordering::Acquire),
            4_000
        );
        assert_eq!(during_a.before_switch.load(Ordering::Acquire), 0);
        assert_eq!(during_a.after_switch.load(Ordering::Acquire), 0);
        store_u32(a_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, a, c"OS_APP_WORD"), KEPT);
    assert_eq!(word(&loader, a, c"OS_APP_RX").to_le_bytes(), *b"pong");
    assert_eq!(loader.polls(c), Some(0));
}

#[test]
fn switch_budget_stays_unarmed() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 3);
    let a = load_caller(&mut loader, 0);
    assert!(loader.set_switch_budget_us(a, Some(0)));
    let polls_c = loader.atomic_u32(c, c"OS_APP_POLLS").expect("polls").as_ptr() as usize;

    let thread = current_thread();
    let b_spin = spinning(&loader, b);
    let a_spin = spinning(&loader, a) as usize;
    let b_go = go_ptr(&loader, b);
    let a_go = go_ptr(&loader, a);
    let handle = on_spin(b_spin, move || {
        let mut ack = 0;
        let during_b = clock_view();
        signal_view(thread, 1_000, &during_b, &mut ack);
        assert_eq!(during_b.after_switch.load(Ordering::Acquire), 0);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        let during_a = clock_view();
        signal_view(thread, 0, &during_a, &mut ack);
        assert_eq!(during_a.before_switch.load(Ordering::Acquire), 0);
        assert_eq!(during_a.after_switch.load(Ordering::Acquire), 0);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(a_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(loader.polls(c), Some(0));
}

#[test]
fn stuck_before_send_reclaims_a() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let b_stats = loader.grant_stats(b).expect("B stats");
    let a = load_caller(&mut loader, 1);
    let c = load_c(&mut loader, 0, 0);

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let handle = on_spin(flag, move || {
        timer_signal(thread, 5_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(loader.poll_order(), &[a]);
    assert_eq!(word(&loader, a, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.grant_is_zero(b), Some(false));
    assert_eq!(loader.grant_stats(b), Some(b_stats));
    assert_eq!(loader.polls(b), Some(0));
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.polls(c), Some(1));
}

#[test]
fn stuck_after_send_queues_b() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 3);
    let a = load_caller(&mut loader, 2);

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let handle = on_spin(flag, move || {
        timer_signal(thread, 5_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert_eq!(loader.poll_order(), &[a]);
    assert_eq!(word(&loader, a, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert!(loader.queue().contains(&b));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
}

#[test]
fn stuck_during_b_reclaims_both() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 1);
    let a = load_caller(&mut loader, 0);
    let c = load_c(&mut loader, 0, 0);

    let thread = current_thread();
    let flag = spinning(&loader, b);
    let handle = on_spin(flag, move || {
        timer_signal(thread, 5_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(loader.poll_order(), &[a, b]);
    assert_eq!(word(&loader, a, c"OS_APP_DROPS"), 0);
    assert_eq!(word(&loader, b, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.grant_is_zero(b), Some(true));
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
    assert_eq!(loader.polls(a), Some(1));
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.polls(c), Some(1));
    assert_eq!(loader.polls(a), Some(1));
}

#[test]
fn stuck_after_reply_reclaims_a() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let a = load_caller(&mut loader, 3);
    let c = load_c(&mut loader, 0, 0);

    let thread = current_thread();
    let b_spin = spinning(&loader, b);
    let a_spin = spinning(&loader, a) as usize;
    let b_go = go_ptr(&loader, b);
    let handle = on_spin(b_spin, move || {
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        timer_signal(thread, 5_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, a, c"OS_APP_DROPS"), 0);
    assert_eq!(word(&loader, b, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.grant_is_zero(b), Some(false));
    assert_eq!(word(&loader, a, c"OS_APP_RX").to_le_bytes(), *b"pong");
    assert_eq!(loader.polls(b), Some(1));
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.polls(c), Some(1));
}

#[test]
fn switch_before_send_then_the_call() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 1);
    assert!(loader.set_stuck_budget_us(c, 50_000));
    let a = load_caller(&mut loader, 4);
    assert!(loader.set_switch_budget_us(a, Some(1_000)));

    let thread = current_thread();
    let a_spin = spinning(&loader, a);
    let a_phase = a_spin as usize;
    let c_spin = spinning(&loader, c) as usize;
    let b_spin = spinning(&loader, b) as usize;
    let a_go = go_ptr(&loader, a);
    let b_go = go_ptr(&loader, b);
    let c_go = go_ptr(&loader, c);
    let handle = on_spin(a_spin, move || {
        timer_signal(thread, 1_000);
        wait_until(|| u32_at(c_spin) == 1);
        timer_signal(thread, 2_000);
        wait_until(|| preempt_acks() >= 1);
        store_u32(c_go, 1);
        wait_until(|| preempt_acks() >= 2);
        let resumed = clock_view();
        let mut ack = preempt_acks();
        signal_view(thread, 0, &resumed, &mut ack);
        assert_eq!(resumed.after_deadline.load(Ordering::Acquire), 7_000);
        assert_eq!(resumed.after_now.load(Ordering::Acquire), 3_000);
        assert_eq!(
            resumed.after_deadline.load(Ordering::Acquire)
                - resumed.after_now.load(Ordering::Acquire),
            4_000
        );
        store_u32(a_go, 1);
        wait_until(|| u32_at(b_spin) == 1);
        let during_b = clock_view();
        signal_view(thread, 0, &during_b, &mut ack);
        assert_eq!(during_b.before_deadline.load(Ordering::Acquire), 7_000);
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_phase) == 2);
        let during_a = clock_view();
        signal_view(thread, 0, &during_a, &mut ack);
        assert_eq!(during_a.before_deadline.load(Ordering::Acquire), 7_000);
        store_u32(a_go, 2);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, a, c"OS_APP_WORD"), KEPT);
}

#[test]
fn switch_during_b_returns_into_b() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 3);
    let a = load_caller(&mut loader, 0);
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    let polls_c = loader.atomic_u32(c, c"OS_APP_POLLS").expect("polls").as_ptr() as usize;

    let thread = current_thread();
    let b_spin = spinning(&loader, b);
    let a_spin = spinning(&loader, a) as usize;
    let b_go = go_ptr(&loader, b);
    let a_go = go_ptr(&loader, a);
    let handle = on_spin(b_spin, move || {
        let mut ack = 0;
        let during_b = clock_view();
        signal_view(thread, 1_000, &during_b, &mut ack);
        assert_eq!(during_b.before_deadline.load(Ordering::Acquire), 5_000);
        assert_eq!(during_b.after_deadline.load(Ordering::Acquire), 5_000);
        assert_eq!(during_b.after_now.load(Ordering::Acquire), 1_000);
        assert_eq!(during_b.after_switch.load(Ordering::Acquire), 0);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        let during_a = clock_view();
        signal_view(thread, 0, &during_a, &mut ack);
        assert_eq!(
            during_a.before_deadline.load(Ordering::Acquire)
                - during_a.before_now.load(Ordering::Acquire),
            4_000
        );
        store_u32(a_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.polls(c), Some(0));
}

#[test]
fn switch_after_reply_returns_into_a() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 3);
    let a = load_caller(&mut loader, 0);
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    let polls_c = loader.atomic_u32(c, c"OS_APP_POLLS").expect("polls").as_ptr() as usize;

    let thread = current_thread();
    let b_spin = spinning(&loader, b);
    let a_spin = spinning(&loader, a) as usize;
    let b_go = go_ptr(&loader, b);
    let a_go = go_ptr(&loader, a);
    let handle = on_spin(b_spin, move || {
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        let during_a = clock_view();
        let mut ack = preempt_acks();
        signal_view(thread, 1_000, &during_a, &mut ack);
        assert_eq!(during_a.after_deadline.load(Ordering::Acquire), 5_000);
        assert_eq!(during_a.after_switch.load(Ordering::Acquire), 0);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(a_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(c), Some(1));
}

#[test]
fn switch_twice_then_the_call() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 2);
    assert!(loader.set_stuck_budget_us(c, 50_000));
    let a = load_caller(&mut loader, 5);
    assert!(loader.set_switch_budget_us(a, Some(1_000)));

    let thread = current_thread();
    let a_spin = spinning(&loader, a);
    let a_phase = a_spin as usize;
    let c_spin = spinning(&loader, c) as usize;
    let b_spin = spinning(&loader, b) as usize;
    let a_go = go_ptr(&loader, a);
    let b_go = go_ptr(&loader, b);
    let c_go = go_ptr(&loader, c);
    let handle = on_spin(a_spin, move || {
        timer_signal(thread, 1_000);
        wait_until(|| u32_at(c_spin) == 1);
        timer_signal(thread, 2_000);
        wait_until(|| preempt_acks() >= 1);
        store_u32(c_go, 1);
        wait_until(|| preempt_acks() >= 2);
        store_u32(a_go, 1);
        wait_until(|| u32_at(a_phase) == 2);
        timer_signal(thread, 1_000);
        wait_until(|| u32_at(c_spin) == 2);
        timer_signal(thread, 2_000);
        wait_until(|| preempt_acks() >= 3);
        store_u32(c_go, 2);
        wait_until(|| preempt_acks() >= 4);
        store_u32(a_go, 2);
        wait_until(|| u32_at(b_spin) == 1);
        let during_b = clock_view();
        let mut ack = preempt_acks();
        signal_view(thread, 0, &during_b, &mut ack);
        assert_eq!(during_b.before_deadline.load(Ordering::Acquire), 9_000);
        store_u32(b_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, a, c"OS_APP_WORD"), KEPT);
}

#[test]
fn stuck_and_switch_both_due_kills() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let _b = park_b(&mut loader, 0);
    let c = park_c(&mut loader, 3);
    let a = load_caller(&mut loader, 1);
    assert!(loader.set_switch_budget_us(a, Some(1_000)));

    let thread = current_thread();
    let flag = spinning(&loader, a);
    let handle = on_spin(flag, move || {
        timer_signal(thread, 5_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, a, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(c), Some(1));
}
