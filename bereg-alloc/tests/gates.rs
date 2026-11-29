//! Step 1 gates from docs/implementation-plan.md.

use core::mem;
use core::sync::atomic::{AtomicUsize, Ordering};
use bereg_alloc::{AllocError, Grant, RamPool};

const ALIGN_TEST: usize = 8;

struct Loud(*const AtomicUsize);

impl Drop for Loud {
    fn drop(&mut self) {
        unsafe { (*self.0).fetch_add(1, Ordering::SeqCst) };
    }
}

fn region(bytes: usize) -> &'static mut [u8] {
    // Align 8. A `u8` allocation is only required to be align 1, and Miri
    // hands those out. `Grant::new` then spends the prefix on alignment and
    // the stack tests no longer match the sizes they asked for.
    let layout = std::alloc::Layout::from_size_align(bytes, ALIGN_TEST).unwrap();
    let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
    assert!(!ptr.is_null());
    unsafe { std::slice::from_raw_parts_mut(ptr, bytes) }
}

fn grant(slab: usize, tail: usize) -> Grant {
    Grant::new(region(slab + tail), slab, 0, 0).unwrap()
}

#[test]
fn slab_rounds_up_to_class() {
    let grant = grant(256, 32);
    let small = grant.alloc_slice(20).unwrap();
    assert_eq!(small.len(), 20);
    assert_eq!(small.capacity(), 32);
    assert_eq!(small.as_bytes().len(), 20);

    let medium = grant.alloc_slice(40).unwrap();
    assert_eq!(medium.len(), 40);
    assert_eq!(medium.capacity(), 64);
    assert_eq!(medium.as_bytes().len(), 40);
}

#[test]
fn drop_returns_the_same_block() {
    let grant = grant(256, 32);
    let first = grant.alloc_slice(20).unwrap();
    let address = first.as_bytes().as_ptr() as usize;
    drop(first);
    let second = grant.alloc_slice(20).unwrap();
    assert_eq!(second.as_bytes().as_ptr() as usize, address);
}

#[test]
fn grant_is_isolated() {
    let grant_a = grant(160, 32);
    let grant_b = grant(160, 32);
    let mut held_boxes = Vec::new();
    let mut held = Vec::new();
    loop {
        match grant_a.alloc_slice(20) {
            Ok(block) => {
                held.push(block.as_bytes().as_ptr() as usize);
                held_boxes.push(block);
            }
            Err(AllocError::Exhausted) => break,
            Err(other) => panic!("unexpected {other:?}"),
        }
    }
    assert!(!held.is_empty());
    let from_b = grant_b.alloc_slice(20).unwrap();
    let address_b = from_b.as_bytes().as_ptr() as usize;
    assert!(!held.contains(&address_b));

    drop(from_b);
    held_boxes.pop();
    let from_b = grant_b.alloc_slice(20).unwrap();
    assert!(!held.contains(&(from_b.as_bytes().as_ptr() as usize)));
}

#[test]
fn full_grant_is_an_error() {
    // One block of every class: strides 40 + 72 + 136 + 264 + 1512 = 2024.
    let grant = grant(2048, 32);
    let class_32 = grant.alloc_slice(32).unwrap();
    let class_64 = grant.alloc_slice(64).unwrap();
    let class_128 = grant.alloc_slice(128).unwrap();
    let mut class_256 = grant.alloc_slice(256).unwrap();
    let class_1500 = grant.alloc_slice(1500).unwrap();
    assert_eq!(class_32.capacity(), 32);
    assert_eq!(class_64.capacity(), 64);
    assert_eq!(class_128.capacity(), 128);
    assert_eq!(class_256.capacity(), 256);
    assert_eq!(class_1500.capacity(), 1500);
    class_256.as_bytes_mut()[0] = 0x5A;

    for len in [1_usize, 64, 128, 256, 1500] {
        assert!(
            matches!(grant.alloc_slice(len), Err(AllocError::Exhausted)),
            "class for {len} still allocated"
        );
    }

    let freed = class_64.as_bytes().as_ptr() as usize;
    drop(class_64);
    let again = grant.alloc_slice(64).unwrap();
    assert_eq!(again.as_bytes().as_ptr() as usize, freed);
    assert_eq!(again.capacity(), 64);
    for len in [1_usize, 128, 256, 1500] {
        assert!(
            matches!(grant.alloc_slice(len), Err(AllocError::Exhausted)),
            "dropping class 64 freed class for {len}"
        );
    }
    assert_eq!(class_256.as_bytes()[0], 0x5A);
    assert_eq!(class_32.len(), 32);
}

