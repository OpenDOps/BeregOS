//! Step 4 gates. Real cdylibs, loaded through [`bereg_kernel::Loader`].
//! The entry is stored and not called.

use bereg_kernel::Loader;

fn fresh() -> Loader {
    Loader::new()
}

fn unchanged(loader: &Loader, reserved: u32, calls: u32) {
    assert_eq!(loader.device_memory().reserved_bytes, reserved);
    assert_eq!(loader.grant_new_calls(), calls);
}

#[test]
fn good_header_reserves_the_grant() {
    let mut loader = fresh();
    let id = loader.load(env!("FIXTURE_GOOD")).expect("valid image");
    assert_eq!(loader.device_memory().reserved_bytes, 4096);
    let stats = loader.grant_stats(id).expect("grant");
    assert_eq!(stats.stack_bytes, 1024);
    assert_eq!(stats.slab_bytes, 2048);
    assert!(loader.entry_stored(id));
    assert_eq!(loader.polls(id), Some(0));
    assert_eq!(loader.grant_new_calls(), 1);
}

#[test]
fn wrong_abi_is_not_polled() {
    let mut loader = fresh();
    let good = loader.load(env!("FIXTURE_GOOD")).expect("valid image");
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert!(loader.load(env!("FIXTURE_WRONG_ABI")).is_err());
    unchanged(&loader, reserved, calls);
    assert_eq!(loader.grant_stats(good).expect("grant").stack_bytes, 1024);
    assert_eq!(loader.polls(good), Some(0));
}

#[test]
fn bad_magic_is_not_polled() {
    let mut loader = fresh();
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert!(loader.load(env!("FIXTURE_BAD_MAGIC")).is_err());
    unchanged(&loader, reserved, calls);
}

#[test]
fn missing_header_is_not_polled() {
    let mut loader = fresh();
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert!(loader.load(env!("FIXTURE_MISSING_HEADER")).is_err());
    unchanged(&loader, reserved, calls);
}

#[test]
fn oversize_grant_is_not_loaded() {
    let mut loader = fresh();
    let good = loader.load(env!("FIXTURE_GOOD")).expect("valid image");
    let reserved = loader.device_memory().reserved_bytes;
    let calls = loader.grant_new_calls();
    assert!(loader.load(env!("FIXTURE_OVERSIZE")).is_err());
    unchanged(&loader, reserved, calls);
    assert_eq!(reserved, 4096);
    assert_eq!(loader.grant_stats(good).expect("grant").region_bytes, 4096);
}
