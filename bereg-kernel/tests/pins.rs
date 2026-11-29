//! Substep 5.2 vtable gates. ABI 4, a filled pin list, and a `pins` pointer outside the image.

use bereg_abi::PollStatus;
use bereg_kernel::{LoadError, Loader};

#[test]
fn abi_3_is_not_polled() {
    let mut loader = Loader::new();
    let good = loader.load(env!("FIXTURE_GOOD")).expect("valid image");
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert_eq!(
        loader.load(env!("FIXTURE_ABI_THREE")),
        Err(LoadError::WrongAbi)
    );
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
    assert_eq!(loader.grant_new_calls(), calls);
    assert_eq!(loader.grant_stats(good).expect("grant").stack_bytes, 1024);
    assert_eq!(loader.polls(good), Some(0));
}

#[test]
fn empty_list_fills_the_pin_entries() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_PIN_EMPTY")).expect("image");
    let table = loader.vtable(id).expect("vtable");
    assert!(table.pin_leased.is_some());
    assert!(table.pin_set_level.is_some());
    assert!(table.pin_listen.is_some());
    assert!(table.pin_level.is_some());
    assert!(table.pin_remove.is_some());
    assert!(table.pin_set_period.is_some());
    assert!(table.pin_set_pulse.is_some());
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(id), Some(1));
    for name in [
        c"OS_APP_PIN_LEASED",
        c"OS_APP_PIN_SET_LEVEL",
        c"OS_APP_PIN_LISTEN",
        c"OS_APP_PIN_LEVEL",
        c"OS_APP_PIN_REMOVE",
        c"OS_APP_PIN_SET_PERIOD",
        c"OS_APP_PIN_SET_PULSE",
    ] {
        assert_eq!(loader.read::<i32>(id, name), Some(-1), "{name:?} is Unavailable");
    }
}

#[test]
fn pins_outside_the_image_are_refused() {
    let mut loader = Loader::new();
    let inside = loader.load(env!("FIXTURE_PIN_INSIDE")).expect("pins inside");
    let table = loader.vtable(inside).expect("vtable");
    assert!(table.pin_leased.is_some());
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert_eq!(
        loader.load(env!("FIXTURE_PIN_OUTSIDE")),
        Err(LoadError::Pins)
    );
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
    assert_eq!(loader.grant_new_calls(), calls);
    assert_eq!(loader.grant_stats(inside).expect("grant").stack_bytes, 1024);
    assert_eq!(loader.polls(inside), Some(0));
}

#[test]
fn bad_mode_is_not_polled() {
    let mut loader = Loader::new();
    let good = loader.load(env!("FIXTURE_PIN_INSIDE")).expect("pins inside");
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert_eq!(
        loader.load(env!("FIXTURE_PIN_MODE_ZERO")),
        Err(LoadError::Pins)
    );
    assert_eq!(
        loader.load(env!("FIXTURE_PIN_MODE_UNKNOWN")),
        Err(LoadError::Pins)
    );
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
    assert_eq!(loader.grant_new_calls(), calls);
    assert_eq!(loader.grant_stats(good).expect("grant").stack_bytes, 1024);
    assert_eq!(loader.polls(good), Some(0));
}

#[test]
fn mode_mask_is_polled() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_PIN_MODE_OR")).expect("pwm or gpio");
    let table = loader.vtable(id).expect("vtable");
    assert!(table.pin_leased.is_some());
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
}
