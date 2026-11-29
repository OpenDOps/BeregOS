//! Step 7 gates. A signal is the timer interrupt. It longjmps only when the poll budget is due.

use std::hint::spin_loop;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use bereg_abi::{AppCtx, PollStatus};
use bereg_kernel::{
    current_thread, kill_signal, lock_signal_gate, preempt_acks, reset_preempt, timer_signal,
    AllocReport, Loader,
};

fn gate() -> bereg_kernel::SignalGate {
    lock_signal_gate()
}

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

fn wait_until(flag: impl Fn() -> bool) {
    for _ in 0..100_000_000 {
        if flag() {
            return;
        }
        spin_loop();
    }
    panic!("timed out");
}

/// `body` runs once `id` is inside its spin. `turn` is in progress on this thread.
fn on_spin(flag: *const AtomicU32, body: impl FnOnce() + Send + 'static) -> thread::JoinHandle<()> {
    let flag = flag as usize;
    thread::spawn(move || {
        let flag = flag as *const AtomicU32;
        wait_until(|| unsafe { (*flag).load(Ordering::Acquire) } != 0);
        body();
    })
}

#[test]
fn tick_while_current_does_not_restart() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    loader.set_poll_budget_us(5_000);
    let sleeper = loader.load(env!("FIXTURE_TICK_SLEEP")).expect("sleeper");
    let spinner = loader.load(env!("FIXTURE_TICK_SPIN")).expect("spinner");
    assert!(loader.write(sleeper, c"OS_APP_SLEEP_US", 1_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let thread = current_thread();
    let flag = spinning(&loader, spinner) as usize;
    let handle = on_spin(flag as *const AtomicU32, move || {
        timer_signal(thread, 1_000);
        wait_until(|| preempt_acks() >= 1);
        timer_signal(thread, 4_000);
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert_eq!(loader.now(), 5_000);
    assert!(loader.jumped());
    assert_eq!(polls(&loader, spinner), 1);
    assert_eq!(loader.queue(), &[sleeper]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, sleeper), 1);
}

#[test]
fn budget_abandons_a_spin() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let sleeper = loader.load(env!("FIXTURE_BUDGET_SLEEP")).expect("sleeper");
    let spinner = loader.load(env!("FIXTURE_BUDGET_SPIN")).expect("spinner");
    assert!(loader.write(sleeper, c"OS_APP_SLEEP_US", 5_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let thread = current_thread();
    let flag = spinning(&loader, spinner);
    let handle = on_spin(flag, move || timer_signal(thread, 1_000));
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert_eq!(loader.now(), 1_000);
    assert!(loader.jumped());
    assert_eq!(drops(&loader, spinner), 0);
    assert_eq!(loader.grant_is_zero(spinner), Some(true));
    assert!(loader.queue().is_empty());
    loader.advance(4_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[sleeper]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, sleeper), 1);
}

#[test]
fn kill_reclaims_a_live_grant() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let sleeper = loader.load(env!("FIXTURE_LIVE_SLEEP")).expect("sleeper");
    let spinner = loader.load(env!("FIXTURE_LIVE_SPIN")).expect("spinner");
    assert!(loader.write(sleeper, c"OS_APP_SLEEP_US", 10_000u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let thread = current_thread();
    let flag = spinning(&loader, spinner);
    let handle = on_spin(flag, move || {
        kill_signal(thread, spinner, std::ptr::null_mut())
    });
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert_eq!(drops(&loader, spinner), 0);
    assert_eq!(loader.grant_is_zero(spinner), Some(true));
    assert!(loader.queue().is_empty());
    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(continuations(&loader, sleeper), 1);
}

#[test]
fn kill_parked_image_skips_stack_restore() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let parked = loader.load(env!("FIXTURE_PARKED_SLEEP")).expect("parked");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let spinning_id = loader.load(env!("FIXTURE_PARKED_SPIN")).expect("spinner");
    let release = loader
        .atomic_u32(spinning_id, c"OS_APP_RELEASE")
        .expect("release")
        .as_ptr() as usize;
    let thread = current_thread();
    let flag = spinning(&loader, spinning_id);
    let handle = on_spin(flag, move || {
        kill_signal(thread, parked, release as *mut AtomicU32);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert!(!loader.jumped());
    assert_eq!(loader.grant_is_zero(parked), Some(true));
    assert_eq!(polls(&loader, spinning_id), 1);
}

#[test]
fn kill_during_the_other_poll() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let parked = loader.load(env!("FIXTURE_DURING_SLEEP")).expect("parked");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    let spinning_id = loader.load(env!("FIXTURE_DURING_SPIN")).expect("spinner");
    let release = loader
        .atomic_u32(spinning_id, c"OS_APP_RELEASE")
        .expect("release")
        .as_ptr() as usize;
    let thread = current_thread();
    let flag = spinning(&loader, spinning_id);
    let handle = on_spin(flag, move || {
        kill_signal(thread, parked, release as *mut AtomicU32);
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert!(!loader.jumped());
    assert_eq!(loader.grant_is_zero(parked), Some(true));
    let report: AllocReport = loader.read(spinning_id, c"OS_APP_REPORT").expect("report");
    assert_ne!(report.addr, 0);
    assert!(loader.contains_addr(spinning_id, report.addr));
}

#[test]
fn stale_ctx_after_kill_does_not_free_into_the_new_image() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let old = loader.load(env!("FIXTURE_STALE_OLD")).expect("old");
    let saved: AppCtx = loader.context(old).expect("saved context");
    assert!(loader.kill(old));
    assert!(!loader.jumped());
    let new = loader.load(env!("FIXTURE_STALE_NEW")).expect("new");
    assert_eq!(new, old);
    assert_ne!(
        saved.generation,
        loader.context(new).expect("new context").generation
    );
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let report: AllocReport = loader.read(new, c"OS_APP_REPORT").expect("report");
    assert_ne!(report.addr, 0);
    let before = loader.grant_stats(new).expect("stats");
    let code = loader
        .with_current(new, |_| unsafe {
            let mut saved = saved;
            ((*saved.vtable).free)(&mut saved, report.addr as *mut u8)
        })
        .expect("context");
    assert_eq!(code, -1);
    assert_eq!(loader.grant_stats(new).expect("stats"), before);
    let payload = loader
        .with_current(new, |live| unsafe {
            ((*(*live).vtable).alloc)(live, 20, 1)
        })
        .expect("context");
    assert!(!payload.is_null());
}

#[test]
fn handler_does_not_call_app_poll() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let spinner = loader.load(env!("FIXTURE_HANDLER_SPIN")).expect("spinner");
    let thread = current_thread();
    let flag = spinning(&loader, spinner);
    let handle = on_spin(flag, move || timer_signal(thread, 1_000));
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert_eq!(loader.entry_calls(), 1);
    assert_eq!(polls(&loader, spinner), 1);
    assert!(loader.jumped());
}

#[test]
fn abandoned_image_is_not_polled_again() {
    let _guard = gate();
    reset_preempt();
    let mut loader = Loader::new();
    let spinner = loader.load(env!("FIXTURE_ABANDON_SPIN")).expect("spinner");
    let thread = current_thread();
    let flag = spinning(&loader, spinner);
    let handle = on_spin(flag, move || timer_signal(thread, 1_000));
    assert_eq!(loader.turn(), None);
    handle.join().expect("signal thread");
    assert!(loader.jumped());
    assert!(!loader.queue().contains(&spinner));
    let seen = polls(&loader, spinner);
    loader.timer_handler();
    assert_eq!(loader.turn(), None);
    assert_eq!(polls(&loader, spinner), seen);
    assert!(!loader.queue().contains(&spinner));
}
