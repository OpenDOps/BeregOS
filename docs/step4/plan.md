# Step 4 two calls plan

Each substep is done and tested on the Mac before the next one starts. A substep is complete only when every gate listed under it is automated and green. A later substep may not start on a red gate. Steps 1, 2, and 3 of the [main plan](../implementation-plan.md) stay green throughout. None of these substeps flash a board.

The behavior is the [stacked call](../architecture/process.md#stacked-call) and [a transport window](../architecture/process.md#a-transport-window). The socket reply is [sockets](../sockets.md) and [architecture/sockets.md](../architecture/sockets.md). The ready queue, the levels, and the two budgets are the [step 2 plan](../step2/plan.md). The packet pool, the copy, and the sender id are the [step 3 plan](../step3/plan.md). This step is where a poll that sends and then awaits the reply runs the waiter before that queue, on the sender's deadline, and where a span above a datagram is lent as a pointer and a length. Pin revoke stays the [step 5 plan](../step5/plan.md). `kind`, `protocol`, `binding`, and `capabilities` stay [step 6](../implementation-plan.md#step-6-apps-management).

## Status

Change the status cell when that substep's gates are all green. **Done** means those gates passed. **Not started** means this tree has no code for that substep yet.

| Step | Delivers | Device test | Status |
|---|---|---|---|
| [1. Call stack](#step-1-call-stack) | One turn polls B, then A, and leaves C queued | None | Done |
| [2. Copy](#step-2-copy) | The reply bytes, in A's grant, and the packet back in the pool | None | Done |
| [3. Named reply](#step-3-named-reply) | The reply names A's id. The other waiter stays parked | None | Done |
| [4. Shared deadline](#step-4-shared-deadline) | B spends A's deadline. A blown budget follows where the poll is | None | Done |
| [5. No push](#step-5-no-push) | A cycle, a queued waiter, `try_send`, an empty reply, and a higher-level socket wake | None | Done |
| [6. Window](#step-6-window) | The span between the scope and the stack | None | Done |
| [7. Lend](#step-7-lend) | ABI 3, the header field, one vtable call | None | Done |
| [8. Pointer call](#step-8-pointer-call) | The same span, B before the queue, no packet | None | Done |
| [9. Lend edges](#step-9-lend-edges) | A missing completion, a caller, the pointer dropped | None | Done |
| [10. Blown deadline](#step-10-blown-deadline) | The image on the CPU and the caller that armed it | None | Done |
| [11. Deeper chain](#step-11-deeper-chain) | The middle caller resumes on its own budget | None | Done |

## Contract

These values stay as they were. The test pool is `ram_bytes = 16384`, `grant_cap = 8192`. A normal image asks for `grant_bytes = 4096` with a slab of 2048 and a stack of 1024. The packet pool holds 8 packets of 1500 bytes. The sockets in these tests open at depth 4. The ready queue holds eight ids. The call stack holds eight caller ids. Default level is 0. The stuck budget defaults to `POLL_BUDGET_US` from [step 2](../step2/plan.md). The test sets a budget the way [substep 9](../step2/plan.md#step-9-two-budgets) does.

`ABI_VERSION` was 2 in [step 3](../step3/plan.md). The lend entry is the change.

```rust
pub const ABI_VERSION: u16 = 3;

#[repr(C)]
pub struct AppHeader {
    pub magic: u32,
    pub abi: u16,
    pub grant_bytes: u32,
    pub window_bytes: u32,
    pub entry: extern "C" fn(*mut AppCtx) -> PollStatus,
}

#[repr(C)]
pub struct LendSpan {
    pub ptr: *mut u8,
    pub len: u32,
}

// The step 3 fields stay in front: alloc, free, sleep, abi_version, open, send, recv, close.
#[repr(C)]
pub struct Vtable {
    pub lend: extern "C" fn(*mut AppCtx, len: u32, out: *mut LendSpan) -> i32,
}
```

`window_bytes = 0` is the layout from step 2: slab, scope, stack. A non-zero transport window sits between the scope and the stack: slab, scope, window, stack. It is memory in the caller's grant. The stacked call passes a pointer and a length. The receiver writes the response into that same span and sets the last byte. The canary is the byte after the window. The pointer gates use a 16-byte window.

The receiver does not call a wake. Returning from `app_poll` resumes the caller. The executor polls the caller next and drops the pointer. The caller reads the last byte on that poll. A last byte left unset parks the caller, and the bytes stay as the caller wrote them.

`lend` is the one vtable call.

- The owner asks for `len` bytes. `len` above `window_bytes` returns -1, leaves `out` unchanged, and does not enter the callee. The canary is not read.
- `len` that fits returns `Pending`. `app_poll` returns `Pending`. The executor pushes the owner and polls the waiter.
- The callee asks for `len` bytes of the span the executor holds. `len` that fits returns 0 and writes that pointer and that length. This poll holds no lend: the call returns -1 and writes a null span, `ptr` null and `len` 0. `len` above the held span returns -1, leaves `out` unchanged, and does not read the canary.

The command socket is `"motion.command"`. The reply socket is `"motion.status"`. The kernel stamps the sender id, as in step 3. A reply names that id.

The executor pushes a call when all of these hold. The sender is the image on the CPU. This poll has sent one datagram, or has awaited a lend whose length fits, and the next future returns `Pending`. The waiter is parked and is not on the ready queue. The waiter is not already on the call stack. The current image counts as on the stack. The sender is an image poll. `try_send` appends and does not push. A send whose poll returns before a reply `recv` appends, which is the step 3 wake.

The frame stores the caller id. The stuck deadline armed when that caller entered `app_poll` stays the live deadline while the waiter runs and while the caller runs again. The resume leaves that value in place. The waiter is polled next, on its own stack, ahead of every level. The waiter does not arm a stuck budget. The switch budget stays unarmed for this call, including the caller's resume. A higher level already queued waits until the stack is empty. When the waiter's `app_poll` returns `Pending`, the caller is next, ahead of the queue. The time left is `deadline - now`. Time the waiter spends on the CPU counts. Each future stays in its own grant and is updated in place. The executor does not copy a future.

A reply datagram in the ring is copied into the caller on that poll. An empty reply ring makes the resumed `recv` return `Pending` again. The caller parks, and the deadline is cleared. The executor then resumes the next caller on the stack. An empty stack polls the highest level that has an id.

A higher-level image parked on a socket stays parked until a datagram arrives. `try_send` appends it at its level. That is the wake a network packet will use. Before the call is pushed, a due switch budget polls that image, and the time it spends is added to the stuck deadline. After the call is pushed, the same `try_send` leaves it queued through the callee and through the caller's resume. The next turn, with the call stack empty, polls that higher level before a level-0 image.

A cycle is not pushed. The datagram stays in the ring, and the sender's reply `recv` parks. The caller already on the stack continues on the time left. A waiter already in the ready queue stays a single entry, and the caller parks.

A lend whose waiter is already on the call stack is not pushed. The owner's poll parks, and the waiter is appended if it is not already queued. The pop resumes that caller on the time left and removes that queue entry, so the caller runs once. The executor holds no pointer after that park.

The owner parks when the callee returns without writing the completion byte. The window bytes stay where the owner wrote them. That is the empty reply ring, for a pointer.

Before the call is pushed, the poll is an ordinary poll. The switch deadline is armed when this image has a switch budget and a higher level is queued. Time spent in that higher image is added to the stuck deadline. The call that follows spends the deadline after those gaps. Two preempts add both gaps. The future stays in the grant across each preempt. When the stuck deadline and the switch deadline are both due, the stuck deadline wins and the higher image is not polled inside the handler. The stuck deadline due before a send reclaims the sender only. A send already deferred is flushed before that reclaim, so the waiter is queued and the datagram stays in the ring. The call is not pushed.

After the call is pushed, the stuck deadline due reclaims the image on the CPU and the caller that armed the deadline. `Drop` does not run. Both grants are zero, and the window is zero with the owner grant. A caller id still on the stack is popped and appended at its level. Its next poll arms its own stuck budget. A datagram already in the ring stays there for that `recv`. During the caller's resume, after the reply has been copied, the frame is already popped. The stuck deadline due reclaims the caller and leaves the callee parked. A kill of the callee alone zeroes the callee grant and leaves the owner window in place. The owner is the next poll, on the time left, and reads the completion byte the callee wrote.

The mock clock and the signal that calls `timer_handler` are the ones from step 2. The handler does not call `app_poll`.

| Crate | What step 4 adds, and in which substep |
|---|---|
| `bereg-alloc` | Substep 6. `window_bytes` on `Grant::new`. `window_bytes` and `lent_bytes` on `GrantStats`. |
| `bereg-abi` | Substep 7. `ABI_VERSION` 3, `window_bytes` on the header, `lend`. |
| `bereg-api` | Substep 1. The reply await after a send. Substep 7. The lend await and the span read. |
| `bereg-kernel` | Substep 1. The call stack. Substep 4. The shared deadline, and a blown budget at each position in the call. Substep 5. The refusals, and a higher-level image woken by `try_send`. Substep 7. The loader passes `window_bytes`. Substep 8. The pointer, the length, and the callee id. Substep 10. Reclaim of the caller with the callee on the lend. Substep 11. The middle id. |

## Step 1. Call stack

[Status](#status).

**Adds.** The executor keeps the call stack from the contract. A is on the CPU, sends one datagram on `"motion.command"`, and awaits `"motion.status"`. B is parked on `recv` of the command and is not queued. One executor turn polls B, then A. C is already at the front of the ready queue. C stays there. The step 3 append path is what a send uses when this poll does not await a reply.

**How it is tested.** Three cdylibs, loaded by the step 2 loader. C is queued before the turn. Each image exports a poll count. The test runs one executor turn and reads the order of entry and the queue. The test does not call B's entry.

### Gates

- `socket_call_runs_b_before_the_queue`. C is queued. A awaits the reply. The next poll the executor makes is B, then A. C is still the front of the ready queue and its poll count is 0.

## Step 2. Copy

[Status](#status).

**Adds.** B's recv buffer is a copy. Its address is not the address A sent from. B sends the reply with destination A's id. A's following poll in this same turn reads those bytes. Both packets are back in the pool. A word A wrote in its grant before the await is the word the resumed poll reads.

**How it is tested.** The pair from substep 1. A exports the send address and a word stored before the await. B exports the recv address. After B has copied, A writes the send buffer again. The test reads B's buffer, A's reply buffer, the word, and the free count.

### Gates

- `socket_call_copies`. The address of A's send buffer is not the address of B's recv buffer. Writing A's buffer after the send leaves B's bytes unchanged. B's reply bytes are what A's following poll reads. The free count is 8. The word A stored before the await is unchanged.

## Step 3. Named reply

[Status](#status).

**Adds.** A second image is parked on `"motion.status"`. The reply names A's id, so that image stays parked. A's poll receives the reply. The command copy and the free count stay as in substep 2.

**How it is tested.** Four cdylibs. C is queued. D is parked on the reply socket. B's reply names the id the loader assigned A. The test reads D's poll count, A's buffer, and C's poll count.

### Gates

- `reply_wakes_the_caller`. D is parked on the reply socket. The reply names A's id. D's poll count stays 0. A's poll receives the reply. C's poll count stays 0.

## Step 4. Shared deadline

[Status](#status).

**Adds.** Entering A's `app_poll` arms A's stuck deadline. That live value stays armed while B runs and while A runs again. B does not arm a budget. The resume does not arm one. The call frame holds A's id and no saved deadline. The switch deadline stays unarmed for the whole call, including when a higher level is already queued and A's switch budget is 0. When A is entered again the deadline is that same value. The time left is `deadline - now`. The 1 ms B spends counts. A's future stays in A's grant.

Before that push, the poll is an ordinary poll from step 2. The stuck deadline due reclaims A. A's `Drop` does not run. A send already copied into the ring is flushed, and B is queued with it. A's switch budget is live in this part of the poll. C, at a higher level, preempts when that budget is due and the stuck budget is still ahead. A's stack stays, A's future stays, and the stuck deadline moves forward by the time C spends. Two such preempts add both gaps. The call that then runs spends that deadline. A signal past both deadlines reclaims A. C is not polled inside that handler.

Once the call is pushed, the switch deadline stays unarmed. A signal during B that is past the switch budget and inside the stuck budget returns into B. The same signal during A's resume, after the reply is copied, returns into A. C waits until A returns. The stuck deadline due during B reclaims B and A. The stuck deadline due during A's resume reclaims A and leaves B parked. The socket path of that reclaim is this substep. The lend path stays [substep 10](#step-10-blown-deadline).

```mermaid
sequenceDiagram
  participant C as C, level 1
  participant A as A
  participant E as Executor
  participant Cmd as motion.command
  participant B as B
  participant St as motion.status

  Note over E: now 0 ms, deadline 5 ms, switch unarmed
  E->>A: app_poll, arm the stuck deadline
  A->>Cmd: send the command datagram
  A->>St: recv returns Pending
  Note over A: future stays in A's grant
  Note over E: frame holds A's id
  E->>B: app_poll on B's stack, ahead of C
  Note over B: clock moves to 1 ms, deadline still 5 ms
  Note over B: handler returns into B
  Cmd-->>B: command copied into B's grant
  B->>St: reply datagram, destination A's id
  B->>Cmd: recv returns Pending
  Note over B: future stays in B's grant
  E->>A: app_poll again, deadline left armed
  St-->>A: reply copied into A's grant
  Note over A: deadline still 5 ms, time left 4 ms
  Note over A: same future in A's grant
  Note over C: poll count stays 0
```

**How it is tested.** A's stuck budget is 5 ms. C is level 1. The test thread runs the turn. A second thread advances the clock and signals. The signal handler calls `timer_handler`. On the happy path A's switch budget is 0, C is already queued, and the signal at 1 ms sets a flag. The deadline is still ahead, so the handler returns into B. B sends the reply and returns `Pending`. The test reads the live deadline at B's entry, the live deadline at A's second entry, the time left, and C's poll count.

The other gates use the same signal and leave the flag clear when the deadline is meant to pass. Where a switch budget is set, it is 1 ms. The image on the CPU loops until the flag. A and B each hold a `GrantBox` whose `Drop` increments an exported counter. A keeps a word in its future across the await. A preempt gate reads the live deadline after C returns and again at B's entry.

### Gates

- `deadline_is_shared`. The live deadline when B is entered equals the deadline armed for A's poll. When A is entered again it is that same value. The clock advanced 1 ms inside B, and the time left is `deadline - now`. A's future is the one already in A's grant.
- `switch_budget_stays_unarmed`. C is level 1 and already queued. A's switch budget is 0. The turn polls B, then A. C's poll count stays 0. The switch deadline is unarmed while B is on the CPU and while A runs again.
- `stuck_before_send_reclaims_a`. The signal passes 5 ms while A is looping, before the send. A is reclaimed. A's `Drop` counter stays 0 and A's grant is zero. The call is not pushed. B stays parked and B's grant is unchanged. C is the next poll.
- `stuck_after_send_queues_b`. The signal passes 5 ms after A has sent the command, still inside A's first poll. The call is not pushed. The deferred send is flushed. B is queued and B's later `recv` returns the command. A is reclaimed. A's `Drop` counter stays 0 and A's grant is zero.
- `stuck_during_b_reclaims_both`. B has copied the command and is looping. The signal passes 5 ms. B and A are both reclaimed. Both `Drop` counters stay 0. Both grants are zero. A is not entered again. The free count is 8. C is the next poll.
- `stuck_after_reply_reclaims_a`. A has copied the reply and is looping on the time left. The signal passes the deadline. A is reclaimed. A's `Drop` counter stays 0 and A's grant is zero. B stays parked on `"motion.command"` and B's grant is unchanged. C is the next poll.
- `switch_before_send_then_the_call`. A's switch budget is 1 ms. The signal at 1 ms, before the send, preempts to C. C runs for 2 ms and returns. A's deadline is 7 ms. A's time left is 4 ms. A then sends. B's entry and A's second entry both read 7 ms. The word in A's future is unchanged.
- `switch_during_b_returns_into_b`. A's switch budget is 1 ms and C is queued. The signal at 1 ms runs while B is on the CPU. The handler returns into B. The deadline stays 5 ms. C's poll count stays 0. B replies, and A's time left is 4 ms.
- `switch_after_reply_returns_into_a`. The reply has been copied and A is looping. C is queued. The signal runs while A is on the CPU and the stuck deadline is still ahead. The handler returns into A. The deadline stays 5 ms. C's poll count stays 0 for that poll. C runs on the turn after A returns.
- `switch_twice_then_the_call`. A's switch budget is 1 ms. Before the send, C is queued and runs for 2 ms, twice. Each return adds that gap to the live deadline. A's own time stays inside 5 ms. A then sends. B reads 9 ms. The word in A's future is the one stored before either preempt.
- `stuck_and_switch_both_due_kills`. Before the send, one signal passes the stuck deadline and the switch deadline together. A is reclaimed. A's `Drop` counter stays 0 and A's grant is zero. C is not polled inside the handler.

## Step 5. No push

[Status](#status).

**Adds.** The four refusals in the contract. A cycle leaves the datagram in the ring and resumes the caller already on the stack. A waiter already queued stays one entry, and the sender parks. `try_send` appends the oldest waiter and does not push. A send that returns from `app_poll` before a reply `recv` appends, as in step 3. An empty reply ring parks the caller and clears the deadline.

C is level 1 and parked on `"net.packet"`. That socket is the stand-in for a packet the network stack will deliver. `try_send` appends C at level 1. Before the call is pushed, a due switch budget polls C and adds the time C spends to A's stuck deadline. After the call is pushed, the same `try_send` leaves C queued while B runs and while A runs again. The turn after the call stack is empty polls C before a level-0 image.

**How it is tested.** One cdylib pair per gate, plus C queued. The cycle gate reads the free count after A's resumed `recv`. The `try_send` gate reads the entry-call count across the `try_send`. The empty-reply gate reads the deadline on A's record after A parks.

The socket-wake gates use the step 2 signal. C is level 1, parked on `"net.packet"`, so the queue does not hold C when the turn starts. D is level 0 and already queued behind A. A's stuck budget is 5 ms. Where the gate preempts, A's switch budget is 1 ms. The signal `try_send`s one datagram to `"net.packet"` and runs the timer handler. In the preempt gate C runs for 2 ms and returns. The test reads the live deadline, C's poll count, and the id the next turn polls.

### Gates

- `cycle_is_not_pushed`. A is pushed, waiting on B's reply. B sends to A and awaits a reply. A is already on the call stack, so A is not pushed. B returns `Pending`. A continues on the time left and reads the datagram. A's poll count increases by one. C's poll count stays 0.
- `queued_waiter_stays_one_entry`. B is already on the ready queue. A sends and awaits the reply. B stays a single queue entry. A parks. The datagram stays in the ring. B's later `recv` returns those bytes.
- `try_send_appends`. B is parked on `"motion.command"`. The test `try_send`s one datagram. The call stack stays empty. B is appended. The entry-call count does not change on the `try_send`.
- `send_without_a_reply_appends`. A sends and returns from `app_poll` before awaiting a reply. B is appended. The call stack stays empty. The next turn polls B.
- `empty_reply_parks_the_caller`. B receives the command and awaits `recv` without sending a status. A is polled and its `recv` returns `Pending`. A is off the queue. A's deadline is cleared. C is the next poll.
- `higher_c_runs_before_the_call`. C is parked on `"net.packet"`. The signal arrives while A is looping before the send. It `try_send`s one datagram and the switch budget is due, so the handler polls C. C runs for 2 ms and returns. A's deadline is 7 ms. A then sends. B's entry reads 7 ms. The datagram is the one C's `recv` returns.
- `higher_c_waits_through_the_resume`. The signal arrives while B has the command and is looping. It `try_send`s one datagram to `"net.packet"`. The switch deadline is unarmed, so the handler returns into B. B replies. A is entered again on the time left. C's poll count stays 0 through that resume. D stays queued.
- `higher_c_is_next_after_the_call`. The datagram was delivered during B, as in the previous gate. A returns. The call stack is empty. The next turn polls C. D, at level 0, stays queued behind C. C's `recv` returns the datagram.

## Step 6. Window

[Status](#status).

**Adds.** `Grant::new` takes `window_bytes`. Those bytes sit between the scope and the stack. `window_bytes = 0` keeps the step 2 layout. `stats.window_bytes` reports the reservation. `stats.lent_bytes` is 0. `alloc` carves the slab only. A slab, a window, and a stack that do not fit return `BadSplit` and the same slice. The pool is unchanged. Every existing call passes `window_bytes = 0`.

**How it is tested.** `cargo test` in `bereg-alloc`. The test builds a byte region and calls `Grant::new` itself. No kernel, no cdylib, no clock. The step 1 suite passes with the new argument at 0.

### Gates

- `window_zero_keeps_the_previous_layout`. `window_bytes = 0` reports `window_bytes` 0 and `lent_bytes` 0. The slab, the scope, and the stack sit where step 2 put them. The step 1 suite passes.
- `window_sits_between_scope_and_stack`. A grant with `window_bytes = 16` reports that number. The order is slab, scope, window, stack.
- `alloc_does_not_return_the_window`. Filling the slab never returns an address in the window or in the stack.
- `window_that_does_not_fit_is_bad_split`. `slab_bytes + window_bytes + stack_bytes` larger than the region returns `BadSplit` and the same slice. The pool is unchanged.

## Step 7. Lend

[Status](#status).

**Adds.** `ABI_VERSION` is 3. The header gains `window_bytes`. The vtable gains `lend`, after the step 3 entries. The loader passes `window_bytes` to `Grant::new`. A header whose `abi` is 2 is not polled. Its neighbor keeps the grant it had. A window that does not fit unloads the dylib and releases the reservation. `Grant::new` is not left holding the region. The owner's `lend` of a length above the window returns -1 and does not enter the callee. A `lend` while no lend is held returns -1 and a null span.

**How it is tested.** The oversize image is a cdylib whose header sets `window_bytes` to 16. It awaits a lend of 17. The test paints the canary before the turn. One cdylib is built with `abi` 2. One header asks for a window that does not fit beside its slab and its stack. Fixtures built against this crate follow `ABI_VERSION`, so the step 2 and step 3 suites stay green.

### Gates

- `abi_2_is_not_polled`. The image's header `abi` is 2. The loader does not poll it. A second image at `ABI_VERSION` keeps its grant.
- `window_that_does_not_fit_is_not_loaded`. `Grant::new` returns `BadSplit`. The loader releases the reservation. `reserved_bytes` is unchanged. The entry is not called.
- `lend_longer_than_len_is_refused`. The span is 16 bytes. A request for 17 returns -1. The byte after the window is a canary and is unchanged. B is not entered. The free count is 8.
- `lend_returns_nothing_without_a_lend`. B calls `lend` with no lend in progress. The call returns -1 and a null span. B's deadline is unarmed. The free count is 8.

## Step 8. Pointer call

[Status](#status).

**Adds.** A fills the window, leaves the completion byte 0, and awaits a lend whose length fits. The executor holds the pointer, the length, and B's id. No packet is checked out. B's poll calls `lend` and receives A's window. B writes the completion byte at the last byte and returns. A reads that byte in the same span. While the lend is in progress, A's `lent_bytes` equals the span and A's `window_bytes` is 16. B's `lent_bytes` is 0 and B's `slab_used_bytes` is unchanged. `reserved_bytes` is unchanged.

**How it is tested.** Two cdylibs, plus C queued. A exports the window address. B exports the pointer `lend` returned. B loops until a flag inside the lend. The signal handler reads both `GrantStats` values and `reserved_bytes`, then sets the flag. After the turn the test reads the completion byte, the canary, and the free count.

### Gates

- `pointer_call_is_the_same_span`. The pointer B receives equals A's window. The completion byte B stores is the byte A's following poll reads. The canary is unchanged. The free count is 8. B's `slab_used_bytes` is unchanged.
- `pointer_call_runs_b_before_the_queue`. C is queued. The executor polls B, then A. C's poll count is 0 until the call returns.
- `lent_bytes_is_the_owners`. While B is inside the lend, A's `lent_bytes` equals 16 and A's `window_bytes` is 16. B's `lent_bytes` is 0. `reserved_bytes` is the value from before the lend.

## Step 9. Lend edges

[Status](#status).

**Adds.** The callee returns without writing the completion byte, and the owner parks. A lend aimed at an image already on the call stack is not pushed. The waiter is appended if it is not already queued, and the pop resumes that caller once and removes the queue entry. When the callee's poll returns, the executor drops the pointer. A later poll of that image calls `lend` and receives a null span. A callee `lend` of 17 bytes, while a 16-byte span is held, returns -1 and does not read the canary.

**How it is tested.** One pair per gate. The missing-completion image leaves the last byte 0 and exports the body it wrote. The cycle image is the socket call from substep 5, and B then awaits a lend of A. The drop image writes the completion byte, returns, and on a later poll calls `lend` again. The oversize image calls `lend(17)` while the span is held.

### Gates

- `missing_completion_parks_the_owner`. B returns without writing the last byte. A parks. The body A wrote stays in the window. A's deadline is cleared. The free count is 8. C is the next poll.
- `lend_to_a_caller_is_not_pushed`. A is on the call stack. B awaits a lend whose waiter is A. The executor does not push. B parks. A is resumed once, on the time left, and is not left on the ready queue. The executor holds no pointer. C's poll count stays 0.
- `pointer_drops_when_the_poll_returns`. B writes the completion byte and returns. A's following poll reads it. The executor holds no pointer. B's later poll calls `lend` and receives a null span.
- `callee_len_above_the_span_is_refused`. The span is 16 bytes. B calls `lend` with 17. The call returns -1. The canary is unchanged. `out` is unchanged.

## Step 10. Blown deadline

[Status](#status).

**Adds.** The socket path, where the deadline passes during B, is [substep 4](#step-4-shared-deadline). Here B's poll does not return from the lend. The stuck deadline due reclaims B and reclaims A, the caller that armed it. Both grants are zero, including A's window. `Drop` does not run. C is the next poll. A kill of B alone, after B has written the completion byte, zeroes B and leaves A's window. A is the next poll, on the time left, and reads that byte. Pin revoke is step 5 and is not a gate here.

**How it is tested.** The spinner cdylib loops without returning and holds a `GrantBox` whose `Drop` increments an exported counter. A holds one too. The pointer-path spinner is inside the lend. The test thread runs the spin. A second thread advances `now` past A's deadline and signals. The handler calls `timer_handler` and `longjmp`s. The driver-kill gate uses the step 2 kill on B after the completion byte is set. The test reads both regions, both `Drop` counters, and C's poll count.

### Gates

- `blown_deadline_reclaims_both`. A has lent the window. B's poll does not return. The test advances `now` past A's deadline and calls `timer_handler`. A and B are reclaimed. Their grants are zero, including A's window. Both `Drop` counters are 0. C is the next poll.
- `driver_kill_leaves_the_window`. B has written the completion byte and is still inside the lend. Kill B. B's grant is zero. B's `Drop` counter is 0. A's window still holds that byte. A is the next poll, on the time left, and reads it. A's grant is not zero.

## Step 11. Deeper chain

[Status](#status).

**Adds.** The call stack holds more than one caller. A calls B on `"motion.command"`. B calls D on a second command socket and awaits D's reply. The deadline that fires is A's. D and A are reclaimed. B is appended at its level. B's next poll arms B's own stuck budget. A datagram D already sent stays in the ring, and that poll's `recv` returns it.

**How it is tested.** Three cdylibs. A's stuck budget is 5 ms. B's stuck budget is 5 ms and is a different value the test can tell from A's. D sends 4 bytes to B, then spins, holding a `GrantBox` whose `Drop` increments a counter. A holds one too. The signal at 5 ms calls `timer_handler`. The queue was empty aside from the call stack. The test reads the three grants, the deadline armed at B's next entry, and B's buffer.

### Gates

- `middle_caller_resumes_on_its_own_budget`. The deadline passes during D's poll. D's grant is zero and A's grant is zero. Both `Drop` counters are 0. B's grant is not zero. B is appended. B's next poll arms `now +` B's stuck budget. That deadline is not A's.
- `datagram_already_sent_stays_for_the_middle`. The 4 bytes D sent before the spin are the bytes B's next `recv` returns. The free count is 8 after that `recv`.