#[test]
fn scope_reset_reclaims_without_individual_free() {
    let grant = grant(64, 128);
    let mut scope = grant.scope().unwrap();
    let first = scope.alloc_slice(8).unwrap();
    let start = first.get().unwrap().as_ptr() as usize;
    let _second = scope.alloc_slice(8).unwrap();
    let _third = scope.alloc_slice(8).unwrap();
    mem::forget(first);
    mem::forget(_second);
    mem::forget(_third);

    scope.reset();
    let again = scope.alloc_slice(8).unwrap();
    assert_eq!(again.get().unwrap().as_ptr() as usize, start);
    let later = scope.alloc_slice(8).unwrap();
    let later_at = later.get().unwrap().as_ptr() as usize;
    assert!(later_at >= start + 8);
    assert_ne!(later_at, start);
}

#[test]
fn grantbox_is_not_copy() {
    trait Ambiguous<A> {
        fn probe() {}
    }
    impl<T: ?Sized> Ambiguous<()> for T {}
    impl<T: Copy> Ambiguous<u8> for T {}

    // Resolves only when `GrantBox<u32>` is not `Copy`. A `Copy` impl makes
    // the two `Ambiguous` impls overlap and this test fails to compile.
    let _ = <bereg_alloc::GrantBox<u32> as Ambiguous<_>>::probe;
}

#[test]
fn alloc_slice_is_zeroed_including_reused_blocks() {
    let grant = grant(128, 16);
    let mut first = grant.alloc_slice(8).unwrap();
    first.as_bytes_mut().fill(0xFF);
    drop(first);
    let second = grant.alloc_slice(8).unwrap();
    assert!(second.as_bytes().iter().all(|byte| *byte == 0));
}

#[test]
fn typed_value_round_trips_and_rejects_a_bad_layout() {
    let grant = grant(128, 16);
    let boxed = grant.alloc(42_u64).unwrap();
    assert_eq!(*boxed.get(), 42);

    #[allow(dead_code)]
    #[repr(align(16))]
    struct OverAligned(u128);

    assert!(matches!(
        grant.alloc(OverAligned(1)),
        Err(AllocError::BadLayout)
    ));
    assert!(matches!(grant.alloc_slice(1501), Err(AllocError::TooBig)));
}

#[test]
fn bad_split_rejects_a_slab_larger_than_the_region() {
    let memory = region(80);
    let Err((err, returned)) = Grant::new(memory, 200, 0, 0) else {
        panic!("a slab larger than the region was accepted");
    };
    assert_eq!(err, AllocError::BadSplit);
    assert_eq!(returned.len(), 80);
    let grant = Grant::new(returned, 48, 0, 0).unwrap();
    assert!(grant.alloc_slice(1).is_ok());
}

#[test]
fn scope_drop_resets_and_does_not_carve_the_slab() {
    let raw = region(48 + 64 + 8);
    let addr = raw.as_ptr() as usize;
    let skip = (ALIGN_TEST - (addr % ALIGN_TEST)) % ALIGN_TEST;
    let aligned: &'static mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(raw.as_mut_ptr().add(skip), 48 + 64) };
    let slab_end = aligned.as_ptr() as usize + 48;
    let grant = Grant::new(aligned, 48, 0, 0).unwrap();
    let start = {
        let scope = grant.scope().unwrap();
        let buf = scope.alloc_slice(8).unwrap();
        let start = buf.get().unwrap().as_ptr() as usize;
        mem::forget(buf);
        start
    };
    let scope = grant.scope().unwrap();
    let again = scope.alloc_slice(8).unwrap();
    assert_eq!(again.get().unwrap().as_ptr() as usize, start);

    let mut held = Vec::new();
    loop {
        match grant.alloc_slice(1) {
            Ok(block) => held.push(block),
            Err(AllocError::Exhausted) => break,
            Err(other) => panic!("unexpected {other:?}"),
        }
    }
    let tail = scope.alloc_slice(8).unwrap();
    let tail_at = tail.get().unwrap().as_ptr() as usize;
    assert!(tail_at >= slab_end);
}

