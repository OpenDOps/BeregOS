# Step 2 process plan

Each substep is done and tested on the Mac before the next one starts. A substep is complete only when every gate listed under it is automated and green. A later substep may not start on a red gate. Step 1 of the [main plan](../implementation-plan.md) stays green throughout. None of these substeps flash a board.

The behavior is [process management](../architecture/process.md). No sockets, no pins, no signature check, no `os.live`. A stacked call needs a reply, so it is not one of these substeps. It ships in [step 4](../implementation-plan.md#step-4-two-calls), after sockets exist. That step is where A calls B through the executor, by a datagram and by a pointer, and where A continues on the time left of the deadline it armed. This step ships the queue that step uses: one FIFO list per board level, the highest level polled first, one sleep deadline that is not moved, the stack switch, and the kill of the image on the CPU. Substeps 3 and 6 built a single list. [Substep 8](#step-8-levels) splits it by level. Images left at level 0 keep the earlier FIFO order. [Substep 9](#step-9-two-budgets) splits the poll budget into a switch budget and a stuck budget.

## Status

Change the status cell when that substep's gates are all green. **Done** means those gates passed. **Not started** means this tree has no code for that substep yet.

| Step | Delivers | Device test | Status |
|---|---|---|---|
| [1. Stack](#step-1-stack) | The top of the grant is the image stack | None | Done |
| [2. ABI](#step-2-abi) | Header, `AppCtx`, vtable of alloc, free, and sleep | None | Done |
| [3. Clock and queue](#step-3-clock-and-queue) | Mock clock, one deadline, fixed ready queue | None | Done |
| [4. Loader](#step-4-loader) | `dlopen`, magic, ABI, grant reserve | None | Done |
| [5. One image](#step-5-one-image) | `app_poll` on that image's stack, sleep and wake | None | Done |
| [6. Two images](#step-6-two-images) | Wake order, alloc and free through the vtable | None | Done |
| [7. Kill](#step-7-kill) | Poll budget, stack restore, reclaim | None | Done |
| [8. Levels](#step-8-levels) | Highest board level first, FIFO inside a level | None | Done |
| [9. Two budgets](#step-9-two-budgets) | Switch budget yields, stuck budget kills | None | Done |

## Contract

These values are fixed for every substep. `schedule` is `sleep`. The kernel stores one deadline per image.

```rust
pub const ABI_VERSION: u16 = 1;
pub const MAGIC: u32 = 0x4F53_5031; // OSP1
pub const STACK_BYTES: usize = 1024;
pub const POLL_BUDGET_US: u64 = 1_000;

#[repr(C)]
pub struct AppHeader {
    pub magic: u32,
    pub abi: u16,
    pub grant_bytes: u32,
    pub entry: extern "C" fn(*mut AppCtx) -> PollStatus,
}

#[repr(C)]
pub struct AppCtx {
    pub id: u32,
    pub vtable: *const Vtable,
    pub future: *mut u8, // bereg-api only. The kernel does not read it.
}

#[repr(i32)]
pub enum PollStatus {
    Ready = 0,
    Pending = 1,
}

#[repr(C)]
pub struct Vtable {
    pub alloc: extern "C" fn(*mut AppCtx, size: u32, align: u32) -> *mut u8,
    pub free: extern "C" fn(*mut AppCtx, *mut u8) -> i32,
    pub sleep: extern "C" fn(*mut AppCtx, us: u32) -> i32,
    pub abi_version: extern "C" fn(*mut AppCtx) -> u16,
}
```

A cdylib exports `OS_APP_HEADER`. The loader calls `header.entry`. The clock is a `u64` in microseconds. `sleep` takes a `u32` duration. The deadline is `now.saturating_add(us as u64)`.

`abi_version` returns the ABI of the kernel that is running. `ABI_VERSION` in the image is the number that image was built for. The header `abi` field carries that same built-for number, and the loader refuses the image when the two differ. A polled image still calls `abi_version` so it reads the kernel, not its own constant. The kernel release string on the inventory is for the operator. The app does not check that string.

`sleep` keeps one deadline:

- No deadline armed, `us == 0`: return `Ready`. Do not arm.
- No deadline armed, `us > 0`: arm `now + us`. Return `Pending` when that time is still ahead.
- A deadline is already armed: do not move it. Return `Ready` and clear it when `now >= deadline`. Otherwise return `Pending`.

`alloc` returns null on `Exhausted`, `TooBig`, `BadLayout`, or `Killed`. `free` returns 0 for a live block of this image and for null. Any other pointer returns -1 and does not change a freelist. A forged `AppCtx` returns null, -1, and -1, and does not arm a deadline.

`app_poll` returns `Ready` when `run` finishes. The executor does not poll that image again and does not reclaim it. `Pending` from `sleep` parks the image and clears the poll budget. Time parked does not count. The sleep deadline and the poll budget are two clocks. This step has no call stack, so a `Pending` here always clears the poll budget. A stacked call keeps the caller's poll budget armed across the callee. That rule is step 4.

The test pool is `ram_bytes = 16384`, `grant_cap = 8192`. A normal image asks for `grant_bytes = 4096` with a slab of 2048. The stack is 1024. The ready queue holds eight ids. The handler does not allocate and does not call `app_poll`. `now >= deadline` is due.

On the Mac the image runs on the test thread, on its own stack, after `setjmp` of the kernel context. Substeps 3 through 6 call `timer_handler` while the image is parked. Substep 7 is the stuck-budget kill: a second thread signals the test thread, and the signal handler calls `timer_handler`. The signal returns into the image when the stuck budget is still ahead. It `longjmp`s when that budget is due. Substep 9 uses the same signal for the switch budget. Images in the substep 7 gates share a level, so the switch budget stays unarmed there.

| Crate | What step 2 adds, and in which substep |
|---|---|
| `bereg-alloc` | Substep 1. `stack_bytes` on `Grant::new`. |
| `bereg-abi` | Substep 2. The types above. |
| `bereg-port-host` | Substep 3. The mock clock. Substep 7. The signal that calls `timer_handler`. |
| `bereg-kernel` | Substep 3. The queue and deadlines. Substep 4. The loader. Substep 5. The stack switch. Substep 7. The stuck budget and reclaim. Substep 8. The level on each image. Substep 9. The switch budget. |
| `bereg-api` | Substep 5. `app_poll` and the sleep future. Substep 6. `GrantBox` drop calls `free`. |

## Step 1. Stack

[Status](#status).

**Adds.** `Grant::new` takes `stack_bytes`. That many bytes at the top of the region are the image stack. The slab is carved from the bottom of what remains. The scope is the tail between the slab and the stack. `stats.stack_bytes` reports the reservation. `alloc` and `alloc_slice` carve the slab only. Every existing call passes `stack_bytes = 0`, which keeps the step 1 layout: no reserved top, slab then scope.

**How it is tested.** `cargo test` in `bereg-alloc`. The test builds a byte region and calls `Grant::new` itself. No kernel, no cdylib, no clock. The step 1 suite is run unchanged apart from the new argument.

### Gates

- `step1_suite_stays_green`. The step 1 tests pass with `stack_bytes = 0`. `stats.stack_bytes` is 0.
- `stack_is_reported`. A grant built with `stack_bytes = 1024` reports that number. The slab and the scope sit under it.
- `alloc_does_not_return_the_stack`. Filling the slab never returns an address in the top 1024 bytes.
- `stack_that_does_not_fit_is_bad_split`. `slab_bytes + stack_bytes` larger than the region returns `BadSplit` and the same slice. The pool is unchanged.

## Step 2. ABI

[Status](#status).

**Adds.** The `bereg-abi` crate, `no_std`, with the types in the contract and nothing else. `Vtable` has `alloc`, `free`, `sleep`, and `abi_version`. There is no loader, no clock, and no `app_poll` body. This crate is what both the kernel and the later cdylibs include, so the field order and the integer values are the binary contract.

**How it is tested.** A unit test reads the constants and the enum discriminants. A compile-fail test is a small crate that names a fourth vtable field, a raw address argument, a socket call, and a pin call. `cargo test` expects that crate not to build. Nothing is executed.

### Gates

- `abi_constants`. `ABI_VERSION` is 1. `MAGIC` is `0x4F53_5031`. `PollStatus::Ready` is 0 and `Pending` is 1.
- `vtable_has_no_raw_memory_entry`. A compile-fail test. The C header contains `alloc`, `free`, `sleep`, and `abi_version` only. Code that asks the vtable for an arbitrary address, a socket call, or a pin call does not build.

## Step 3. Clock and queue

[Status](#status).

**Adds.** `bereg-port-host` gets a mock clock: a `u64` in microseconds, `advance`, and a way to move `now` backward. `bereg-kernel` gets an image record with one optional sleep deadline, `sleep(ctx, us)` implementing the three rules in the contract, and `timer_handler`. The ready queue is a fixed array of eight ids. The handler scans records in registration order, queues each parked image whose deadline is due, and skips an id already queued. A `ctx` the kernel did not issue is rejected. No record is current, because `app_poll` does not exist yet, so the handler never takes the budget path.

**How it is tested.** Tests in `bereg-kernel` build records and call `sleep` and `timer_handler` on the same thread. They read the deadline stored on the record and the order of ids in the queue. The clock moves only when the test says so. Nothing is loaded with `dlopen`.

### Gates

- `sleep_zero_does_not_arm`. `sleep(0)` returns `Ready`. The record has no deadline. The queue stays empty. The clock does not move.
- `second_sleep_call_does_not_move_the_deadline`. `sleep(10_000)` then `sleep(50_000)` on the same record. The deadline stays at 10 ms. At 10 ms the handler queues that id.
- `long_sleep_uses_a_wide_deadline`. `sleep(u32::MAX)` stays parked after the clock advances 1 second. The deadline is `now + us` in `u64`.
- `clock_step_backwards_does_not_wake`. A record sleeps 10 ms. Moving the clock backward by 1 ms does not queue it.
- `duplicate_handler_call_queues_once`. Two handler calls at the same due time leave the id on the queue once.
- `queue_wakes_in_scan_order`. Two records both sleep 10 ms. The one registered first is at the front. The other is behind it.
- `forged_ctx_does_not_arm`. `sleep` with an `AppCtx` the test built itself returns -1. No record's deadline changes. The queue does not gain an id.

## Step 4. Loader

[Status](#status).

**Adds.** `bereg-kernel` loads a cdylib with `dlopen`, finds `OS_APP_HEADER`, and checks magic, `abi == 1`, a non-null entry, and `grant_bytes`. On success it `reserve`s that size from the test pool (`ram_bytes = 16384`, `grant_cap = 8192`) and calls `Grant::new` on a 4096-byte image with a slab of 2048 and a stack of 1024. On failure it unloads the dylib and leaves the pool as it was. The entry function is stored and not called.

**How it is tested.** Fixtures are real cdylibs, one per gate: a valid header, `abi: 99`, a wrong magic, no `OS_APP_HEADER` symbol, and `grant_bytes = 16384`. `cargo test` loads them through the loader. The valid image exports a counter that its entry would increment. The test reads that counter and the pool totals. A rejected load is followed by a check that `reserved_bytes` did not change and that `Grant::new` was not called.

### Gates

- `good_header_reserves_the_grant`. A valid dylib reserves 4096. `stats.stack_bytes` is 1024. `app_poll` is not called.
- `wrong_abi_is_not_polled`. A dylib with `abi: 99` fails the load. A valid image loaded beside it still holds its grant.
- `bad_magic_is_not_polled`. The header magic is not `MAGIC`. Load fails. No grant is reserved.
- `missing_header_is_not_polled`. The dylib has no `OS_APP_HEADER`. Load fails.
- `oversize_grant_is_not_loaded`. The header asks for 16384. `reserve` fails. `Grant::new` is not called. A normal image loaded first still holds its 4096.

## Step 5. One image

[Status](#status).

**Adds.** `bereg-api`, linked into one cdylib. It implements `app_poll`: poll the future stored at `ctx.future`, and return `Pending` or `Ready`. The sleep future calls the vtable `sleep` once per `await` and completes when that call returns `Ready`. `host.abi_version()` calls the vtable and returns the kernel's `u16`. The kernel function returns `ABI_VERSION`. The kernel saves its context with `setjmp`, switches the stack pointer to the top of the image stack, calls `header.entry`, and on return switches back and clears the poll budget. One executor turn pops the front id and makes that call. Nothing is pushed ahead of the queue. There is no second image to call. The test still drives the clock. This substep does not signal the thread and does not reclaim.

**How it is tested.** One cdylib per behavior, loaded by the substep 4 loader. The test calls one executor turn, then reads `PollStatus`, the queue, and an exported report the image fills (the `GrantBox` address and a value written before the `await`). While the image is parked the test advances the mock clock and calls `timer_handler` on the test thread. It records the stack pointer around the call. It does not send the substep 7 signal.

### Gates

- `poll_returns_on_sleep`. The image awaits 10 ms. `app_poll` returns `Pending`. The image is not on the queue. The stack pointer is the kernel's.
- `kernel_stack_survives_pending`. The kernel writes a word on its stack, calls `app_poll`, and reads the same word after `Pending`.
- `timer_wakes_sleep`. Advancing 9 ms leaves the image parked and `app_poll` is not called. The next 1 ms runs `timer_handler`. The image is the next poll. A `GrantBox` stored before the await is readable on the line after it. The continuation returns, and `app_poll` returns `Ready`.
- `sleep_zero_returns_in_the_same_poll`. The image awaits `sleep(0)`. That call returns `Ready`. The image is not queued. `app_poll` returns `Ready` when `run` then ends. The clock stays put.
- `schedule_rearms_after_it_returns`. The image sleeps 10 ms, then sleeps 50 ms. At 20 ms it is still parked. At 60 ms it runs and returns `Ready`.
- `run_ready_is_not_killed`. `run` returns without sleeping. `app_poll` returns `Ready`. The handler does not queue it. A later executor turn does not call it. The grant is still reserved and is not zero.
- `image_reads_the_kernel_abi`. The image calls `abi_version` and writes the `u16` into its report. The test reads 1, the same value as `ABI_VERSION`. The header `abi` on that image is 1. The call does not allocate and does not arm a deadline.

## Step 6. Two images

[Status](#status).

**Adds.** The executor holds two loaded images. `timer_handler` queues only the one whose deadline is due, in load order when both are due. The vtable `alloc` and `free` for an image use that image's grant and no other. `bereg-api` `GrantBox` drop calls `free`. A null `alloc` is `Exhausted`, `TooBig`, or `BadLayout` and does not panic the kernel. The poll budget is armed on entry and cleared on `Pending`, so a parked image is not killed when the clock passes 1 ms. The executor pops the front of the ready queue and does not skip it for a callee. No signal and no `reclaim` yet. A caller that stays at the front while its callee runs is step 4.

**How it is tested.** Two cdylibs are loaded in a chosen order. Sleep tests export a counter the continuation increments, and the test checks which counter moved after each `advance` plus `timer_handler` plus executor turn. Alloc tests use an image that calls `alloc` and `free` and writes the pointer, the alignment, and the `free` return code into its exported report. The test reads that report and the other image's `stats`. The clock still moves only when the test advances it, on the test thread, while both images are parked or after a poll has returned.

### Gates

- `two_images_wake_only_the_sleeper`. A sleeps 10 ms. B sleeps 50 ms. At 10 ms the next poll is A. B stays parked. At 50 ms the next poll is B.
- `equal_deadlines_wake_in_load_order`. A and B both sleep 10 ms. A was loaded first. One handler call queues A then B. Each continuation runs once.
- `executor_idles_when_both_are_parked`. Both images are inside sleep. One executor turn calls no `app_poll`. The clock does not move.
- `parked_image_is_not_killed`. The image sleeps 100 ms. The poll budget is 1 ms. Advancing 50 ms does not reclaim it. `alloc` through its vtable still returns a block.
- `alloc_and_drop_through_the_vtable`. The image allocates a 20-byte box, drops it, and allocates again. The second address equals the first. The block is in that image's grant.
- `size_zero_takes_a_32_byte_block`. `alloc(0, 1)` returns a 32-byte class block. Dropping it returns that block to the freelist.
- `alloc_is_8_aligned`. `alloc(4, 4)` returns a pointer aligned to 8. `alloc(8, 16)` returns null. The used count is unchanged on the failure.
- `free_of_a_stack_address_is_refused`. `free` of an address in the top 1024 returns -1. The stack bytes and the freelist are unchanged.
- `alloc_exhausted_returns_null`. The image fills its slab. The next `alloc` returns null. The other image's sleep still completes.
- `alloc_too_big_returns_null`. `alloc(1501, 1)` returns null. Used counts stay as they were.
- `double_free_is_refused`. The second `free` of a pointer returns -1. The freelist length stays the same. A later `alloc` of that class still succeeds once.
- `free_of_the_other_grant_is_refused`. A passes a pointer that belongs to B. `free` returns -1. B's box is still readable. A's freelist does not contain that address.
- `free_null_is_ok`. `free(null)` returns 0. The freelist is unchanged.

## Step 7. Kill

[Status](#status).

**Adds.** Entering `app_poll` arms `now + POLL_BUDGET_US` and records the current id. That budget is this image's own. `timer_handler`, if that id is current and `now >= poll_deadline`, `longjmp`s to the kernel `setjmp` and does not return into the image. The executor then `reclaim`s that image only. `reclaim` zeroes the region, stack included, and does not run `Drop`. A parked kill removes the id from the queue and `reclaim`s with no `longjmp`. A callee running on the caller's deadline, and the reclaim of that caller with the callee, is step 4. There is no caller id on the stack here. `AppCtx` carries a generation. Kill bumps it, so a saved context no longer frees into a new image loaded under the same id. The Mac stand-in for the IRQ is a second thread that signals the test thread. The signal handler calls `timer_handler` or kill and then either returns or `longjmp`s. It does not call `app_poll`.

**How it is tested.** The spinner cdylib loops without `.await` and holds a `GrantBox` whose `Drop` increments an exported counter. The sleeper is a second cdylib. The test starts the spin on the test thread, and the second thread waits until the test has advanced the clock, then signals. Tests that kill a parked image, or kill one image while the other is the current poll, call kill from that signal handler and check a kernel flag that is set only on the `longjmp` path. After `reclaim` the test reads the region bytes, the `Drop` counter, and the surviving image's grant. `handler_does_not_call_app_poll` wraps the entry the kernel calls and expects the wrap count not to change across the signal.

### Gates

- `tick_while_current_does_not_restart`. The budget for this test is 5 ms. A spins. B sleeps 1 ms. A signal at 1 ms queues B and returns into A's spin. `app_poll` for A has not been entered a second time. A signal at 5 ms abandons A. B's continuation runs once.
- `budget_abandons_a_spin`. A loops with no `.await` and holds a `GrantBox` whose `Drop` increments a counter. B sleeps 5 ms. The signal at 1 ms `longjmp`s to the kernel. A's `Drop` counter is 0. A's region is zero, stack included. At 1 ms B is still parked. At 5 ms B is polled and returns `Ready`.
- `kill_reclaims_a_live_grant`. A holds a `GrantBox` and is inside `poll` on its stack. Kill `longjmp`s, then calls `reclaim`. The `Drop` counter is 0. A's region is zero. B, parked in a 10 ms sleep, still completes at 10 ms.
- `kill_parked_image_skips_stack_restore`. A is inside sleep. Kill reclaims A with no `longjmp`. B is the current poll and still returns `Ready`.
- `kill_during_the_other_poll`. B is inside `app_poll`. A is parked. Kill A. B's poll returns. A's region is zero. B's grant still answers `alloc`.
- `stale_ctx_after_kill_does_not_free_into_the_new_image`. A is killed. C is loaded into the same id. `free` through A's saved `AppCtx` returns -1. C's freelist is unchanged. C's `alloc` still works.
- `handler_does_not_call_app_poll`. A counter around `app_poll` does not move inside `timer_handler`, including the signal that abandons a spin.
- `abandoned_image_is_not_polled_again`. After the budget kill, a handler call and an executor turn do not enter that image. Its id is not on the queue.

`os.live`, pin revoke, and the first-poll rollback are specified in process management and are not gates of this step.

## Step 8. Levels

[Status](#status).

**Adds.** Each image record stores a level. The board sets it. On the Mac the test sets it after load, which is the stand-in for that board value. An image with no level set is level 0. The ready queue is one FIFO list per level. `timer_handler` still appends a due id in registration order and still does not call `app_poll`. The executor polls the front of the highest level that has an id. An id already queued is not added again, at any level. A stacked call, which is polled before every level, stays step 4.

**How it is tested.** Two sleep cdylibs, loaded in a chosen order. The test sets each level before either deadline is due. Each continuation increments its own counter. After one advance, one `timer_handler`, and one executor turn, the test reads which counter moved.

### Gates

- `higher_level_is_polled_first`. A is level 0 and sleeps 10 ms. B is level 1 and sleeps 10 ms. Both become due together. The next poll is B. A's continuation stays 0 until the following turn.
- `same_level_stays_in_load_order`. A and B are both level 1 and both sleep 10 ms. A was loaded first. One handler call queues A then B. Each continuation runs once, A first.
- `lower_level_waits_behind_a_queued_higher_one`. B is level 1 and already queued. A's level is 0 and its deadline then fires. The next poll is still B. A remains queued at level 0.

## Step 9. Two budgets

[Status](#status).

**Adds.** Each image has a stuck budget and a switch budget. The board sets both. On the Mac the test sets them. The stuck budget defaults to `POLL_BUDGET_US`. The switch budget defaults to unset. Both clocks count only while that image is on the CPU. Time parked or preempted counts for neither.

Entering `app_poll` arms the stuck deadline `now + stuck budget`. A higher level queued while this image is on the CPU arms the switch deadline `now + switch budget`. Unset means that higher level waits for `.await`. Zero means the handler runs that level before it returns. A same level, a lower level, or an empty queue leaves the switch deadline unarmed.

The handler does not call `app_poll` for the image already on the CPU. The switch deadline due: the handler leaves that stack in place, pauses the stuck deadline, and the executor polls the higher level. When that poll returns, the kernel returns into the preempted poll and arms the stuck deadline with the time that was left. The future is not copied. `Drop` does not run. The grant is not zeroed. The stuck deadline due: the handler `longjmp`s, and the executor `reclaim`s that image only, as in substep 7. A stacked call still spends the caller's stuck budget and does not use the switch budget. That rule stays step 4.

**How it is tested.** The spinner cdylib loops without `.await`, holds a `GrantBox` whose `Drop` increments a counter, and keeps a word on its stack. The yielding cdylib loops until the test sets a flag, then awaits `sleep`. The higher image is a sleeper at level 1. The test thread runs the spin. A second thread advances the clock and signals. After a preempt the test reads the `Drop` counter, the grant bytes, the stack word, and which continuation ran. After a kill it reads the zeroed grant. Substep 7's kill gates stay on one shared level, so this substep is what arms the switch budget.

### Gates

- `await_inside_the_switch_budget_hands_off`. A is level 0. Its switch budget is 5 ms and its stuck budget is 5 ms. B is level 1 and sleeps 1 ms. A loops until the flag, then awaits `sleep`. The signal at 1 ms queues B and sets the flag. The switch deadline is still ahead, so the handler returns into A. A returns `Pending`. A's `Drop` runs. A's grant is not zero. The next turn is B, and B's continuation runs once.
- `switch_budget_preempts_without_killing`. A is level 0 and spins. Its switch budget is 1 ms and its stuck budget is 5 ms. B is level 1 and sleeps 1 ms. The signal at 1 ms queues B with the switch deadline due. B's continuation runs before the handler returns. A's poll count stays 1. A's `Drop` counter stays 0. A's grant is not zero. The word on A's stack still holds the value A wrote. A later signal at 5 ms of A's own time kills A.
- `switch_budget_zero_runs_on_the_interrupt_return`. The same two images. A's switch budget is 0. The signal that queues B runs B before returning into A. A's poll count stays 1. A's grant is not zero.
- `same_level_waits_for_await`. A and B are both level 0. A's switch budget is 1 ms and its stuck budget is 5 ms. B sleeps 1 ms. The signal at 1 ms queues B and returns into A's spin. B's continuation stays 0. The signal at 5 ms kills A. B's continuation then runs once.
- `lower_level_does_not_arm_the_switch_budget`. A is level 1 and spins. B is level 0 and sleeps 1 ms. A's switch budget is 1 ms. The signal at 1 ms returns into A. B stays queued. The stuck budget at 5 ms kills A, and the following turn is B.
- `no_waiter_ignores_the_switch_budget`. A spins alone. Its switch budget is 1 ms and its stuck budget is 5 ms. The signal at 1 ms returns into the spin. A's grant is not zero. The signal at 5 ms kills A.
- `preempted_time_does_not_count`. A is level 0. Its switch budget is 1 ms and its stuck budget is 5 ms. B is level 1, sleeps 1 ms, then spins until the test releases it. B's stuck budget is 5 ms. The signal at 1 ms preempts A and enters B. While B is on the CPU the clock advances 4 ms, which is still inside B's stuck budget. The test releases B. A resumes. A signal 3 ms into A's resumed spin returns into A. A's on-CPU time is 4 ms, inside the 5 ms stuck budget. A's grant is not zero.
- `stuck_budget_kills_after_resume`. The same preempt. The following signal is at 5 ms of A's own time, preempted time left out. A's `Drop` counter is 0. A's region is zero, stack included. B's grant is not zero. A's id is not on the queue, and a later turn does not enter A.
