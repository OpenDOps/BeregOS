//! Step 4 substep 5. A call is not pushed, and a higher-level socket wake waits.

use std::hint::spin_loop;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;

use bereg_abi::PollStatus;
use bereg_kernel::{
    current_thread, lock_signal_gate, preempt_acks, reset_preempt, timer_signal, timer_signal_send,
    timer_signal_view, ClockView, Loader,
};

static FIXTURE: Mutex<()> = Mutex::new(());

const SENT: u32 = 0x1122_3344;
const CYCLE: u32 = 0xC1C1_E005;
const NET: u32 = 0x4E54_0001;
const KEPT: u32 = 0xA5A5_11AD;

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

fn signal_view(thread: u64, us: u64, view: &ClockView, ack: &mut u32) {
    timer_signal_view(
        thread,
        us,
        std::ptr::null_mut(),
        view as *const ClockView as *mut ClockView,
    );
    *ack += 1;
    let target = *ack;
    wait_until(|| preempt_acks() >= target);
}

fn zero(loader: &Loader, id: u32) {
    for symbol in [
        c"OS_APP_POLLS",
        c"OS_APP_RX",
        c"OS_APP_WORD",
        c"OS_APP_SPINNING",
        c"OS_APP_GO",
    ] {
        assert!(loader.write(id, symbol, 0u32));
    }
}

fn write_role(loader: &Loader, id: u32, role: u32, script: u32) {
    assert!(loader.write(id, c"OS_APP_ROLE", role));
    assert!(loader.write(id, c"OS_APP_SCRIPT", script));
}

fn load_image(loader: &mut Loader, path: &str, role: u32, script: u32) -> u32 {
    let id = loader.load(path).expect("image");
    zero(loader, id);
    write_role(loader, id, role, script);
    id
}

fn park(loader: &mut Loader, path: &str, role: u32, script: u32) -> u32 {
    let id = load_image(loader, path, role, script);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    zero(loader, id);
    write_role(loader, id, role, script);
    id
}

fn count(queue: &[u32], id: u32) -> usize {
    queue.iter().filter(|queued| **queued == id).count()
}

#[test]
fn cycle_is_not_pushed() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park(&mut loader, env!("FIXTURE_NOPUSH_B"), 0, 0);
    let a = load_image(&mut loader, env!("FIXTURE_NOPUSH_A"), 1, 0);
    assert!(loader.write(a, c"OS_APP_TX", SENT));
    let c = load_image(&mut loader, env!("FIXTURE_NOPUSH_C"), 2, 0);
    assert_eq!(loader.queue(), &[a, c]);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(loader.polls(a), Some(2));
    assert_eq!(loader.polls(b), Some(1));
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(word(&loader, a, c"OS_APP_RX"), CYCLE);
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.queue(), &[c]);
}

#[test]
fn queued_waiter_stays_one_entry() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = load_image(&mut loader, env!("FIXTURE_NOPUSH_B"), 0, 3);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert_eq!(loader.deadline(b), Some(1_000));
    zero(&loader, b);
    write_role(&loader, b, 0, 3);
    loader.advance(1_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[b]);

    let a = load_image(&mut loader, env!("FIXTURE_NOPUSH_A"), 1, 1);
    assert!(loader.write(a, c"OS_APP_TX", SENT));
    assert!(loader.set_level(a, 1));
    assert_eq!(loader.queue(), &[b, a]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[a]);
    assert_eq!(loader.polls(b), Some(0));
    assert_eq!(count(loader.queue(), b), 1);
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.socket_held_bytes("motion.command"), Some(4));
    assert_eq!(loader.packet_free_count(), 7);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[b]);
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
    assert_eq!(loader.packet_free_count(), 8);
}

#[test]
fn try_send_appends() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park(&mut loader, env!("FIXTURE_NOPUSH_B"), 0, 1);
    let calls = loader.entry_calls();
    assert_eq!(loader.try_send("motion.command", &SENT.to_le_bytes()), 4);
    assert_eq!(loader.entry_calls(), calls);
    assert_eq!(loader.poll_order(), &[b]);
    assert_eq!(loader.queue(), &[b]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[b]);
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
}

#[test]
fn send_without_a_reply_appends() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park(&mut loader, env!("FIXTURE_NOPUSH_B"), 0, 1);
    let a = load_image(&mut loader, env!("FIXTURE_NOPUSH_A"), 1, 2);
    assert!(loader.write(a, c"OS_APP_TX", SENT));
    assert_eq!(loader.queue(), &[a]);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[a]);
    assert_eq!(loader.queue(), &[b]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[b]);
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
}

#[test]
fn empty_reply_parks_the_caller() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park(&mut loader, env!("FIXTURE_NOPUSH_B"), 0, 1);
    let a = load_image(&mut loader, env!("FIXTURE_NOPUSH_A"), 1, 1);
    assert!(loader.write(a, c"OS_APP_TX", SENT));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    let c = load_image(&mut loader, env!("FIXTURE_NOPUSH_D"), 3, 0);
    assert_eq!(loader.queue(), &[a, c]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.queue(), &[c]);
    assert!(loader.deadline(a).is_none());
    assert!(loader.poll_budget().is_none());

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[c]);
    assert_eq!(loader.polls(c), Some(1));
}

struct Wake {
    a: u32,
    b: u32,
    c: u32,
    d: Option<u32>,
}