#[test]
fn second_scope_is_refused_until_the_first_drops() {
    let grant = grant(64, 128);
    let first = grant.scope().unwrap();
    assert!(matches!(grant.scope(), Err(AllocError::ScopeOpen)));
    let buf = first.alloc_slice(8).unwrap();
    let start = buf.get().unwrap().as_ptr() as usize;
    drop(buf);
    drop(first);

    let second = grant.scope().unwrap();
    let again = second.alloc_slice(8).unwrap();
    assert_eq!(again.get().unwrap().as_ptr() as usize, start);
}

#[test]
fn forgotten_scope_stays_open() {
    let memory = region(128);
    let grant = Grant::new(memory, 64, 0, 0).unwrap();
    let scope = grant.scope().unwrap();
    mem::forget(scope);
    assert!(matches!(grant.scope(), Err(AllocError::ScopeOpen)));
    let Err(grant) = grant.into_region() else {
        panic!("into_region returned a region with a forgotten scope");
    };
    let memory = unsafe { grant.reclaim() };
    assert_eq!(memory.len(), 128);
    assert!(memory.iter().all(|byte| *byte == 0));
}

#[test]
fn scope_reset_does_not_drop_a_forgotten_value() {
    let grant = grant(64, 64);
    let drops = AtomicUsize::new(0);
    let mut scope = grant.scope().unwrap();
    {
        let value = scope.alloc(Loud(&drops)).unwrap();
        drop(value);
    }
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    let value = scope.alloc(Loud(&drops)).unwrap();
    mem::forget(value);
    scope.reset();
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn into_region_returns_the_original_slice() {
    let memory = region(128);
    let ptr = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 64, 0, 0).unwrap();
    drop(grant.alloc_slice(4).unwrap());
    let Ok(memory) = grant.into_region() else {
        panic!("into_region refused an empty grant");
    };
    assert_eq!(memory.as_ptr() as usize, ptr);
    assert_eq!(memory.len(), 128);
}

#[test]
fn into_region_keeps_the_alignment_prefix() {
    let raw = region(64);
    let base = raw.as_mut_ptr();
    let shifted = unsafe { base.add(1) };
    let mis: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(shifted, 63) };
    let grant = Grant::new(mis, 32, 0, 0).unwrap();
    let Ok(back) = grant.into_region() else {
        panic!("into_region refused an empty grant");
    };
    assert_eq!(back.as_ptr(), shifted);
    assert_eq!(back.len(), 63);
}

#[test]
fn into_region_refuses_a_forgotten_box() {
    let grant = grant(64, 32);
    let boxed = grant.alloc_slice(4).unwrap();
    mem::forget(boxed);
    let Err(grant) = grant.into_region() else {
        panic!("into_region freed a grant that still had a box");
    };
    let _ = unsafe { grant.reclaim() };
}

#[test]
fn kill_reclaims_a_live_grant() {
    let memory = region(128);
    memory.fill(0xAA);
    let ptr = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 64, 0, 0).unwrap();

    let other = grant_filled();
    let kept = other.alloc(0x5A5A_u16).unwrap();

    let drops = AtomicUsize::new(0);
    let boxed = grant.alloc(Loud(&drops)).unwrap();
    mem::forget(boxed);

    let memory = unsafe { grant.reclaim() };
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert_eq!(memory.as_ptr() as usize, ptr);
    assert_eq!(memory.len(), 128);
    assert!(memory.iter().all(|byte| *byte == 0));
    assert_eq!(*kept.get(), 0x5A5A);

    let grant = Grant::new(memory, 64, 0, 0).unwrap();
    let again = grant.alloc_slice(8).unwrap();
    assert!(again.as_bytes().iter().all(|byte| *byte == 0));
}

