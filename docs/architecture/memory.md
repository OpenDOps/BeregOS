# Memory management

An image receives one grant when it is installed. The header's `grant_bytes`, capped by the board descriptor, is the size. `alloc` carves that region only. A full grant returns `Exhausted`. It does not borrow from another grant or from RAM the loader has not handed out.

The stack sits at the top of the grant. The slab and the scope sit under it. `GrantBox` returns its block by `Drop`. There is no `free` call and no map from address to owner. Kill zeroes the region and does not run those destructors. [Kill and reclaim](../step1/findings.md#kill-and-reclaim).

This is the public surface of `bereg-alloc`. There is no global heap and no socket pool. Callers in step 1 are the Mac tests. Later, the loader calls `Grant::new` when a slot becomes active, and app code reaches `alloc` through `bereg-api`. The review of this surface is in [findings](../step1/findings.md).

Blocks come in five classes: 32, 64, 128, 256, and 1500 bytes. Every block is aligned to 8 bytes. A request larger than 1500, or a type whose alignment is greater than 8, does not get a block.

## Scenario

The board descriptor gives the loader a grant pool of 65536 bytes and a cap of 8192. Nothing is installed. `device_memory` reads `ram` 65536, `reserved` 0, `unreserved` 65536.

The camera header asks for `grant_bytes` 8192. That is at the cap and under the unreserved remainder, so `reserve` takes 8192. `Grant::new` splits that region into the slab and the scope tail. The pool now reads `reserved` 8192, `unreserved` 57344. The camera image can read those totals. It can also read `grant_stats` for its own region. It has no call that returns another image's blocks.

Inside one `poll` the camera keeps the last motion datagram across the next `.await`, and it formats a status line that dies when the poll returns.

```rust
// 16 bytes: yaw, pitch, roll, zoom. Smallest class is 32.
// The other 12 bytes of the class stay padding. The block's stride is 40:
// the 8-byte header plus that class.
let held = grant.alloc(cmd)?;

let mut scratch = grant.scope()?;
let line = scratch.alloc_slice(64)?;
// write the status line into line, hand the bytes to the log, then
// drop the scope. The bump returns to the start of the tail.
// `held` is still the only live box.
drop(scratch);
```

`grant_stats` after that drop: one live block in the 32-byte class, `slab_used_bytes` 40, `scope_used_bytes` 0. Replacing `held` runs `Drop`, and the 32-byte block goes back on that class freelist. `reserved` stays 8192. Dropping a box returns a block to this grant. It does not return bytes to the pool.

The camera reads `device_memory` again before a later install and sees 57344 unreserved. That figure is what the loader can give the next image. Filling this slab still returns `Exhausted` while that remainder is large. The running grant does not grow.

The sensor header also asks for 8192. `reserve` succeeds, and a second `Grant::new` builds a grant on a different region. Sensor `alloc` pops sensor's freelist. Camera `grant_stats` is unchanged. The inventory calls `image_memory` on each grant and prints both lines. The camera image never receives the sensor line.

A header that asks for 16384 fails `reserve` with `TooBig`, because it is above `grant_cap`. A header that asks for 8192 when only 4096 remains unreserved fails with `Exhausted`. Either failure leaves the pool as it was, and the loader does not call `Grant::new`.

Kill of the camera abandons that image's stack. `reclaim` zeroes the 8192-byte region and does not run `Drop` on `held`. `release(8192)` puts those bytes back in `unreserved`. The sensor grant keeps its boxes and keeps being polled.

```rust
pub const CLASSES: [usize; 5] = [32, 64, 128, 256, 1500];

pub enum AllocError {
    Exhausted, // this grant has no block of that class left
    TooBig,    // the request is larger than 1500 bytes, or the region is above grant_cap
    BadLayout, // the type is larger than 1500 or aligned past 8
    BadSplit,  // Grant::new was given a slab length the region cannot hold
    ScopeOpen, // a scope guard is already open on this grant
    Killed,    // a scope buffer was used after reset, or a block header had a class outside 0..5
}
```

## Who calls what

| Function | Who calls it | When |
|---|---|---|
| `RamPool::reserve` | The loader | Before `Grant::new`. Fails with `TooBig` or `Exhausted` and leaves the pool unchanged. |
| `Grant::new` | The loader, or a test | The slot is active and its RAM region is reserved. |
| `Grant::alloc` | The app | It needs an owned value that outlives this `poll`. |
| `Grant::alloc_slice` | The app | It needs an owned byte buffer, such as a future `recv` destination. |
| `GrantBox` `Drop` | The compiler | The owner goes out of scope or is replaced. |
| `Grant::scope` | The app | Scratch for this `poll` only. A second call fails with `ScopeOpen` until the guard drops. |
| `Scope::alloc` / `alloc_slice` | The app | It fills that scratch space. |
| `Scope::reset` | The app, at the end of the scratch work | The scratch bytes should be reusable now. Takes `&mut self`, so a live buffer cannot be held across it. |
| `Scope` `Drop` | The compiler | The scope value itself ends. Same rewind as `reset`, then the grant accepts a new scope. |
| `Grant::into_region` | The loader | Every box is dropped and no scope is open. The original slice comes back. |
| `Grant::reclaim` | The loader, on kill | `unsafe`. The image stack is already abandoned. The slice is zeroed and returned. Destructors of forgotten boxes are not run. |
| `RamPool::release` | The loader | After `reclaim` or `into_region`, with the same size that was reserved. |
| `Grant::stats` | The app, through `bereg-api` `grant_stats` once the vtable exists. Step 1 tests call it on the grant. | That grant only. |
| `RamPool::device_memory` | The kernel. `bereg-api` `device_memory` exposes the same totals to every image. | Pool size, reserved, unreserved. Packet fields stay zero until sockets exist. |
| `RamPool::image_memory` | The kernel inventory. Not a vtable entry. | One image's grant size and bytes in use. |

## Grant

```rust
impl Grant {
    pub fn new(
        region: &'static mut [u8],
        slab_bytes: usize,
        stack_bytes: usize,
        window_bytes: usize,
    ) -> Result<Grant, (AllocError, &'static mut [u8])>;

    pub fn alloc<'a, T>(&'a self, value: T) -> Result<GrantBox<'a, T>, AllocError>;

    pub fn alloc_slice<'a>(&'a self, len: usize) -> Result<GrantBox<'a, [u8]>, AllocError>;

    pub fn scope(&self) -> Result<Scope<'_>, AllocError>;

    pub fn is_killed(&self) -> bool;

    pub fn into_region(self) -> Result<&'static mut [u8], Grant>;

    pub unsafe fn reclaim(self) -> &'static mut [u8];

    pub fn stats(&self) -> GrantStats;
}
```

`Grant::new` reserves `stack_bytes` at the top of `region` and `window_bytes` between the scope and that stack. `stack_bytes = 0` leaves no reserved top. `window_bytes = 0` leaves no window. Under that, the first `slab_bytes` are the slab and the rest is the scope bump. It zeroes the alignment prefix and the scope tail. The slab and the stack are left as they were until a block is carved, and that carve zeroes the block once. It builds an empty freelist for each class and sets the bump pointer to the start of the tail. Nothing is allocated yet. `BadSplit` is returned, together with the same slice, when `slab_bytes` plus `window_bytes` plus `stack_bytes` does not fit under the alignment prefix. That failure does not zero the slice, because the install did not happen. The loader uses this once per installed app. The grant stores that slice, including the alignment prefix. `region` must be the only mutable alias of those bytes. A second `Grant::new` on an alias of the same slice shares the slab. The loader never builds two grants on one slot. Dropping the `Grant` by itself does not return the region.

`into_region` gives the slice back when every `GrantBox` has been dropped, no scope is open, and the grant is not killed. A forgotten box or a forgotten scope keeps the grant. `reclaim` is the kill path. It is `unsafe`: the caller must have abandoned every box, scope, and pointer from this grant. It zeroes the slice and returns it without running those destructors. `is_killed` is what the executor checks before that call.

`Grant::alloc` is how an app keeps a value across awaits. It takes `value` by move. It computes `size_of::<T>()`, picks the smallest class that fits, and pops that class freelist. If the freelist is empty it carves a fresh block from the unused slab prefix. It moves `value` into the block and returns a `GrantBox` pointing at it. A second object is not created from the unused tail of the class. A 20-byte request occupies a 32-byte block, and the other 12 bytes stay padding.

`Grant::alloc_slice` does the same for raw bytes. It picks the class for `len` and records `len` as the visible length. A block just carved from the slab was already zeroed. A block popped from the freelist is zeroed again for the whole class, so a recycled `recv` buffer does not carry the previous packet. The caller reads and writes only `len` bytes. `as_bytes_mut` is that length and no more. `capacity` reports the class size so tests can see the round-up. There is no spare byte between that payload and the next block's header. A write of `capacity` bytes fills the payload. A write past `len` is outside this API.

Both allocators return `Err(AllocError::Exhausted)` when the freelist is empty and the slab prefix has no room for another block of that class. They do not look at any other grant. They return `Err(AllocError::TooBig)` or `BadLayout` before touching the freelist.

Several `GrantBox` values can be alive at once. The freelist uses interior mutability and this step is single-threaded, so `alloc` takes `&self` and does not take a lock.

## GrantBox

```rust
impl<'a, T> GrantBox<'a, T> {
    pub fn get(&self) -> &T;
    pub fn get_mut(&mut self) -> &mut T;
}

impl<'a> GrantBox<'a, [u8]> {
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn capacity(&self) -> usize;
    pub fn as_bytes(&self) -> &[u8];       // length is len(), not capacity()
    pub fn as_bytes_mut(&mut self) -> &mut [u8];
}
```

`get` and `get_mut` are the normal reads and writes. `as_bytes` is the slice an app will later pass to `send`. `len` is what the caller asked for. `capacity` is the class size, including padding the caller must not treat as a second allocation.

`GrantBox` is not `Copy` and not `Clone`. Moving it transfers the only owner. `Drop` reads the class stored in the block header, pushes that block onto that class freelist, and forgets the pointer. The header is 8 bytes at the front of the block, so the payload stays 8-aligned on a 32-bit chip and on the 64-bit host. The class sizes above are the usable payload, not the header. After `Drop`, a new `alloc` of the same class may return the same address. That is the reuse the step 1 gate checks.

There is no public `free`. A test that needs the block back drops the box.

## Scope

```rust
impl Scope {
    pub fn alloc<T>(&self, value: T) -> Result<ScopeBuf<'_, T>, AllocError>;
    pub fn alloc_slice(&self, len: usize) -> Result<ScopeBuf<'_, [u8]>, AllocError>;
    pub fn reset(&mut self);
}

impl<'a, T> ScopeBuf<'a, T> {
    pub fn get(&self) -> Result<&T, AllocError>;
    pub fn get_mut(&mut self) -> Result<&mut T, AllocError>;
}

impl<'a> ScopeBuf<'a, [u8]> {
    pub fn get(&self) -> Result<&[u8], AllocError>;
    pub fn get_mut(&mut self) -> Result<&mut [u8], AllocError>;
}
```

`Scope::alloc_slice` accepts at most 1500 bytes. The bump does not use size classes; the cap keeps `align_up` in range. `Grant::scope` returns a guard over the bump that sits in the tail. A second call while that guard is open, including when the guard was forgotten, returns `ScopeOpen`. The first call in a generation places `value` or `len` bytes at the current pointer, advances the pointer, and returns a `ScopeBuf` that borrows the scope. The pointer only moves forward. A `len` of 0 returns an empty dangling slice and does not move the pointer, so it does not share an address with the next real scratch buffer. `ScopeBuf` does not implement a free. Its `Drop` does not move the pointer back, so forgetting the buf and dropping it have the same effect on the bump: none.

`reset` takes `&mut self`. It zeroes the tail bytes the bump had used, sets the pointer back to the start of the tail, and bumps a generation counter. The next `alloc` returns that start address again. A live `ScopeBuf` borrows the scope, so `reset` does not compile while the buffer, or a reference taken from it, is still held. The gate that "does not drop them individually" is `mem::forget` on the three bufs, then `reset`. Forgetting ends those borrows. The bump rewinds even though `Drop` never ran for those bufs. A `get` whose generation does not match returns `Killed` and sets the grant killed. It does not panic. Further allocs on that grant return `Killed`. The executor sees `is_killed` and calls `reclaim`. Other grants keep running.

`Drop` of `Scope` itself calls `reset` and clears the open flag, so leaving a scope without an explicit reset still returns the tail to the start for the next `scope` use. `alloc` on a scope that has no tail left returns `Exhausted`. It does not carve a slab block.

## Reports

Counters return numbers. They do not return a pointer, a freelist, or another grant's blocks. A running `alloc` still draws only on its own grant. Unreserved device RAM is what the loader can give the next install. A running image cannot grow its grant from that remainder.

```rust
pub struct GrantStats {
    pub region_bytes: u32,
    pub stack_bytes: u32,
    pub slab_bytes: u32,
    pub slab_used_bytes: u32,  // live blocks, stride of each class
    pub slab_free_bytes: u32,  // freelist blocks, plus uncarved bytes when they can hold a class
    pub scope_bytes: u32,
    pub scope_used_bytes: u32,
    pub window_bytes: u32,         // the span between the scope and the stack. 0 when the header lends nothing
    pub lent_bytes: u32,           // that span while a lend is in progress, otherwise 0
    pub used_blocks: [u16; 5],     // live boxes, one count per class
    pub freelist_blocks: [u16; 5], // free blocks already carved, per class
    pub uncarved_bytes: u32,       // slab prefix not yet made into a block
}

pub struct DeviceMemory {
    pub ram_bytes: u32,         // the descriptor's grant pool
    pub reserved_bytes: u32,    // sum of regions reserve is holding
    pub unreserved_bytes: u32,
    // Zero until observability fills the packet pool.
    pub packet_bytes: u32,
    pub packet_used_bytes: u32,
    pub packet_free_bytes: u32,
}

pub struct ImageMemory {
    pub grant_bytes: u32,
    pub slab_used_bytes: u32,
    pub scope_used_bytes: u32,
}

impl RamPool {
    pub fn new(ram_bytes: u32, grant_cap: u32) -> RamPool;
    pub fn reserve(&mut self, region_bytes: u32) -> Result<Reservation, AllocError>;
    pub fn release(&mut self, reservation: Reservation);
    pub fn device_memory(&self) -> DeviceMemory;
    pub fn image_memory(grant: &Grant) -> ImageMemory;
}
```

| Function | Who calls it | What it returns |
|---|---|---|
| `Grant::stats` | The app, through `bereg-api` `grant_stats` once the vtable exists. Step 1 tests call it on the grant. | That grant only. |
| `RamPool::device_memory` | The kernel. `bereg-api` `device_memory` exposes the same totals to every image. | Pool size, reserved, unreserved, and later the packet pool. No per-image split. |
| `RamPool::image_memory` | The kernel inventory. Not a vtable entry. | One image's grant size and bytes in use. |

`slab_used_bytes` is the sum of the live blocks. A live block is its stride: the 8-byte header, the class, and the alignment pad that sits before the next block. For the 32, 64, 128, and 256 classes that pad is zero, so the stride is the header plus the class. `slab_free_bytes` is the freelist blocks plus `uncarved_bytes` when that prefix can hold the smallest class (stride 40). A shorter remainder counts as zero free. `region_bytes` is the slice length after the alignment prefix, including the stack. `freelist_blocks[i]` is how many carved blocks of that class are waiting. `uncarved_bytes` is the prefix those classes still share, so it is not five independent free pools. `scope_used_bytes` is the bump. `stack_bytes` is the reservation at the top. It is not free for `alloc`. A caller that passes 0 gets the layout with no stack. `window_bytes` is the span between the scope and the stack. `lent_bytes` is that length while a lend is in progress, and 0 otherwise. A caller that passes `window_bytes` 0 gets the layout with no window.

`reserve` runs before `Grant::new`. `TooBig` means `region_bytes` is above `grant_cap`. `Exhausted` means the unreserved remainder is smaller than `region_bytes`. Either error leaves the pool unchanged, and the loader does not call `Grant::new`. `release` consumes the `Reservation` from `reserve`, so a second release does not compile. The loader calls it after `reclaim` or `into_region`. Dropping a `GrantBox` does not change `reserved_bytes`.

`device_memory` counts the board pool from the descriptor, not the whole chip and not the kernel's `.data` and `.bss`. The packet fields stay zero until [observability](observability.md) fills them. The struct has no per-image field. `image_memory` is how the inventory prints one image: the grant size plus the slab and scope bytes in use. An app has no call that returns another image's `GrantStats`.

Publishing `grant_stats` and `device_memory` on the vtable, and printing `image_memory` in the inventory, are that same observability step.

## A transport window

The size classes stop at 1500. A frame does not become another class, and it is not copied into the other grant. The owner's header names `window_bytes`. `Grant::new` reserves that span in the region, between the scope and the stack: slab, scope, window, stack. `window_bytes = 0` is the layout this step already builds. A slab, a window, and a stack that do not fit is `BadSplit`, and the pool is unchanged.

The transport window is memory in the caller's grant. It is one span. It is not a freelist block and not a scope bump. `alloc` does not return a pointer into it. The owner fills it, and a [stacked call](process.md#a-transport-window) passes a pointer and a length to the receiver's poll. The receiver writes the response into that same span and sets the last byte. Returning from `app_poll` resumes the caller. The receiver does not call a wake. The pointer is not stored in the receiver's future. The receiver's `slab_used_bytes` stays where it was. The pool's `reserved` stays where it was, because both images already hold their grants.

`grant_stats` on the owner reports `window_bytes`. While the lend is in progress it also reports that length as lent. The driver's stats do not. `image_memory` for the owner includes the window, because the window is part of that grant. A socket send larger than 1500 is `TooBig`. Those bytes never enter the packet pool.

The owner grant is not reclaimed while the window is lent. A kill that arrives during the driver's poll runs when that poll returns, or when the driver is reclaimed first. Reclaim then zeroes the window with the rest of the owner region. A driver kill zeroes the driver region only. The window remains, and the completion word at the end of the span is what tells the owner whether the body is a result.

## What this step leaves out

`Packet`, socket rings, `try_send`, the host vtable, and the window are not in this API. An app cannot ask for memory by a raw address. Two grants created from two regions cannot see each other's freelists, because each freelist is stored inside its own region. `Grant::stats` does not change that. Step 1 passes `window_bytes = 0`. Reserving the span and lending it are the [step 4 plan](../step4/plan.md).

This is step 1 of the [implementation plan](../implementation-plan.md). The gates have passed.

## Related

- [A transport window](process.md#a-transport-window)
- [Findings](../step1/findings.md)
- [Kill and reclaim](../step1/findings.md#kill-and-reclaim)
- [Observability](observability.md)
- [Step 1. Memory](../implementation-plan.md#step-1-memory)
- [Step 4 plan](../step4/plan.md)
- [Heap slots](proposals/heap-slots.md) is still open. Later slab slots would come from unreserved up to `grant_cap`.