fn wake_setup(loader: &mut Loader, a_script: u32, c_script: u32, with_d: bool) -> Wake {
    let b = park(loader, env!("FIXTURE_NOPUSH_B"), 0, 2);
    let c = load_image(loader, env!("FIXTURE_NOPUSH_C"), 2, c_script);
    assert!(loader.set_level(c, 1));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    zero(loader, c);
    write_role(loader, c, 2, c_script);
    assert!(loader.set_stuck_budget_us(c, 50_000));

    let a = load_image(loader, env!("FIXTURE_NOPUSH_A"), 1, a_script);
    assert!(loader.write(a, c"OS_APP_TX", SENT));
    assert!(loader.set_level(a, 0));
    assert!(loader.set_stuck_budget_us(a, 5_000));
    assert!(loader.set_switch_budget_us(a, Some(1_000)));
    let d = if with_d {
        let d = load_image(loader, env!("FIXTURE_NOPUSH_D"), 3, 0);
        assert!(loader.set_level(d, 0));
        Some(d)
    } else {
        None
    };
    Wake { a, b, c, d }
}

#[test]
fn higher_c_runs_before_the_call() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let wake = wake_setup(&mut loader, 3, 1, false);
    assert_eq!(loader.queue(), &[wake.a]);

    let thread = current_thread();
    let packet = NET.to_le_bytes();
    let a_spin = spinning(&loader, wake.a);
    let c_spin = spinning(&loader, wake.c) as usize;
    let b_spin = spinning(&loader, wake.b) as usize;
    let a_go = go_ptr(&loader, wake.a);
    let b_go = go_ptr(&loader, wake.b);
    let c_go = go_ptr(&loader, wake.c);
    let handle = on_spin(a_spin, move || {
        timer_signal_send(thread, 1_000, b"net.packet", &packet, std::ptr::null_mut());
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
        store_u32(a_go, 1);
        wait_until(|| u32_at(b_spin) == 1);
        let during_b = clock_view();
        signal_view(thread, 0, &during_b, &mut ack);
        assert_eq!(during_b.before_deadline.load(Ordering::Acquire), 7_000);
        store_u32(b_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.polls(wake.a), Some(2));
    assert_eq!(loader.polls(wake.c), Some(1));
    assert_eq!(word(&loader, wake.c, c"OS_APP_RX"), NET);
    assert_eq!(word(&loader, wake.a, c"OS_APP_WORD"), KEPT);
}

#[test]
fn higher_c_waits_through_the_resume() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let wake = wake_setup(&mut loader, 4, 0, true);
    let d = wake.d.expect("D");
    assert_eq!(loader.queue(), &[wake.a, d]);

    let thread = current_thread();
    let packet = NET.to_le_bytes();
    let b_spin = spinning(&loader, wake.b);
    let a_spin = spinning(&loader, wake.a) as usize;
    let polls_c = loader
        .atomic_u32(wake.c, c"OS_APP_POLLS")
        .expect("polls")
        .as_ptr() as usize;
    let b_go = go_ptr(&loader, wake.b);
    let a_go = go_ptr(&loader, wake.a);
    let handle = on_spin(b_spin, move || {
        let during_b = clock_view();
        timer_signal_send(
            thread,
            1_000,
            b"net.packet",
            &packet,
            &during_b as *const ClockView as *mut ClockView,
        );
        wait_until(|| preempt_acks() >= 1);
        assert_eq!(during_b.before_switch.load(Ordering::Acquire), 0);
        assert_eq!(during_b.after_switch.load(Ordering::Acquire), 0);
        assert_eq!(during_b.before_deadline.load(Ordering::Acquire), 5_000);
        assert_eq!(during_b.after_deadline.load(Ordering::Acquire), 5_000);
        assert_eq!(during_b.after_now.load(Ordering::Acquire), 1_000);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        let during_a = clock_view();
        let mut ack = preempt_acks();
        signal_view(thread, 0, &during_a, &mut ack);
        assert_eq!(
            during_a.before_deadline.load(Ordering::Acquire)
                - during_a.before_now.load(Ordering::Acquire),
            4_000
        );
        assert_eq!(during_a.before_switch.load(Ordering::Acquire), 0);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(a_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.polls(wake.c), Some(0));
    assert_eq!(loader.polls(d), Some(0));
    assert!(loader.queue().contains(&wake.c));
    assert!(loader.queue().contains(&d));
    assert_eq!(count(loader.queue(), d), 1);
}

#[test]
fn higher_c_is_next_after_the_call() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let wake = wake_setup(&mut loader, 4, 0, true);
    let d = wake.d.expect("D");
    assert_eq!(loader.queue(), &[wake.a, d]);

    let thread = current_thread();
    let packet = NET.to_le_bytes();
    let b_spin = spinning(&loader, wake.b);
    let a_spin = spinning(&loader, wake.a) as usize;
    let polls_c = loader
        .atomic_u32(wake.c, c"OS_APP_POLLS")
        .expect("polls")
        .as_ptr() as usize;
    let b_go = go_ptr(&loader, wake.b);
    let a_go = go_ptr(&loader, wake.a);
    let handle = on_spin(b_spin, move || {
        timer_signal_send(thread, 1_000, b"net.packet", &packet, std::ptr::null_mut());
        wait_until(|| preempt_acks() >= 1);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(b_go, 1);
        wait_until(|| u32_at(a_spin) == 1);
        assert_eq!(u32_at(polls_c), 0);
        store_u32(a_go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.polls(wake.c), Some(0));
    assert!(loader.queue().contains(&wake.c));
    assert!(loader.queue().contains(&d));

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[wake.c]);
    assert_eq!(word(&loader, wake.c, c"OS_APP_RX"), NET);
    assert_eq!(loader.queue(), &[d]);
    assert_eq!(loader.polls(d), Some(0));
}