fn grant_filled() -> Grant {
    grant(64, 32)
}

#[test]
fn new_clears_the_tail_and_the_first_block() {
    let raw = region(128 + 8);
    let addr = raw.as_ptr() as usize;
    let skip = (ALIGN_TEST - (addr % ALIGN_TEST)) % ALIGN_TEST;
    let memory: &'static mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(raw.as_mut_ptr().add(skip), 128) };
    memory.fill(0xAA);
    let grant = Grant::new(memory, 64, 0, 0).unwrap();
    drop(grant.alloc(1_u8).unwrap());
    let Ok(memory) = grant.into_region() else {
        panic!("into_region refused an empty grant");
    };
    // [header 8 | payload 32 | unused slab 24 | tail 64]
    // Drop stores a null freelist pointer in the first 8 payload bytes.
    assert!(memory[16..40].iter().all(|byte| *byte == 0));
    assert!(memory[40..64].iter().all(|byte| *byte == 0xAA));
    assert!(memory[64..].iter().all(|byte| *byte == 0));
}

#[test]
fn reset_clears_the_used_tail() {
    let memory = region(128);
    memory.fill(0xAA);
    let grant = Grant::new(memory, 64, 0, 0).unwrap();
    let mut scope = grant.scope().unwrap();
    let mut scratch = scope.alloc_slice(4).unwrap();
    scratch.get_mut().unwrap().fill(0xBB);
    mem::forget(scratch);
    scope.reset();
    drop(scope);
    let Ok(memory) = grant.into_region() else {
        panic!("into_region refused an empty grant");
    };
    assert!(memory.iter().all(|byte| *byte != 0xBB));
}

#[test]
fn empty_scope_slice_does_not_claim_the_tail() {
    let grant = grant(64, 64);
    let scope = grant.scope().unwrap();
    let first = scope.alloc_slice(8).unwrap();
    let start = first.get().unwrap().as_ptr() as usize;
    let empty_a = scope.alloc_slice(0).unwrap();
    let empty_b = scope.alloc_slice(0).unwrap();
    let second = scope.alloc_slice(8).unwrap();
    assert_eq!(empty_a.get().unwrap().len(), 0);
    assert_eq!(empty_b.get().unwrap().len(), 0);
    assert_ne!(empty_a.get().unwrap().as_ptr() as usize, start);
    assert_ne!(empty_b.get().unwrap().as_ptr() as usize, start + 8);
    assert_eq!(second.get().unwrap().as_ptr() as usize, start + 8);
}

#[test]
fn stats_count_one_grant() {
    let grant = grant(80, 16);
    let fresh = grant.stats();
    assert_eq!(fresh.slab_used_bytes, 0);
    assert_eq!(fresh.uncarved_bytes, 80);
    assert_eq!(fresh.freelist_blocks, [0; 5]);
    assert_eq!(fresh.stack_bytes, 0);

    let boxed = grant.alloc_slice(20).unwrap();
    let used = grant.stats();
    assert_eq!(used.used_blocks[0], 1);
    assert_eq!(used.slab_used_bytes, 40);
    assert_eq!(used.freelist_blocks[0], 0);
    assert_eq!(used.uncarved_bytes, 40);
    assert_eq!(used.slab_free_bytes, 40);

    drop(boxed);
    let freed = grant.stats();
    assert_eq!(freed.slab_used_bytes, 0);
    assert_eq!(freed.used_blocks[0], 0);
    assert_eq!(freed.freelist_blocks[0], 1);
    assert_eq!(freed.uncarved_bytes, 40);
    assert_eq!(freed.slab_free_bytes, 80);
}

#[test]
fn stats_do_not_cross() {
    let full = grant(40, 8);
    let other = grant(64, 16);
    let other_before = other.stats();

    let held = full.alloc_slice(1).unwrap();
    assert!(matches!(full.alloc_slice(1), Err(AllocError::Exhausted)));
    assert_eq!(full.stats().slab_free_bytes, 0);
    drop(held);
    assert_eq!(other.stats(), other_before);
}

