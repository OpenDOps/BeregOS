//! Step 3 gates. Records and the handler only. Nothing is loaded with `dlopen`.

use bereg_abi::{AppCtx, PollStatus};
use bereg_kernel::Kernel;

fn ready(code: i32) -> bool {
    code == PollStatus::Ready as i32
}

fn pending(code: i32) -> bool {
    code == PollStatus::Pending as i32
}

#[test]
fn sleep_zero_does_not_arm() {
    let mut kernel = Kernel::new();
    let ctx = kernel.register();
    let before = kernel.now();
    assert!(ready(kernel.sleep(ctx, 0)));
    assert_eq!(kernel.deadline(0), None);
    assert!(kernel.queue().is_empty());
    assert_eq!(kernel.now(), before);
}

#[test]
fn second_sleep_call_does_not_move_the_deadline() {
    let mut kernel = Kernel::new();
    let ctx = kernel.register();
    assert!(pending(kernel.sleep(ctx, 10_000)));
    assert!(pending(kernel.sleep(ctx, 50_000)));
    assert_eq!(kernel.deadline(0), Some(10_000));
    kernel.advance(10_000);
    kernel.timer_handler();
    assert_eq!(kernel.queue(), &[0]);
}

#[test]
fn long_sleep_uses_a_wide_deadline() {
    let mut kernel = Kernel::new();
    let ctx = kernel.register();
    let now = kernel.now();
    assert!(pending(kernel.sleep(ctx, u32::MAX)));
    let expected = now.saturating_add(u64::from(u32::MAX));
    assert_eq!(kernel.deadline(0), Some(expected));
    kernel.advance(1_000_000);
    kernel.timer_handler();
    assert!(kernel.queue().is_empty());
    assert_eq!(kernel.deadline(0), Some(expected));
}

#[test]
fn clock_step_backwards_does_not_wake() {
    let mut kernel = Kernel::new();
    let ctx = kernel.register();
    kernel.set_now(5_000);
    assert!(pending(kernel.sleep(ctx, 10_000)));
    assert_eq!(kernel.deadline(0), Some(15_000));
    kernel.set_now(4_000);
    kernel.timer_handler();
    assert!(kernel.queue().is_empty());
    assert_eq!(kernel.deadline(0), Some(15_000));
}

#[test]
fn duplicate_handler_call_queues_once() {
    let mut kernel = Kernel::new();
    let ctx = kernel.register();
    assert!(pending(kernel.sleep(ctx, 10_000)));
    kernel.advance(10_000);
    kernel.timer_handler();
    kernel.timer_handler();
    assert_eq!(kernel.queue(), &[0]);
}

#[test]
fn queue_wakes_in_scan_order() {
    let mut kernel = Kernel::new();
    let first = kernel.register();
    let second = kernel.register();
    assert!(pending(kernel.sleep(first, 10_000)));
    assert!(pending(kernel.sleep(second, 10_000)));
    kernel.advance(10_000);
    kernel.timer_handler();
    assert_eq!(kernel.queue(), &[0, 1]);
}

#[test]
fn forged_ctx_does_not_arm() {
    let mut kernel = Kernel::new();
    let real = kernel.register();
    assert!(pending(kernel.sleep(real, 10_000)));
    let armed = kernel.deadline(0);
    let mut forged = AppCtx {
        id: 0,
        generation: 0,
        vtable: core::ptr::null(),
        future: core::ptr::null_mut(),
    };
    assert_eq!(kernel.sleep(&mut forged, 50_000), -1);
    assert_eq!(kernel.deadline(0), armed);
    assert!(kernel.queue().is_empty());
}
