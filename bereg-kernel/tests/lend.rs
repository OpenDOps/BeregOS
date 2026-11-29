//! Steps 6–8. The transport window is lent by pointer. No packet is checked out.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;

use bereg_abi::PollStatus;
use bereg_kernel::{
    current_thread, kill_signal, lock_signal_gate, preempt_acks, reset_preempt, timer_signal,
    timer_signal_lend, LendView, LoadError, Loader,
};

/// The lend fixtures are three copies of one crate. Tests in this file take the lock.
static FIXTURE: Mutex<()> = Mutex::new(());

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

fn word64(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u64 {
    unsafe {
        loader
            .atomic_u64(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(Ordering::Relaxed)
    }
}

fn code(loader: &Loader, id: u32) -> i32 {
    word(loader, id, c"OS_APP_CODE") as i32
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

/// Park B on `accept_lend` so a later lend can push it.
fn park_callee(loader: &mut Loader) -> u32 {
    let b = loader.load(env!("FIXTURE_LEND_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 3u32));
    assert!(loader.write(b, c"OS_APP_ASK", 16u32));
    assert!(loader.write(b, c"OS_APP_SPIN", 0u32));
    assert!(loader.write(b, c"OS_APP_GO", 0u32));
    assert!(loader.write(b, c"OS_APP_SPINNING", 0u32));
    assert!(loader.write(b, c"OS_APP_SKIP", 0u32));
    assert!(loader.write(b, c"OS_APP_PROBE", 0u32));
    assert!(loader.write(b, c"OS_APP_AGAIN", 0u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 3u32));
    b
}

fn load_owner(loader: &mut Loader, dest: u32, ask: u32) -> u32 {
    let a = loader.load(env!("FIXTURE_LEND_A")).expect("A");
    assert!(loader.write(a, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(a, c"OS_APP_ROLE", 1u32));
    assert!(loader.write(a, c"OS_APP_DEST", dest));
    assert!(loader.write(a, c"OS_APP_ASK", ask));
    assert!(loader.write(a, c"OS_APP_CODE", 0i32));
    assert!(loader.write(a, c"OS_APP_RX", 0u32));
    a
}

fn spinning(loader: &Loader, id: u32) -> *const AtomicU32 {
    loader
        .atomic_u32(id, c"OS_APP_SPINNING")
        .expect("spin")
        .as_ptr()
}

/// Last byte of the window A published before the lend.
fn window_last(loader: &Loader, id: u32) -> u8 {
    let addr = word64(loader, id, c"OS_APP_ADDR");
    assert_ne!(addr, 0);
    unsafe { *((addr as *const u8).add(15)) }
}

/// Park B inside `accept_lend`, holding the box role for the next poll.
fn park_box(loader: &mut Loader) -> u32 {
    let b = loader.load(env!("FIXTURE_LEND_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 7u32));
    assert!(loader.write(b, c"OS_APP_ASK", 16u32));
    assert!(loader.write(b, c"OS_APP_GO", 0u32));
    assert!(loader.write(b, c"OS_APP_SPINNING", 0u32));
    assert!(loader.write(b, c"OS_APP_SKIP", 0u32));
    assert!(loader.write(b, c"OS_APP_DROPS", 0u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 7u32));
    b
}

fn load_box_owner(loader: &mut Loader, dest: u32) -> u32 {
    let a = loader.load(env!("FIXTURE_LEND_A")).expect("A");
    assert!(loader.write(a, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(a, c"OS_APP_ROLE", 6u32));
    assert!(loader.write(a, c"OS_APP_DEST", dest));
    assert!(loader.write(a, c"OS_APP_ASK", 16u32));
    assert!(loader.write(a, c"OS_APP_RX", 0u32));
    assert!(loader.write(a, c"OS_APP_DROPS", 0u32));
    a
}

fn load_sleeper(loader: &mut Loader) -> u32 {
    let c = loader.load(env!("FIXTURE_LEND_C")).expect("C");
    assert!(loader.write(c, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(c, c"OS_APP_ROLE", 2u32));
    c
}

#[test]
fn abi_2_is_not_polled() {
    let mut loader = Loader::new();
    let good = loader.load(env!("FIXTURE_GOOD")).expect("valid image");
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert_eq!(
        loader.load(env!("FIXTURE_ABI_TWO")),
        Err(LoadError::WrongAbi)
    );
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
    assert_eq!(loader.grant_new_calls(), calls);
    assert_eq!(loader.grant_stats(good).expect("grant").stack_bytes, 1024);
    assert_eq!(loader.polls(good), Some(0));
}

#[test]
fn window_that_does_not_fit_is_not_loaded() {
    let mut loader = Loader::new();
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert_eq!(
        loader.load(env!("FIXTURE_WINDOW_FIT")),
        Err(LoadError::BadSplit)
    );
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
    assert_eq!(loader.grant_new_calls(), calls + 1);
    assert_eq!(loader.turn(), None);
}

#[test]
fn lend_longer_than_len_is_refused() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    let a = load_owner(&mut loader, b, 17);
    loader.paint_canary(a, 0xC5).expect("canary");
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(code(&loader, a), -1);
    assert_eq!(loader.canary(a), Some(0xC5));
    assert_eq!(loader.polls(b), Some(0));
    assert_eq!(loader.packet_free_count(), 8);
    assert!(loader.queue().is_empty() || !loader.queue().contains(&b));
}

#[test]
fn lend_returns_nothing_without_a_lend() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_LEND_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 0u32));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(code(&loader, b), -1);
    assert_eq!(word64(&loader, b, c"OS_APP_ADDR"), 0);
    assert_eq!(word(&loader, b, c"OS_APP_LEN"), 0);
    assert_eq!(loader.deadline(b), None);
    assert_eq!(loader.packet_free_count(), 8);
}

#[test]
fn pointer_call_is_the_same_span() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    let slab = loader.grant_stats(b).expect("B").slab_used_bytes;
    let a = load_owner(&mut loader, b, 16);
    loader.paint_canary(a, 0xC5).expect("canary");
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    let window = word64(&loader, a, c"OS_APP_ADDR");
    let received = word64(&loader, b, c"OS_APP_ADDR");
    assert_ne!(window, 0);
    assert_eq!(window, received);
    assert_eq!(word(&loader, a, c"OS_APP_RX"), 0x5A);
    assert_eq!(loader.canary(a), Some(0xC5));
    assert_eq!(loader.packet_free_count(), 8);
    assert!(loader.grant_stats(b).expect("B").slab_used_bytes <= slab);
}

#[test]
fn pointer_call_runs_b_before_the_queue() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    let a = load_owner(&mut loader, b, 16);
    let c = load_sleeper(&mut loader);
    assert_eq!(loader.queue(), &[a, c]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(loader.queue(), &[c]);
}

#[test]
fn lent_bytes_is_the_owners() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    let slab = loader.grant_stats(b).expect("B").slab_used_bytes;
    assert!(loader.write(b, c"OS_APP_SPIN", 1u32));
    assert!(loader.write(b, c"OS_APP_ASK", 16u32));
    let a = load_owner(&mut loader, b, 16);
    let reserved = loader.device_memory().reserved_bytes;
    let thread = current_thread();
    let spinning = loader
        .atomic_u32(b, c"OS_APP_SPINNING")
        .expect("spinning")
        .as_ptr();
    let go = loader.atomic_u32(b, c"OS_APP_GO").expect("go").as_ptr() as usize;
    let handle = on_spin(spinning, move || {
        let view = LendView {
            owner_window: AtomicU32::new(0),
            owner_lent: AtomicU32::new(0),
            callee_lent: AtomicU32::new(0),
            callee_slab: AtomicU32::new(0),
            reserved: AtomicU32::new(0),
        };
        timer_signal_lend(thread, &view as *const LendView as *mut LendView);
        wait_until(|| preempt_acks() >= 1);
        assert_eq!(view.owner_window.load(Ordering::Acquire), 16);
        assert_eq!(view.owner_lent.load(Ordering::Acquire), 16);
        assert_eq!(view.callee_lent.load(Ordering::Acquire), 0);
        assert_eq!(view.callee_slab.load(Ordering::Acquire), slab);
        assert_eq!(view.reserved.load(Ordering::Acquire), reserved);
        unsafe { (*(go as *mut AtomicU32)).store(1, Ordering::Release) };
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(word(&loader, a, c"OS_APP_RX"), 0x5A);
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
}

#[test]
fn missing_completion_parks_the_owner() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    assert!(loader.write(b, c"OS_APP_SKIP", 1u32));
    let a = load_owner(&mut loader, b, 16);
    assert!(loader.set_stuck_budget_us(a, 5_000));
    let c = load_sleeper(&mut loader);
    assert_eq!(loader.queue(), &[a, c]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert!(!loader.queue().contains(&a));
    assert_eq!(loader.queue(), &[c]);
    assert!(loader.deadline(a).is_none());
    assert!(loader.poll_budget().is_none());
    assert_eq!(loader.packet_free_count(), 8);
    let window = word64(&loader, a, c"OS_APP_ADDR");
    assert_ne!(window, 0);
    let bytes = unsafe { core::slice::from_raw_parts(window as *const u8, 16) };
    assert_eq!(bytes[0], 0x11);
    assert_eq!(bytes[15], 0);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[c]);
    assert_eq!(loader.polls(c), Some(1));
}

#[test]
fn lend_to_a_caller_is_not_pushed() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = loader.load(env!("FIXTURE_LEND_B")).expect("B");
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 5u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(b, c"OS_APP_ROLE", 5u32));

    let a = loader.load(env!("FIXTURE_LEND_A")).expect("A");
    assert!(loader.write(a, c"OS_APP_POLLS", 0u32));
    assert!(loader.write(a, c"OS_APP_ROLE", 4u32));
    let c = load_sleeper(&mut loader);
    assert_eq!(loader.queue(), &[a, c]);

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(loader.polls(a), Some(2));
    assert_eq!(loader.polls(b), Some(1));
    assert_eq!(loader.polls(c), Some(0));
    assert!(!loader.queue().contains(&a));
    assert!(!loader.queue().contains(&b));
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.grant_stats(a).expect("A").lent_bytes, 0);
    assert_eq!(loader.grant_stats(b).expect("B").lent_bytes, 0);
    assert_eq!(word(&loader, b, c"OS_APP_RX"), u32::from_le_bytes(*b"ping"));
}

#[test]
fn pointer_drops_when_the_poll_returns() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    assert!(loader.write(b, c"OS_APP_AGAIN", 1u32));
    let a = load_owner(&mut loader, b, 16);

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(word(&loader, a, c"OS_APP_RX"), 0x5A);
    assert_eq!(loader.grant_stats(a).expect("A").lent_bytes, 0);
    assert_eq!(loader.grant_stats(b).expect("B").lent_bytes, 0);
    assert!(loader.queue().is_empty());

    loader.advance(1);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[b]);
    assert!(loader.write(b, c"OS_APP_POLLS", 0u32));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.poll_order(), &[b]);
    assert_eq!(code(&loader, b), -1);
    assert_eq!(word64(&loader, b, c"OS_APP_ADDR"), 0);
    assert_eq!(word(&loader, b, c"OS_APP_LEN"), 0);
    assert_eq!(loader.grant_stats(a).expect("A").lent_bytes, 0);
}