#[test]
fn scope_used_tracks_the_bump() {
    let grant = grant(64, 64);
    let before = grant.stats();
    let mut scope = grant.scope().unwrap();
    let a = scope.alloc(1_u8).unwrap();
    let b = scope.alloc(1_u8).unwrap();
    let c = scope.alloc(1_u8).unwrap();
    let mid = grant.stats();
    assert_eq!(mid.scope_used_bytes, 24);
    assert!(mid.scope_used_bytes > before.scope_used_bytes);
    assert_eq!(mid.slab_used_bytes, before.slab_used_bytes);
    assert_eq!(mid.uncarved_bytes, before.uncarved_bytes);
    drop(a);
    drop(b);
    drop(c);
    scope.reset();
    assert_eq!(grant.stats().scope_used_bytes, 0);
    assert_eq!(grant.stats().slab_used_bytes, before.slab_used_bytes);
}

#[test]
fn device_memory_is_totals_only() {
    let mut pool = RamPool::new(256, 128);
    pool.reserve(64).unwrap();
    pool.reserve(32).unwrap();
    let memory = pool.device_memory();
    assert_eq!(memory.ram_bytes, 256);
    assert_eq!(memory.reserved_bytes, 96);
    assert_eq!(memory.unreserved_bytes, 160);
    assert_eq!(memory.packet_bytes, 0);
    assert_eq!(memory.packet_used_bytes, 0);
    assert_eq!(memory.packet_free_bytes, 0);

    let grant = Grant::new(region(64), 40, 0, 0).unwrap();
    drop(grant.alloc(1_u8).unwrap());
    assert_eq!(pool.device_memory().reserved_bytes, 96);
}

#[test]
fn image_memory_reads_one_grant() {
    let pool = RamPool::new(256, 128);
    let grant = Grant::new(region(64), 40, 0, 0).unwrap();
    let empty = RamPool::image_memory(&grant);
    assert_eq!(empty.grant_bytes, 64);
    assert_eq!(empty.slab_used_bytes, 0);
    assert_eq!(empty.scope_used_bytes, 0);
    let _held = grant.alloc(1_u8).unwrap();
    assert_eq!(RamPool::image_memory(&grant).slab_used_bytes, 40);
    assert_eq!(pool.device_memory().reserved_bytes, 0);
}

#[test]
fn oversize_grant_is_refused() {
    let mut pool = RamPool::new(100, 100);
    let ticket = pool.reserve(64).unwrap();
    let grant = Grant::new(region(64), 40, 0, 0).unwrap();
    let before = grant.stats();
    assert!(matches!(pool.reserve(64), Err(AllocError::Exhausted)));
    assert_eq!(grant.stats(), before);
    assert_eq!(pool.device_memory().reserved_bytes, 64);

    let mut capped = RamPool::new(1000, 64);
    assert!(matches!(capped.reserve(80), Err(AllocError::TooBig)));
    assert_eq!(capped.device_memory().reserved_bytes, 0);

    pool.release(ticket);
    assert_eq!(pool.device_memory().unreserved_bytes, 100);
}

#[test]
fn stack_is_reported() {
    let memory = region(2048);
    let base = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 128, 1024, 0).unwrap();
    let stats = grant.stats();
    assert_eq!(stats.stack_bytes, 1024);
    assert_eq!(stats.slab_bytes, 128);
    assert_eq!(stats.region_bytes, 2048);
    assert_eq!(stats.scope_bytes, 2048 - 1024 - 128);

    let stack_at = base + 2048 - 1024;
    let block = grant.alloc_slice(8).unwrap();
    assert!((block.as_bytes().as_ptr() as usize) < stack_at);
    let scope = grant.scope().unwrap();
    let scratch = scope.alloc_slice(8).unwrap();
    assert!((scratch.get().unwrap().as_ptr() as usize) < stack_at);
}

