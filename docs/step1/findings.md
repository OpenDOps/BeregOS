# Step 1 findings

Review of `bereg-alloc` against [memory management](../architecture/memory.md) and the step 1 gates in the [implementation plan](../implementation-plan.md). The step 1 gates pass. Issues 1–9 were fixed in tree. Issues 10–14 come from a second pass after those fixes: boundaries the crate does not enforce, and install-time clears that cost cycles. Issues 15–20 come from a third pass after the memory reports. Issues 21–26 come from a fourth pass on the same code, with probes for the two empty-allocation paths. Issues 27–30 come from a sixth pass. Miri was not installed, so issue 27 is reasoned from the aliasing rules and not yet confirmed by a run.

Change the status cell when the proposed fix is in the tree and its test is green. **Open** means the code still behaves as the example shows.

The kernel kills a stuck app or driver and frees its grant without running that image's destructors. [Kill and reclaim](#kill-and-reclaim) is the path issues 2, 3, and 4 use. `Drop` of a `GrantBox` is only the normal free, while the image is still being polled. When the kernel decides the image is stuck is in [process management](../architecture/process.md).

## Status

| Issue | Severity | Fix |
|---|---|---|
| [1. Scope reset aliases a live buffer](#1-scope-reset-aliases-a-live-buffer) | Critical | Fixed |
| [2. The grant consumes the region](#2-the-grant-consumes-the-region) | High | Fixed |
| [3. Reset skips the value destructor](#3-reset-skips-the-value-destructor) | High | Fixed |
| [4. Use-after-reset panics the kernel](#4-use-after-reset-panics-the-kernel) | Medium | Fixed |
| [5. Old bytes stay in the grant](#5-old-bytes-stay-in-the-grant) | Medium | Fixed |
| [6. A corrupt class word panics in drop](#6-a-corrupt-class-word-panics-in-drop) | Low | Fixed |
| [7. Three gates are thinner than their text](#7-three-gates-are-thinner-than-their-text) | Low | Fixed |
| [8. An empty scope buffer does not advance](#8-an-empty-scope-buffer-does-not-advance) | Low | Fixed |
| [9. The alloc API page describes different behavior](#9-the-alloc-api-page-describes-different-behavior) | Low | Fixed |
| [10. `reclaim` has no reachability proof](#10-reclaim-has-no-reachability-proof) | High | Fixed |
| [11. Two grants over one region](#11-two-grants-over-one-region) | High | Fixed |
| [12. `alloc_slice` clears a block twice](#12-alloc_slice-clears-a-block-twice) | Low | Fixed |
| [13. `Grant::new` clears the whole region](#13-grantnew-clears-the-whole-region) | Low | Fixed |
| [14. No red zone between slab blocks](#14-no-red-zone-between-slab-blocks) | Low | Fixed |
| [15. A wrong but in-range class aims a later clear past the block](#15-a-wrong-but-in-range-class-aims-a-later-clear-past-the-block) | High | Fixed |
| [16. The slab-to-tail gap is never cleared](#16-the-slab-to-tail-gap-is-never-cleared) | Medium | Fixed |
| [17. `release` is not paired with a reservation](#17-release-is-not-paired-with-a-reservation) | Medium | Fixed |
| [18. `slab_free_bytes` counts an unusable remainder](#18-slab_free_bytes-counts-an-unusable-remainder) | Low | Fixed |
| [19. The scope owns the bytes called the stack](#19-the-scope-owns-the-bytes-called-the-stack) | Low | Fixed |
| [20. Scope scratch is cleared twice per poll](#20-scope-scratch-is-cleared-twice-per-poll) | Low | Fixed |
| [21. A zero-sized scope alloc writes at a misaligned address](#21-a-zero-sized-scope-alloc-writes-at-a-misaligned-address) | Medium | Fixed |
| [22. The scope generation wraps after 2^32 resets](#22-the-scope-generation-wraps-after-232-resets) | Low | Fixed |
| [23. `Grant::alloc_slice(0)` carves a real block](#23-grantalloc_slice0-carves-a-real-block) | Low | Fixed |
| [24. Scope slices are capped at 1500 bytes, undocumented](#24-scope-slices-are-capped-at-1500-bytes-undocumented) | Low | Fixed |
| [25. An empty scope alloc skips the killed check](#25-an-empty-scope-alloc-skips-the-killed-check) | Low | Fixed |
| [26. `image_memory` counts the alignment prefix](#26-image_memory-counts-the-alignment-prefix) | Low | Fixed |
| [27. `Grant::new` writes the slice after taking its raw pointer](#27-grantnew-writes-the-slice-after-taking-its-raw-pointer) | Medium | Fixed |
| [28. A recycled slice clears the whole class](#28-a-recycled-slice-clears-the-whole-class) | Low | Fixed |
| [29. A panicking destructor skips the block return](#29-a-panicking-destructor-skips-the-block-return) | Low | Fixed |
| [30. Two comments name one cause of two](#30-two-comments-name-one-cause-of-two) | Low | Fixed |

## 1. Scope reset aliases a live buffer

[Status](#status). Severity: critical. Safe code can hold a reference to scope bytes and receive a second buffer at the same address.

`Scope::reset` takes `&self`. `ScopeBuf::get` returns a slice whose lifetime is tied to the buffer, not to an exclusive borrow of the scope. Both can be live together. A host probe compiled this and the two pointers compared equal.

```rust
let grant = Grant::new(region, 64).unwrap();
let scope = grant.scope();
let buf = scope.alloc_slice(4).unwrap();
let view = buf.get();                 // shared reference to the four bytes
scope.reset();                        // bump returns to 0, generation increments
let again = scope.alloc_slice(4).unwrap();
assert_eq!(view.as_ptr(), again.get().as_ptr());
again.get_mut()[0] = 1;               // writes the memory `view` still names
let _ = view[0];
```

A second scope shares that same bump. Dropping it calls `reset` while the first scope still has a buffer.

```rust
let a = grant.scope();
let b = grant.scope();
let first = a.alloc_slice(8).unwrap();
let kept = first.get();
drop(b);                              // Scope::drop calls reset
let reused = a.alloc_slice(8).unwrap();
// `kept` and `reused` name the same address
```

The generation check panics on the next `get` of the stale buffer. It does not stop the new allocation, and it does not invalidate a reference taken before the reset.

**Fix.** Only one scope may be open. `scope()` fails when a guard is already live, including when that guard was forgotten. `reset` takes `&mut self`, so a live `ScopeBuf`, or a reference returned from it, cannot sit across the reset. `mem::forget` of the buffers ends those borrows, and the existing gate (forget three buffers, then reset) still compiles.

## 2. The grant consumes the region

[Status](#status). Severity: high. The loader cannot recover the RAM, so a later delete has nothing to give the next app.

`Grant::new` takes the only `&'static mut [u8]` and stores the aligned base plus the shortened length. The alignment prefix, up to 7 bytes, is not part of that length. On `BadSplit` the reference is dropped. On success, dropping the `Grant` does not give the slice back.

```rust
let memory = region(32);              // the loader's only pointer to this RAM
match Grant::new(memory, 64) {
    Err(AllocError::BadSplit) => {
        // `memory` was moved into `new` and dropped.
        // Grant::new(memory, 16) does not compile.
    }
    Ok(grant) => {
        drop(grant);
        // the 32 bytes are still allocated and no one has a pointer to them
    }
}
```

**Fix.** The grant stores the original slice, prefix included. `BadSplit` returns that slice together with the error. `into_region(self)` returns it when every `GrantBox` has already been dropped. Kill does not use that path. [Reclaim](#kill-and-reclaim) throws the boxes away, zeroes the region, and returns the slice while those boxes are still logically alive.

## 3. Reset skips the value destructor

[Status](#status). Severity: high. A typed scratch value can be abandoned without running `Drop`.

`ScopeBuf`'s destructor runs the value's destructor only when the generation still matches. `reset` bumps the generation first. Holding the buffer across `reset` is legal today, because both borrows are shared.

```rust
struct Loud;
impl Drop for Loud {
    fn drop(&mut self) {
        // releases whatever Loud owns
    }
}

let scope = grant.scope();
let value = scope.alloc(Loud).unwrap();
scope.reset();                        // generation changes
drop(value);                          // generation mismatches, Loud::drop does not run
```

If `Loud` owns a `GrantBox`, that slab block stays on no freelist until the grant itself is gone.

**Fix.** The `&mut self` reset from issue 1 makes this unreachable in safe code: the buffer cannot be alive across `reset`. `mem::forget` of the buffer, then `reset`, still skips `Drop` on purpose. That is the step 1 gate. A forgotten scratch value must not be the way an app releases a slab block. Scratch stays plain data. A `GrantBox` stays in the slab, where its own `Drop` returns the block while the app is alive. If the app is killed first, the whole region is reclaimed and that destructor is not run.

## 4. Use-after-reset panics the kernel

[Status](#status). Severity: medium. The check is right. The failure mode stops every app.

```rust
let scope = grant.scope();
let buf = scope.alloc_slice(4).unwrap();
scope.reset();
let _ = buf.get();                    // panics: "scope buffer used after reset"
```

Step 1 links this panic into the same binary as the executor. One app path that reaches it stops `poll` for every other app. There is no per-app fault yet.

**Fix.** Issue 1 removes the safe way to call `get` after `reset`. Keep the generation check as a backstop. Reaching it returns `AllocError::Killed` and marks the grant. It does not panic. Further allocs on that grant fail the same way. The executor sees `is_killed` and [reclaims](#kill-and-reclaim) that grant. Other grants keep running. Done. `stale_scope_kills_the_grant_without_panicking` covers it.

## 5. Old bytes stay in the grant

[Status](#status). Severity: medium. The safe API does not return these bytes. They are still the previous occupant's data in RAM.

`Grant::new` does not clear the region. `alloc::<T>` writes the value and leaves the rest of the class, including padding inside `T`, as it was. `alloc_slice` does clear the whole class. That path is the one a later `recv` uses.

```rust
// the region still holds 0xAA from the app that used it last
let grant = Grant::new(region_full_of_0xAA, 128).unwrap();
let boxed = grant.alloc(1_u8).unwrap();
// the class is 32 bytes. byte 0 is 1. bytes 1..32 are still 0xAA
```

`Scope::reset` rewinds the pointer and does not clear the tail. The next `alloc_slice` clears `len` bytes only, so the alignment gap between two scratch buffers keeps the last poll.

```rust
let scope = grant.scope();
let mut scratch = scope.alloc_slice(4).unwrap();
scratch.get_mut().fill(0xBB);
scope.reset();
// those four bytes are still 0xBB until a later alloc overwrites them
```

**Fix.** `Grant::new` zeroes the region once, when the app is installed. `reset` zeroes the tail range the bump had used. Both are one `memset` per install or per poll, not per block. `alloc_slice` keeps clearing the whole class. Done. `new_clears_the_previous_occupants_bytes` and `reset_clears_the_used_tail` cover it.

## 6. A corrupt class word panics in drop

[Status](#status). Severity: low. Safe code cannot write the header. A bad word still takes down `Drop`.

Each slab block starts with a class index in `0..5`, then the payload. `recycle` uses that word as an index into the five freelists.

```text
block:  [ class u32 | pad to 8 | payload of CLASSES[class] ]
                      ^
                      as_bytes_mut stops at `len`, which is at most the class
```

An index of 5 or more panics inside `GrantBox`'s destructor. A panic during drop aborts the process.

**Fix.** `recycle` treats a class outside `0..5` as a fault and does not index the freelist. The block is leaked rather than applied to the wrong list. The grant is marked killed, so later allocs on it fail. Done. `corrupt_class_faults_the_grant_and_leaks_the_block` covers it.

## 7. Three gates are thinner than their text

[Status](#status). Severity: low. The implementation matches the gates. The tests do not lock the sentences in.

`grant_is_isolated` fills grant A and checks that grant B's addresses are new. It never drops A's boxes, so A's freelist is empty during the check. The plan says A's freelist, after those drops, is never handed to B.

```rust
// gates.rs fills A and holds every box, then allocates from B.
// dropping one of A's boxes and allocating from B is the missing check:
drop(held_boxes.pop());
let from_b = grant_b.alloc_slice(20).unwrap();
assert!(!held.contains(&(from_b.as_bytes().as_ptr() as usize)));
```

`full_grant_is_an_error` allocates only the 32-byte class. The plan says fill every class. The 256-byte slab in that test cannot hold a 1500-byte block, so the 64, 128, 256, and 1500 classes are never exhausted on their own.

`scope_drop_resets_and_does_not_carve_the_slab` fills the slab, then checks that a tail alloc still succeeds. A bug that returned a slab address would still pass, because the tail has room too. The missing check is that the address is past the slab.

```rust
let tail = scope.alloc_slice(8).unwrap();
let addr = tail.get().as_ptr() as usize;
assert!(addr >= slab_end);
```

**Fix.** Extend those three tests with the checks above. Give `full_grant_is_an_error` a region large enough for one block of each class, fill each class, drop one block of one class, and show that only that class allocates again. Done. `grant_is_isolated`, `full_grant_is_an_error`, and `scope_drop_resets_and_does_not_carve_the_slab` now include those checks.

## 8. An empty scope buffer does not advance

[Status](#status). Severity: low. Two empty scratch buffers are one pointer.

`Scope::alloc_slice(0)` aligns a length of 0, adds 0 to the bump, and returns the current tail address. The next empty alloc returns it again.

```rust
let scope = grant.scope();
let a = scope.alloc_slice(0).unwrap();
let b = scope.alloc_slice(0).unwrap();
assert_eq!(a.get().as_ptr(), b.get().as_ptr());
```

The slices have length 0, so neither reads the byte. They are still two owners of one address.

**Fix.** A zero-length scope alloc returns a dangling empty pointer and does not claim a tail address. The bump stays where it is. Done. `empty_scope_slice_does_not_claim_the_tail` covers it.

## 9. The alloc API page describes different behavior

[Status](#status). Severity: low. The short description in front of these findings told the next reader the borrow checker and the region lifetime do work the code does not do.

Three sentences disagree with `bereg-alloc`:

- It says a live `ScopeBuf` borrows the scope so `reset` cannot run. Issue 1 is that program, and it compiles.
- It says dropping the `Grant` returns the region to the caller. Issue 2 is that drop, and the pointer is gone.
- It says the block header is one word. The header is 8 bytes so the payload stays 8-aligned on a 32-bit chip and on the 64-bit host. The class sizes are the payload, after that header.

**Fix.** Update those three sentences in the same change as issues 1 and 2. State that `reset` takes `&mut self`, that the region comes back only from `into_region`, and that the header is 8 bytes. Done in [memory management](../architecture/memory.md).

## 10. `reclaim` has no reachability proof

[Status](#status). Severity: high. The kill path is correct for the kernel, which abandons the image stack before it reclaims. The crate still exposes `reclaim` as safe, so a caller can zero the region while a pointer into a slab block is still live.

```rust
let grant = Grant::new(region, 40).unwrap();
let boxed = grant.alloc(0xAA_u8).unwrap();
let view: *const u8 = boxed.get();
core::mem::forget(boxed);

let memory = unsafe { grant.reclaim() };
assert!(memory.iter().all(|byte| *byte == 0));
assert_eq!(unsafe { *view }, 0);   // the byte the box owned is gone
```

Safe Rust cannot hold `&u8` across `mem::forget(boxed)` and `reclaim` in one function without a compile error. A raw pointer or an abandoned stack frame does not get that check.

**Fix.** Make `reclaim` `unsafe fn` and document the obligation: no value, reference, or `ScopeBuf` from this grant is reachable. Only the loader calls it, after kill. Keep `into_region` as the safe return path when every box dropped and no scope was forgotten. Done. `Grant::reclaim` is `unsafe`. Call sites in the tests are inside `unsafe` blocks.

## 11. Two grants over one region

[Status](#status). Severity: high. Isolation between grants is per region. The crate cannot stop two `Grant::new` calls over the same bytes if the loader hands out two aliases.

```rust
let memory = region(128);
let alias: &'static mut [u8] =
    unsafe { core::slice::from_raw_parts_mut(memory.as_mut_ptr(), 128) };

let a = Grant::new(memory, 64).unwrap();
let b = Grant::new(alias, 64).unwrap();

let from_a = a.alloc_slice(4).unwrap();
let from_b = b.alloc_slice(4).unwrap();
assert_eq!(from_a.as_bytes().as_ptr(), from_b.as_bytes().as_ptr());
```

One grant can satisfy the other's freelist. A third image could receive a block both believe they own.

**Fix.** Not inside `bereg-alloc`. The loader keeps one `&'static mut [u8]` per app slot and never calls `Grant::new` twice on it. Add a step 5 gate: two grants cannot be constructed from one region in the loader tests. Document on `Grant::new` that the caller must hold the only mutable alias of that slice. Done. The obligation is on `Grant::new`. The gate is `one_region_one_grant` in [step 6](../implementation-plan.md#step-6-apps-management).

## 12. `alloc_slice` clears a block twice

[Status](#status). Severity: low (performance). After issue 5, `Grant::new` zeroes the whole region. The first `alloc_slice` on a freshly carved block clears the entire class again.

```text
Grant::new  -> write_bytes(origin, 0, origin_len)
take_block  -> block came from cursor, payload already zero
alloc_slice -> write_bytes(payload, 0, CLASSES[class]) again
```

On install, four recv buffers of class 1500 pay roughly 6000 bytes of memset twice. That cost is once per install, not per poll.

**Fix.** Zero a carved block only when it is popped from the freelist, where the previous occupant may have left data in the padding. Skip the memset when the block was just taken from `cursor`. Done. `take_block` zeroes a carved stride once. `alloc_slice` zeroes again only when the block came off the freelist. `alloc_slice_is_zeroed_including_reused_blocks` still checks the recycle path.

## 13. `Grant::new` clears the whole region

[Status](#status). Severity: low (performance). Clearing at install removes the previous app's secrets in one pass. It also touches slab bytes the app may never allocate.

```rust
let grant = Grant::new(region_full_of_0xAA, 64).unwrap();
// every byte in region is zero before the first alloc,
// including slab space that stays unused for the whole install
```

For an 8 KB grant with a 6 KB slab and a small tail, install pays 8 KB memset even when the app only ever uses two 32-byte blocks.

**Fix.** Do this together with issue 12. At `new`, zero only the scope tail and any alignment prefix that is not part of the slab layout the loader chose. Zero each slab block when it is first carved. Done. `new_clears_the_tail_and_the_first_block` checks the tail and the first payload, and checks that the unused slab still holds `0xAA`.

## 14. No red zone between slab blocks

[Status](#status). Severity: low. Each block is `[ header 8 | payload CLASSES[i] ]` back to back. `GrantBox::as_bytes_mut` exposes exactly `len` bytes. A caller that writes `len` bytes when `len == capacity()` fills the payload and cannot touch the next header through the safe API.

```text
block N:   [ class | pad | payload 32 ]
block N+1: [ class | pad | payload ... ]
                              ^
                              one byte past a full 32-byte write is block N+1's header
```

If buggy app code or a future socket path wrote `capacity()` bytes from a buffer the caller believed was longer, the next block's class word would corrupt. Step 1 does not have sockets yet.

**Fix.** No layout change in step 1. In step 3, `recv` writes only `len` bytes and returns `len` from the datagram. Document that `as_bytes_mut` must not be grown past `len`. Optional later: one guard byte between blocks costs alignment and wastes grant space on MCUs; only add if fuzzing shows overruns. Done. [Memory management](../architecture/memory.md) states the slice length. [sockets.md](../sockets.md) and [step 3](../implementation-plan.md#step-3-sockets) say `recv` copies `len`, not the class size. Issue 15 is what that one byte does once it lands in a class word that is still inside 0..5. A guard byte is not the fix for that.

## 15. A wrong but in-range class aims a later clear past the block

[Status](#status). Severity: high. Issue 6 stops an out-of-range class from indexing the freelist. A class of 0 through 4 is still trusted, and `Drop` reads it from the header.

`GrantBox::as_bytes_mut` is `len` bytes. A full write of a 32-byte class ends on the first byte of the next block's class word. The safe API does not write that byte. A later `recv` that copies `capacity` instead of `len` does. On a little-endian chip the class word is a `u32` of zeros for class 0. One byte of `4` makes that word class 4, which is the 1500-byte class.

```text
block N payload, 32 bytes
block N+1 class word          one byte past a full write
        low byte becomes 4
Drop of N+1 pushes the 40-byte block onto the 1500 freelist
next alloc_slice(1500) clears 1500 bytes from that address
```

The clear runs off the end of the short block, through the rest of the grant, and into whatever follows it.

**Fix.** Store the class in the `GrantBox` when the block is handed out. `Drop` recycles from that saved class, not from the header. A damaged class word then cannot move the block onto another freelist. Do not add a guard byte. `capacity()` may still read the header and return 0 when the word is out of range. `GrantBox` already stores `payload`, which is always `block + 8`. Dropping that field pays for the saved class, so the box stays the same size on a 32-bit chip.

## 16. The slab-to-tail gap is never cleared

[Status](#status). Severity: medium. `Grant::new` zeroes the alignment prefix and the scope tail. The tail starts at `slab_bytes` rounded up to 8. The bytes between the slab and that rounded address are not part of a block and not part of the scope.

```rust
let memory = aligned_region(64);
memory.fill(0xAA);
let grant = Grant::new(memory, 50).unwrap();
let Ok(memory) = grant.into_region() else {
    panic!("into_region refused an empty grant");
};
assert!(memory[50..56].iter().all(|byte| *byte == 0xAA));
```

Nothing carves those six bytes, and the scope starts at offset 56. `into_region` returns them. The next install with slab 50 never writes them either, so the previous image's bytes stay for the life of every later grant with that slab length.

**Fix.** Zero `[slab_bytes, align_up(slab_bytes))` in `Grant::new`, along with the prefix and the tail. Or refuse a slab that is not a multiple of 8, so the gap does not exist. A test fills an aligned region with `0xAA`, builds a grant with slab 50, and checks that bytes 50..56 are zero after `into_region`.

## 17. `release` is not paired with a reservation

[Status](#status). Severity: medium. `RamPool` counts bytes. It does not remember which call reserved them. `release` subtracts with saturation, so a second release of the same size drives `reserved_bytes` to 0.

```rust
let mut pool = RamPool::new(100, 100);
pool.reserve(64).unwrap();
let grant = Grant::new(region(64), 40).unwrap();
pool.release(64);
pool.release(64);
assert_eq!(pool.device_memory().unreserved_bytes, 100);
let _ = grant.stats(); // the first grant is still alive
```

`device_memory` then says the whole pool is free. A loader that sizes the next region from `unreserved_bytes` can place it on top of that grant. `release` before `reclaim` does the same thing in one call.

**Fix.** `reserve` returns a token that `release` consumes once. A second release does not compile. The loader calls `release` only after `reclaim` or `into_region`. Dropping a `GrantBox` still does not change `reserved_bytes`.

## 18. `slab_free_bytes` counts an unusable remainder

[Status](#status). Severity: low. `slab_free_bytes` is `slab_bytes - slab_used_bytes`. That includes the tail of the slab that is shorter than the smallest stride, which is 40 bytes.

```text
slab 64
one class-32 block carved, stride 40
uncarved_bytes == 24
slab_free_bytes == 24
alloc_slice(1) returns Exhausted
```

The inventory will read "free" as "a request can succeed." The 24 bytes cannot hold a block.

**Fix.** Keep `uncarved_bytes` as the raw prefix. Make `slab_free_bytes` the freelist blocks plus the uncarved prefix only when that prefix can hold the smallest class. A remainder under 40 counts as zero free. A test with slab 64 and one live 32-byte block reports `slab_free_bytes == 0` and `uncarved_bytes == 24`.

## 19. The scope owns the bytes called the stack

[Status](#status). Severity: low. [Memory management](../architecture/memory.md) says the stack sits at the top of the grant and the scope sits under it. `Grant::new` puts the scope tail at the top and reports `stack_bytes` as 0.

```text
what the architecture describes
  [ slab | scope | stack ]

what Grant::new builds
  [ slab | scope ]
                 ^
                 stack_bytes is 0, so this is the scope
```

Step 2 switches the stack pointer to the top of this region for `app_poll`. Until the stack is taken out of the tail, that pointer and the scope are the same bytes.

**Fix.** Carve `stack_bytes` from the top of the region before the scope tail, and keep the scope below it. Passing 0 is the layout with no stack. Done. `stack_is_reported`, `alloc_does_not_return_the_stack`, and `stack_that_does_not_fit_is_bad_split` cover it.

## 20. Scope scratch is cleared twice per poll

[Status](#status). Severity: low (performance). `Grant::new` zeroes the scope tail. `Scope::reset` zeroes the used tail again. `Scope::alloc_slice` zeroes `len` bytes on the way out, which are the same bytes.

```text
Grant::new           -> zeroes the scope tail
alloc_slice(len)     -> write_bytes(ptr, 0, len)
reset                -> zeroes the used tail
next poll alloc_slice -> write_bytes(ptr, 0, len) again
```

A poll that fills scratch and resets pays the clear twice. The clear in `reset` is the one that drops the previous scratch. The clear in `alloc_slice` repeats it.

**Fix.** Remove the `write_bytes` in `Scope::alloc_slice` while `Grant::new` and `Scope::reset` still zero the tail. A recycled slab slice keeps its own clear. That path is issue 12 and stays.

## 21. A zero-sized scope alloc writes at a misaligned address

[Status](#status). Severity: medium. `Scope::alloc` of a type with size 0 takes the `bump(0)` shortcut, which returns `NonNull::<u8>::dangling()`. That is address 1, aligned for `u8` and for nothing wider.

```rust
#[repr(align(8))]
struct Zst8;

let grant = Grant::new(region(256), 128).unwrap();
let scope = grant.scope().unwrap();
let buf = scope.alloc(Zst8).unwrap();
let addr = buf.get().unwrap() as *const Zst8 as usize;
assert_eq!(addr, 0x1); // the probe printed this; align_of::<Zst8>() is 8
```

`ptr::write` requires the destination to be aligned even when it writes zero bytes, so the write of `Zst8` at `0x1` is UB. `Grant::alloc` of the same type is fine: its payload comes from an aligned carved block. `Scope::alloc_slice(0)` is also fine, because `[u8]` has alignment 1.

**Fix.** Return a dangling pointer aligned for `T` on the zero-size path (`NonNull::<T>::dangling()`), or skip the write for zero-sized types. A test asserts the address of an align-8 ZST scope buffer is a multiple of 8.

## 22. The scope generation wraps after 2^32 resets

[Status](#status). Severity: low. `Scope::reset` bumps the generation with `wrapping_add(1)`. After 2^32 resets the counter returns to a value a forgotten buffer already holds.

```rust
let buf = scope.alloc_slice(4).unwrap(); // generation 0
mem::forget(buf);
// 2^32 resets later, generation is 0 again
// the forgotten buf's generation now matches
```

Safe code cannot hold that buffer across a reset, so today nothing can touch it. This is a latent assumption behind the generation guard, not a live hole. At one reset per poll and 1 kHz polls, the wrap is about 49 days of uptime.

**Fix.** Saturate instead of wrapping: a `reset` that would pass `u32::MAX` marks the grant killed. The executor then reclaims it, which is the same end a stale touch produces. A unit test sets the generation near the maximum and checks the next `reset` sets `is_killed`.

## 23. `Grant::alloc_slice(0)` carves a real block

[Status](#status). Severity: low (performance). The scope path special-cases length 0 and moves no pointer. The slab path does not.

```rust
let grant = Grant::new(region(256), 128).unwrap();
let empty = grant.alloc_slice(0).unwrap();
assert_eq!(empty.len(), 0);
assert_eq!(grant.stats().used_blocks[0], 1); // probe: one 40-byte block is gone
```

An empty buffer owns a carved class-32 block until it drops. A loop of empty slices can exhaust the slab. `Grant::alloc(())`, and any other zero-sized type, takes the same path: `class_for(0)` is class 32, so one `()` costs a 40-byte block.

**Fix.** Return an empty `GrantBox` that owns no block, with `Drop` a no-op for it. The same empty box covers `alloc` of a zero-sized type. A test asserts `used_blocks` stays at zero after `alloc_slice(0)` and after `alloc(())`.

## 24. Scope slices are capped at 1500 bytes, undocumented

[Status](#status). Severity: low. `Scope::alloc_slice` rejects `len > 1500` with `TooBig`, reusing the slab class cap. The bump does not use classes, and [memory management](../architecture/memory.md) does not mention the limit.

```rust
let scope = grant.scope().unwrap(); // an 8 KB tail
assert!(matches!(scope.alloc_slice(2000), Err(AllocError::TooBig)));
```

The cap is also load-bearing: `bump` computes `align_up(len, ALIGN)`, which wraps on a `len` near `usize::MAX`. The 1500 check is what keeps that arithmetic in range.

**Fix.** Either document in the memory page that scratch is at most 1500 bytes by design, or raise the cap with checked `align_up` arithmetic. The cheap fix is the sentence.

## 25. An empty scope alloc skips the killed check

[Status](#status). Severity: low. `Scope::bump` returns the dangling pointer for `len == 0` before it checks `killed`. Every other allocation path checks first.

```rust
// grant is killed
assert!(matches!(scope.alloc_slice(1), Err(AllocError::Killed)));
assert!(scope.alloc_slice(0).is_ok()); // succeeds on the same killed grant
```

No bytes are touched, so nothing leaks. The kill contract is still meant to be uniform: a killed grant refuses allocations, not just allocations above zero bytes.

**Fix.** Check `killed` before the zero-length return, in the same change as issue 21. A test asserts both calls above return `Killed`.

## 26. `image_memory` counts the alignment prefix

[Status](#status). Severity: low. `GrantStats.region_bytes` is the full slice passed to `Grant::new`, including the up-to-7-byte prefix skipped for alignment. `ImageMemory.grant_bytes` copies it.

```text
slice address ends in 1   -> prefix 7 bytes
grant_bytes reads 8192    -> usable region is 8185
```

The inventory line overstates the grant by up to 7 bytes. `RamPool::reserve` takes the same full-slice size from the loader, so the pool total and the inventory stay consistent; the number is only larger than the bytes the app can use.

**Fix.** Report `region_len` (the usable length after the prefix) as `grant_bytes`, or state in the memory page that the number is the reserved slice including the prefix. The cheap fix is the sentence.

## 27. `Grant::new` writes the slice after taking its raw pointer

[Status](#status). Severity: medium. On the success path `Grant::new` takes a raw pointer to the slice and then writes that same slice through the original reference.

```rust
let origin = region.as_mut_ptr();
clear_prefix_and_tail(region, skip, slab_bytes);
let base = origin.wrapping_add(skip);
```

`clear_prefix_and_tail` writes the prefix and the tail through `region`. Under Rust's aliasing rules that write ends the permission of `origin` for those bytes. Every later scope write, and `reclaim`, goes through `origin`. That is undefined behaviour on paper. The gate tests pass because the CPU does not check it, and no realistic miscompile is visible today. It is soundness debt in the one crate that holds the `unsafe`.

[Miri](#what-miri-checks) is the tool that reports this.

**Fix.** Clear the prefix, the slab-to-tail gap, and the scope tail through the region reference, then take the pointer with `as_mut_ptr` and do not use the reference again. `mem::forget` on a reference does nothing, so that is not the way to end the borrow. Done. `clear_install` runs before `as_mut_ptr`. `cargo miri test -p bereg-alloc` is a step 1 gate.

## 28. A recycled slice clears the whole class

[Status](#status). Severity: low (performance). A block popped from the freelist is zeroed for the whole class before the caller sees it.

```text
previous occupant wrote 300 bytes into a 1500-byte class
drop returns the block
alloc_slice(300) -> write_bytes(payload, 0, 1500)
caller can read 300 of those bytes
```

The previous occupant is the same image. `as_bytes` is `len` long, so the other 1200 bytes are never returned. This clear runs on every reuse, which is the per-packet path. The carve-time clear is a different one: that block may still hold the previous image, and it stays.

**Fix.** On the freelist path, zero `len` bytes, not `CLASSES[class]`. Keep the full-stride clear when the block is first carved. Done. `recycled_slice_clears_only_len` writes inside a 32-byte slice, reuses the block for 4 bytes, and reads the leftover byte from the region after both boxes are dropped. A pointer past `len` is outside the slice Miri permits.

## 29. A panicking destructor skips the block return

[Status](#status). Severity: low. `GrantBox` drop runs the value's destructor, then recycles the block, then decrements `live`.

```rust
fn drop(&mut self) {
    unsafe { (self.drop_value)(self.payload.as_ptr()) }; // if this panics...
    self.grant.recycle(self.block);                      // ...this never runs
    self.grant.inner_mut().live -= 1;
}
```

A panic in `T`'s destructor leaks the block and leaves `live` raised. `into_region` then refuses the grant for the rest of the install. Apps are linted against `unwrap`, so this is a rare path. The order is still the wrong one: the block should be back on the freelist before user code runs.

**Fix.** Recycle the block and decrement `live` first, then run the destructor. A panic then loses the value's cleanup and keeps the block.

## 30. Two comments name one cause of two

[Status](#status). Severity: low. The `AllocError` comments in `bereg-alloc` name one cause each. Two variants have a second.

```rust
TooBig,  // the requested slice is larger than 1500 bytes
Killed,  // a scope buffer was used after reset
```

`RamPool::reserve` returns `TooBig` when the region is above `grant_cap`. A corrupt class word sets `Killed` as well as a stale scope buffer. [Memory management](../architecture/memory.md) has the same one-cause line for `Killed`.

**Fix.** Name both causes in the enum comments and in the memory page.

## Kill and reclaim

The kernel owns the region. The app and the driver only borrow boxes inside it. Killing one of them frees that region even when its `poll` never returns and even when its `GrantBox` values are still alive. The poll budget and the `os.live` check that lead here are in [process management](../architecture/process.md).

`Drop` is the wrong tool for that. A stuck image will not run its destructors. A destructor might also touch the stack the kernel is about to throw away. Sockets, packet-pool buffers, and a driver's pin leases are kernel objects. The kernel releases those itself. The slab freelist dies with the region, so abandoning a `GrantBox` does not leak the grant.

Each image has a fixed stack at the top of its region. The kernel switches the stack pointer to it for `app_poll` and switches back when `poll` returns. That is the whole switch. There is no scheduler and no MPU reload. The bytes under the stack are the slab and the scope.

```text
camera grant
  [ stack | slab and scope ]
       ^
       kernel SP points here only while camera is inside poll

gimbal driver is parked on motion.command, on no stack of its own
```

A timer interrupt, a fault, or a kill command while the camera stack is current restores the kernel stack pointer and does not resume the camera. The camera's frames are abandoned.

```text
1. Timer IRQ: camera poll has exceeded its budget.
2. Kernel stack pointer restored. Camera is not polled again.
3. Close camera's sockets. The gimbal driver's recv returns closed.
4. Return any packet-pool buffers checked out to the camera.
5. Zero the camera region, stack included, and hand it back to the loader.
6. Poll the gimbal driver. Its grant is untouched.
```

A driver kill does steps 3–5 after the kernel has revoked that driver's pin leases, stopped those frames, and driven the pins to the catalog idle level. The camera app keeps running.

An image that is only parked, waiting on `recv` or sleep, has already returned from `poll`. It stays installed. Killing it later removes it from the ready queue and reclaims the grant. No stack restore is required, because its stack is not current.

The host port runs the same sequence when the test calls the budget handler. Parked images are not preempted. The spin gates reach that handler from a signal on the Mac, as the [step 2 plan](../step2/plan.md) describes. The timer interrupt on the chip is what invokes that handler during a spinning `poll`.

If the image has disabled interrupts, the timer cannot enter and this kill does not run. The watchdog then resets the chip. Apps have no API that disables interrupts. The watchdog remains the backstop for a kernel that stops making progress.

## Left as they are

These showed up in the same review and are not issues.

The freelist is a pop and a push, with no search and no coalescing of a free 1500-byte block into smaller classes. Coalescing would make an alloc's time depend on which blocks are free.

The 8-byte header stays. A 4-byte header would place a `u64` on a 4-byte boundary.

A recycled block is zeroed for the caller's `len`, not the whole class. The caller cannot read past `len`, and the previous occupant was the same image. Issue 28 is that change. The carve-time clear still covers the whole stride, because that block may hold the previous image. Issue 12 narrowed when a clear runs. Issue 20 removes the extra clear on the scope tail.

The clear when a block is first carved stays. It runs once per block and is what removes the previous image from that block. `stats` updates its counts on alloc and drop, so it does not walk the slab.

`Scope::reset` already skips `write_bytes` when `bump == 0`. An empty scope pays no tail clear on drop or reset.

A guard byte between blocks stays out. Issue 15 saves the class in the `GrantBox` instead.

The carve-time clear stays. It runs once per block, when the block is cut from the slab, and it is what removes the previous image from that block. Zeroing only the payload and letting `write_header` own the first bytes would save 8 bytes per carve; that is a micro-optimization for a later pass, not an issue.

`live` is always the sum of `used_blocks`. Deriving it would remove a counter that can drift. It is not an issue while both move together.

Issues 1–30 are fixed. Issue 19 was already in the tree: `Grant::new` takes `stack_bytes` and the stack tests cover it. Issues 15–18 and 20–30 landed with the tests named in each fix. `MIRIFLAGS=-Zmiri-ignore-leaks cargo +nightly miri test -p bereg-alloc` is the check for issue 27.

## What Miri checks

Miri is the Rust interpreter that runs a test binary and checks the rules the compiler assumes. The command for this crate is `MIRIFLAGS=-Zmiri-ignore-leaks cargo +nightly-x86_64-apple-darwin miri test -p bereg-alloc`. The flag is there because every test region is leaked: a grant holds a `'static` slice, and Miri would otherwise report that leak. Alias and alignment checks still run. Install it with `rustup component add --toolchain nightly-x86_64-apple-darwin miri`.

A normal `cargo test` runs on the CPU. The CPU does not know that a raw pointer was invalidated by a later write through another reference. The test passes and the bytes look right. Miri tracks each pointer's permission as the test runs and stops at the first use that breaks the rules, with the stack of the test that did it.

For this crate that is the check that matters. `bereg-alloc` is the one place the kernel holds `unsafe`, and the gates are ordinary tests over grants, scopes, and reclaim. Issue 27 is the case Miri is for: the tests are green and the aliasing is still wrong. The same run covers issue 21, a misaligned write of a zero-sized value, which the CPU also ignores.

Miri does not boot the kernel, run Embassy, or see a chip. It runs the host tests. It is slow next to `cargo test`, so it belongs as its own step 1 gate, not in place of the existing ones. It will not catch issue 15, 16, or 17. Those are logic, and the tests have to assert them.