#[test]
fn callee_len_above_the_span_is_refused() {
    let _guard = lock();
    let mut loader = Loader::new();
    let b = park_callee(&mut loader);
    assert!(loader.write(b, c"OS_APP_PROBE", 17u32));
    let a = load_owner(&mut loader, b, 16);
    loader.paint_canary(a, 0xC5).expect("canary");

    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(code(&loader, b), -1);
    assert_eq!(word64(&loader, b, c"OS_APP_ADDR"), 1);
    assert_eq!(word(&loader, b, c"OS_APP_LEN"), 0x1111);
    assert_eq!(loader.canary(a), Some(0xC5));
    assert_eq!(word(&loader, a, c"OS_APP_RX"), 0x5A);
}

#[test]
fn blown_deadline_reclaims_both() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_box(&mut loader);
    let a = load_box_owner(&mut loader, b);
    let c = load_sleeper(&mut loader);
    assert!(loader.set_stuck_budget_us(a, 5_000));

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
    assert_eq!(window_last(&loader, a), 0);
    assert_eq!(loader.polls(a), Some(1));
    assert_eq!(loader.queue(), &[c]);
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.polls(c), Some(1));
    assert_eq!(loader.polls(a), Some(1));
}

#[test]
fn driver_kill_leaves_the_window() {
    let _guard = lock();
    let _signal = lock_signal_gate();
    reset_preempt();
    let mut loader = Loader::new();
    let b = park_box(&mut loader);
    let a = load_box_owner(&mut loader, b);
    let c = load_sleeper(&mut loader);
    assert!(loader.set_stuck_budget_us(a, 5_000));

    let thread = current_thread();
    let flag = spinning(&loader, b);
    let handle = on_spin(flag, move || {
        kill_signal(thread, b, std::ptr::null_mut());
    });
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    handle.join().expect("signal thread");
    assert_eq!(loader.poll_order(), &[a, b, a]);
    assert_eq!(word(&loader, b, c"OS_APP_DROPS"), 0);
    assert_eq!(loader.grant_is_zero(b), Some(true));
    assert_eq!(loader.grant_is_zero(a), Some(false));
    assert_eq!(window_last(&loader, a), 0x5A);
    assert_eq!(word(&loader, a, c"OS_APP_RX"), 0x5A);
    assert_eq!(loader.polls(c), Some(0));
    assert_eq!(loader.queue(), &[c]);
}