#[test]
fn alloc_does_not_return_the_stack() {
    let bytes = 200 + 1024;
    let memory = region(bytes);
    let base = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 200, 1024, 0).unwrap();
    let stack_at = base + bytes - 1024;
    let mut held = Vec::new();
    loop {
        match grant.alloc_slice(1) {
            Ok(block) => {
                let start = block.as_bytes().as_ptr() as usize;
                assert!(start >= base);
                assert!(start + block.len() <= stack_at);
                held.push(block);
            }
            Err(AllocError::Exhausted) => break,
            Err(err) => panic!("slab alloc failed with {err:?}"),
        }
    }
    assert!(!held.is_empty());
}

#[test]
fn stack_that_does_not_fit_is_bad_split() {
    let pool = RamPool::new(16384, 8192);
    let before = pool.device_memory();
    let memory = region(100);
    let ptr = memory.as_ptr();
    let len = memory.len();
    let Err((err, returned)) = Grant::new(memory, 80, 40, 0) else {
        panic!("slab plus stack larger than the region was accepted");
    };
    assert_eq!(err, AllocError::BadSplit);
    assert_eq!(returned.as_ptr(), ptr);
    assert_eq!(returned.len(), len);
    assert_eq!(pool.device_memory(), before);
}

#[repr(align(8))]
struct Zst8;

#[test]
fn zst_scope_alloc_is_aligned() {
    let grant = grant(64, 64);
    let scope = grant.scope().unwrap();
    let buf = scope.alloc(Zst8).unwrap();
    let addr = buf.get().unwrap() as *const Zst8 as usize;
    assert_eq!(addr % 8, 0);
    assert_eq!(grant.stats().scope_used_bytes, 0);
}

#[test]
fn empty_slice_owns_no_block() {
    let grant = grant(80, 16);
    let empty = grant.alloc_slice(0).unwrap();
    assert_eq!(empty.len(), 0);
    assert_eq!(grant.stats().used_blocks, [0; 5]);
    drop(empty);
    let unit = grant.alloc(()).unwrap();
    assert_eq!(grant.stats().used_blocks, [0; 5]);
    drop(unit);
    assert_eq!(grant.stats().freelist_blocks, [0; 5]);
}

#[test]
fn slab_free_ignores_a_short_remainder() {
    let grant = grant(64, 16);
    let held = grant.alloc_slice(1).unwrap();
    let stats = grant.stats();
    assert_eq!(stats.uncarved_bytes, 24);
    assert_eq!(stats.slab_free_bytes, 0);
    drop(held);
    assert_eq!(grant.stats().slab_free_bytes, 40);
    assert_eq!(grant.stats().uncarved_bytes, 24);
}

#[test]
fn new_zeroes_the_slab_tail_gap() {
    let raw = region(64 + 8);
    let addr = raw.as_ptr() as usize;
    let skip = (ALIGN_TEST - (addr % ALIGN_TEST)) % ALIGN_TEST;
    let memory: &'static mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(raw.as_mut_ptr().add(skip), 64) };
    memory.fill(0xAA);
    let grant = Grant::new(memory, 50, 0, 0).unwrap();
    let Ok(memory) = grant.into_region() else {
        panic!("into_region refused an empty grant");
    };
    assert!(memory[50..56].iter().all(|byte| *byte == 0));
}

#[test]
fn recycled_slice_clears_only_len() {
    let memory = region(80 + 16);
    let grant = Grant::new(memory, 80, 0, 0).unwrap();
    let mut first = grant.alloc_slice(32).unwrap();
    let payload = first.as_bytes().as_ptr() as usize;
    first.as_bytes_mut()[16] = 0xAB;
    drop(first);
    let second = grant.alloc_slice(4).unwrap();
    assert!(second.as_bytes().iter().all(|byte| *byte == 0));
    assert_eq!(second.as_bytes().as_ptr() as usize, payload);
    drop(second);
    let Ok(memory) = grant.into_region() else {
        panic!("into_region refused an empty grant");
    };
    let offset = payload - memory.as_ptr() as usize;
    assert_eq!(memory[offset + 16], 0xAB);
}

#[test]
fn image_memory_skips_the_alignment_prefix() {
    let raw = region(64 + 8);
    let addr = raw.as_ptr() as usize;
    let aligned = (ALIGN_TEST - (addr % ALIGN_TEST)) % ALIGN_TEST;
    let memory: &'static mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(raw.as_mut_ptr().add(aligned + 1), 64) };
    let grant = Grant::new(memory, 40, 0, 0).unwrap();
    let image = RamPool::image_memory(&grant);
    assert!(image.grant_bytes < 64);
    assert_eq!(image.grant_bytes, grant.stats().region_bytes);
}

