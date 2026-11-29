# Heap slots

This is a proposal. It is still open. [Memory](../memory.md) keeps one region per image, reserved in full at install. `alloc` carves that region only. A full slab returns `Exhausted` while unreserved RAM remains in the pool. This page extends that design toward a heap. The first range is reserved at install. Later slab slots are taken from unreserved until the cap.

## Charge

The header's `grant_bytes` is the first range. It holds the stack, the window, the scope, and the initial slab, split as `Grant::new` splits them today. `reserve` of that size runs before `Grant::new`. A header above `grant_cap`, or a pool that cannot hold that one range, fails the install and leaves the pool unchanged.

`grant_cap` is the maximum sum of the first range and every later slot the image holds. The board names `slot_bytes`. A later slot is that size, and it is slab only. `slot_bytes` holds at least one block of the 1500-byte class, the 8-byte header included, aligned to 8. The example descriptor uses 2048.

```toml
ram_bytes = 65536
grant_cap = 8192
slot_bytes = 2048
```

A later slot is charged when `alloc` attaches it. `reserved_bytes` grows by `slot_bytes`. The slot returns to unreserved when it has no live block. The first range stays reserved until kill. An image whose `grant_bytes` already equals `grant_cap` never looks at unreserved. A slot attaches only when it fits entirely under the cap. Bytes left under the cap that are smaller than `slot_bytes` stay unreserved.

## Alloc

`alloc` pops the class freelist, or carves the uncarved prefix, of a slot the image already holds. The initial slab counts as the first of those. When every held slot is short of that class, the kernel attaches one later slot.

| Result | When |
|---|---|
| The block | The sum plus `slot_bytes` is at most `grant_cap`, and the free map has a hole of `slot_bytes`. |
| `TooBig` | The next slot would put the sum above `grant_cap`. |
| `Exhausted` | The sum is under the cap, and no free hole of `slot_bytes` remains. |

Either error leaves the pool and the slots already held as they were. The other image's grant is unchanged. `Drop` returns the block to the freelist of its own slot. The last live block of a later slot returns that slot to the pool. The initial slab stays with the first range.

The slot is linked on the image record before the box is returned. A kill that abandons this poll reclaims a slot the attaching `alloc` already published. The search is bounded by `grant_cap / slot_bytes`. The executor is single-threaded, so the attach takes no lock.

## Bounds

Each later slot is its own from–to. A `GrantBox` names one block in one slot. Two slots the free map placed next to each other stay two ranges. A pointer from the first is inside the first block only.

The stack, the scope bump, and the transport window stay in the first range. They do not move to a later slot. A lend still delays reclaim of the owner until the callee's poll returns. Later slots of that owner are reclaimed with the first range.

The list of slots is a fixed array on the image record, in kernel memory. Its length is bounded by `grant_cap / slot_bytes`. The list is not stored in the grant.

## The free map

`RamPool` keeps the byte totals and gains a map of free holes. The first range needs one hole of `grant_bytes`. A later slot needs one hole of `slot_bytes`. Releasing a slot returns that hole. Adjacent free holes coalesce, so a returned slot can become part of a first range for a later install.

An install still requires a contiguous first range. Free bytes that exist only as holes smaller than `grant_bytes` fail that install with `Exhausted`. A running image can still attach a `slot_bytes` hole out of what remains.

## Scenario

The descriptor has `ram_bytes` 65536, `grant_cap` 8192, and `slot_bytes` 2048. Nothing is installed.

The camera header asks for `grant_bytes` 4096. `reserve` takes 4096. Unreserved is 61440. The camera fills its initial slab. The next `alloc` attaches one slot. Reserved is 6144. The camera sum is 6144, under the cap. One more slot reaches 8192. The slot after that is `TooBig`, and unreserved RAM stays where it is.

The sensor header asks for 8192 while the camera holds 6144. Unreserved is 59392, so the sensor's first range is reserved. The camera's held slots stay. When unreserved then falls below 2048, the camera's next `alloc` returns `Exhausted`. The sensor's boxes stay. The camera was under its cap.

Dropping the last box in the camera's later slot returns 2048 to unreserved. The first range stays 4096. Kill of the camera zeroes the first range and every slot still on the list, and releases each. The sensor grant is not zeroed.

## Reports

`grant_stats` keeps the first-range counters and adds the later-slot count, the bytes held in those slots, and the cap. `device_memory` counts first ranges and held slots in `reserved_bytes`. `image_memory` includes the later slots in the bytes in use. An image still has no call that returns another image's slots.

## What this does not do

This does not grow the stack, the scope, or the window. This does not return the first range while the image is installed. This does not let a slot cross `grant_cap`, and it does not share a slot between images. This does not replace the size classes with a coalescing heap inside a slot. `alloc` stays a freelist pop or a carve. This does not change the packet pool. This does not add page tables, and it does not add an MPU region per slot.

`Exhausted` on a later slot means the pool had no hole of `slot_bytes` while this image was under the cap. A full initial slab, with room under the cap and a free hole, attaches a slot and returns the block.
