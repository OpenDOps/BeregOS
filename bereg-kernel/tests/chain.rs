//! Step 11. A calls B, B calls D, and A's deadline fires during D.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;

use bereg_abi::PollStatus;
use bereg_kernel::{
    current_thread, lock_signal_gate, preempt_acks, reset_preempt, timer_signal, timer_signal_view,
    ClockView, Loader,
};

static FIXTURE: Mutex<()> = Mutex::new(());

const A_BUDGET: u64 = 5_000;
const B_BUDGET: u64 = 5_000;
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

fn store_u32(ptr: usize, value: u32) {
    unsafe { (*(ptr as *mut AtomicU32)).store(value, Ordering::Release) }
}

fn wait_until(flag: impl Fn() -> bool) {
    for _ in 0..100_000_000 {
        if flag() {
            return;
        }
        std::hint::spin_loop();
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

fn write_role(loader: &mut Loader, id: u32, role: u32) {
    assert!(loader.write(id, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(id, c"OS_APP_ROLE", role));
    assert!(loader.write(id, c"OS_APP_DROPS", 0u32));
    assert!(loader.write(id, c"OS_APP_RX", 0u32));
    assert!(loader.write(id, c"OS_APP_SPINNING", 0u32));
    assert!(loader.write(id, c"OS_APP_GO", 0u32));
}

fn park(loader: &mut Loader, path: &str, role: u32) -> u32 {
    let id = loader.load(path).expect(path);
    write_role(loader, id, role);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    write_role(loader, id, role);
    id
}

/// D and B are parked. A is queued, and both stuck budgets are armed values.
fn prepare(loader: &mut Loader) -> (u32, u32, u32) {
    let d = park(loader, env!("FIXTURE_CHAIN_D"), 0);
    let b = park(loader, env!("FIXTURE_CHAIN_B"), 2);
    assert!(loader.set_stuck_budget_us(b, B_BUDGET));
    let a = loader.load(env!("FIXTURE_CHAIN_A")).expect("A");
    write_role(loader, a, 1);
    assert!(loader.set_stuck_budget_us(a, A_BUDGET));
    assert_eq!(loader.queue(), &[a]);
    (a, b, d)
}

/// Run the chain until D spins, then pass A's deadline.
fn blow(loader: &mut Loader, d: u32) {
    let thread = current_thread();
    let flag = spinning(loader, d);
    let handle = on_spin(flag, move || {
        timer_signal(thread, A_BUDGET);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
}

#[test]
fn middle_caller_resumes_on_its_own_budget() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let (a, b, d) = prepare(&mut loader);

    blow(&mut loader, d);
    assert!(loader.jumped());
    assert_eq!(loader.poll_order(), &[a, b, d]);
    assert_eq!(word(&loader, a, c"OS_APP_DROPS"), 0);
    assert_eq!(word(&loader, d, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(a), Some(true));
    assert_eq!(loader.grant_is_zero(d), Some(true));
    assert_eq!(loader.grant_is_zero(b), Some(false));
    assert_eq!(loader.queue(), &[b]);

    reset_preempt();
    let thread = current_thread();
    let flag = spinning(&loader, b);
    let go = go_ptr(&loader, b);
    let seen_deadline = AtomicU64::new(0);
    let seen_now = AtomicU64::new(0);
    let deadline_ptr = &seen_deadline as *const AtomicU64 as usize;
    let now_ptr = &seen_now as *const AtomicU64 as usize;
    let handle = on_spin(flag, move || {
        let view = clock_view();
        timer_signal_view(
            thread,
            0,
            std::ptr::null_mut(),
            &view as *const ClockView as *mut ClockView,
        );
        wait_until(|| preempt_acks() >= 1);
        let deadline = view.before_deadline.load(Ordering::Acquire);
        let now = view.before_now.load(Ordering::Acquire);
        unsafe {
            (*(deadline_ptr as *const AtomicU64)).store(deadline, Ordering::Release);
            (*(now_ptr as *const AtomicU64)).store(now, Ordering::Release);
        }
        store_u32(go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    let now = seen_now.load(Ordering::Acquire);
    let deadline = seen_deadline.load(Ordering::Acquire);
    assert_eq!(now, A_BUDGET);
    assert_eq!(deadline, now + B_BUDGET);
    assert_ne!(deadline, A_BUDGET);
    assert_eq!(loader.poll_order(), &[b]);
}

#[test]
fn datagram_already_sent_stays_for_the_middle() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let (_a, b, d) = prepare(&mut loader);

    blow(&mut loader, d);
    assert_eq!(loader.queue(), &[b]);

    reset_preempt();
    let flag = spinning(&loader, b);
    let go = go_ptr(&loader, b);
    let handle = on_spin(flag, move || {
        store_u32(go, 1);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, b, c"OS_APP_RX"), SENT);
    assert_eq!(loader.packet_free_count(), 8);
}