#[test]
fn panicking_destructor_still_returns_the_block() {
    struct Boom(u8);
    impl Drop for Boom {
        fn drop(&mut self) {
            let _kept = self.0;
            panic!("boom");
        }
    }
    let grant = grant(80, 16);
    let exploded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(grant.alloc(Boom(1)).unwrap());
    }));
    assert!(exploded.is_err());
    assert!(!grant.is_killed());
    assert_eq!(grant.stats().used_blocks[0], 0);
    assert_eq!(grant.stats().freelist_blocks[0], 1);
    assert!(grant.alloc(1_u8).is_ok());
}

#[test]
fn window_zero_keeps_the_previous_layout() {
    let memory = region(2048);
    let base = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 128, 1024, 0).unwrap();
    let stats = grant.stats();
    assert_eq!(stats.window_bytes, 0);
    assert_eq!(stats.lent_bytes, 0);
    assert_eq!(stats.stack_bytes, 1024);
    assert_eq!(stats.slab_bytes, 128);
    assert_eq!(stats.scope_bytes, 2048 - 1024 - 128);
    let (window, len) = grant.window();
    assert_eq!(len, 0);
    assert_eq!(window as usize, base + 2048 - 1024);
    let (stack, stack_end) = grant.stack_range();
    assert_eq!(stack, window as usize);
    assert_eq!(stack_end, base + 2048);
}

#[test]
fn window_sits_between_scope_and_stack() {
    let memory = region(2048);
    let base = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 128, 1024, 16).unwrap();
    let stats = grant.stats();
    assert_eq!(stats.window_bytes, 16);
    assert_eq!(stats.lent_bytes, 0);
    assert_eq!(stats.scope_bytes, 2048 - 1024 - 16 - 128);
    let (window, len) = grant.window();
    let (stack, _) = grant.stack_range();
    assert_eq!(len, 16);
    assert_eq!(window as usize, stack - 16);
    assert_eq!(window as usize, base + 2048 - 1024 - 16);
    let scope = grant.scope().unwrap();
    let scratch = scope.alloc_slice(8).unwrap();
    let scratch_at = scratch.get().unwrap().as_ptr() as usize;
    assert!(scratch_at >= base + 128);
    assert!(scratch_at + 8 <= window as usize);
}

#[test]
fn alloc_does_not_return_the_window() {
    let bytes = 200 + 16 + 64;
    let memory = region(bytes);
    let base = memory.as_ptr() as usize;
    let grant = Grant::new(memory, 200, 64, 16).unwrap();
    let (window, window_len) = grant.window();
    let window_at = window as usize;
    let (stack, stack_end) = grant.stack_range();
    let mut held = Vec::new();
    loop {
        match grant.alloc_slice(1) {
            Ok(block) => {
                let start = block.as_bytes().as_ptr() as usize;
                let end = start + block.len();
                assert!(start >= base);
                assert!(end <= window_at);
                assert!(start < stack);
                assert!(!(start >= window_at && start < window_at + window_len));
                assert!(!(start >= stack && start < stack_end));
                held.push(block);
            }
            Err(AllocError::Exhausted) => break,
            Err(err) => panic!("slab alloc failed with {err:?}"),
        }
    }
    assert!(!held.is_empty());
}

#[test]
fn window_that_does_not_fit_is_bad_split() {
    let pool = RamPool::new(16384, 8192);
    let before = pool.device_memory();
    let memory = region(100);
    let ptr = memory.as_ptr();
    let len = memory.len();
    let Err((err, returned)) = Grant::new(memory, 40, 40, 40) else {
        panic!("slab plus window plus stack larger than the region was accepted");
    };
    assert_eq!(err, AllocError::BadSplit);
    assert_eq!(returned.as_ptr(), ptr);
    assert_eq!(returned.len(), len);
    assert_eq!(pool.device_memory(), before);
}
