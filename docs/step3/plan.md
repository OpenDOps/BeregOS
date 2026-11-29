# Step 3 sockets plan

Each substep is done and tested on the Mac before the next one starts. A substep is complete only when every gate listed under it is automated and green. A later substep may not start on a red gate. Step 1 and step 2 of the [main plan](../implementation-plan.md) stay green throughout. None of these substeps flash a board.

The behavior is [sockets](../sockets.md) and [architecture/sockets.md](../architecture/sockets.md). The wake appends an image id on the ready queue from [step 2](../step2/plan.md). The executor polls the highest level that has an id. Within a level the order is the order the ids were appended. `try_send` is the interrupt path. It does not call `app_poll`. A stacked call, which polls the waiter before the queue on the sender's deadline, stays [step 4](../implementation-plan.md#step-4-two-calls). The gates here are the append path. A send in these tests returns from `app_poll` before the waiter runs.

## Status

Change the status cell when that substep's gates are all green. **Done** means those gates passed. **Not started** means this tree has no code for that substep yet.

| Step | Delivers | Device test | Status |
|---|---|---|---|
| [1. Packet pool](#step-1-packet-pool) | Checkout and return of kernel packets | None | Done |
| [2. Open](#step-2-open) | A named socket, the socket vtable entries | None | Done |
| [3. Datagram wake](#step-3-datagram-wake) | `recv` parks, `send` appends, the copy stays in the grant | None | Done |
| [4. Wait order](#step-4-wait-order) | Oldest waiter, then level | None | Done |
| [5. Sender id](#step-5-sender-id) | The kernel stamps the id. A reply names it | None | Done |
| [6. Depth](#step-6-depth) | The ring stops at its depth. `try_send` drops | None | Done |
| [7. Close](#step-7-close) | The last handle wakes the peer and returns the packets | None | Done |
| [8. Stream](#step-8-stream) | The first byte wakes a stream `recv` | None | Done |
| [9. Kernel event](#step-9-kernel-event) | The port `try_send`s one sample | None | Done |
| [10. os.live](#step-10-oslive) | A poll that ignores the datagram is killed between polls | None | Done |
| [11. Writer kill](#step-11-writer-kill) | A killed writer's datagram stays until `recv` or its timeout | None | Done |

## Contract

These values are the Mac stand-in for the board. The packet pool is kernel memory. It is not a grant.

The pool holds 8 packets. A packet carries at most 1500 bytes. A datagram longer than 1500 is `TooBig` and checks out nothing. A shorter datagram checks out one packet. `recv` copies the caller's `len` and stops there. The free count starts at 8.

A socket's depth is set at open and capped by 8. The fill gates open at depth 4. `send` on a full socket parks. `try_send` on a full socket adds one to that socket's drop count and leaves the ring and the queue as they were.

```rust
pub const ABI_VERSION: u16 = 2;

pub enum SocketKind {
    Datagram,
    Stream,
    KernelEvent,
}
```

`ABI_VERSION` was 1 in [step 2](../step2/plan.md). The socket entries are the change. The vtable gains open, send, recv, and close. `try_send` stays a kernel call. An image whose header `abi` is 1 is not polled. Fixtures built against this crate follow the constant, so the step 2 suites stay green.

`recv` returns the bytes and the sender id. The sender does not choose that id. A kernel `try_send` has no sending image. The id it stores is the kernel id, and it matches no loaded image. A reply names an id and appends only a waiter with that id. A datagram with no destination appends the oldest waiter.

Names are the open string. `"control.cmd"` is the datagram the two-image gate uses. `os.live` is the datagram the last substep uses. The test writes that datagram. App code does not.

The ready queue is still eight ids. An id already queued is not added again. Default level is 0.

| Crate | What step 3 adds, and in which substep |
|---|---|
| `bereg-abi` | Substep 2. `ABI_VERSION` 2 and the socket entries. Substep 7. `close`. |
| `bereg-api` | Substep 2. Open, send, and recv. Substep 5. The sender id on recv. Substep 7. Drop closes the handle. |
| `bereg-kernel` | Substep 1. The packet pool. Substeps 3–8. The rings and the wake. Substep 10. `os.live`. Substep 11. A killed writer's datagram. |
| `bereg-port-host` | Substep 9. The test calls `try_send` the way an interrupt will. |

## Step 1. Packet pool

[Status](#status).

**Adds.** A kernel pool of 8 packets, 1500 bytes each. Checkout takes one packet and drops the free count by one. Return puts it back. A request longer than 1500 checks out nothing. The pool is not a `Grant`. `grant_stats` on a loaded image stays what it was.

**How it is tested.** The test checks a packet out and back in. It asks for 1501 bytes. No image is polled.

### Gates

- `checkout_reduces_the_free_count`. One checkout leaves the free count at 7. The packet address is inside the pool.
- `return_restores_the_free_count`. Returning that packet leaves the free count at 8. A second checkout can return the same address.
- `over_mtu_is_too_big`. A 1501-byte checkout returns `TooBig`. The free count stays 8.

## Step 2. Open

[Status](#status).

**Adds.** `ABI_VERSION` is 2. The vtable gains open, send, and recv. `bereg-api` exposes `socket`, `send`, and `recv`. Open of a datagram named `"control.cmd"` at depth 4 creates one ring. A second open of that name is the same ring. Open of depth 9 is refused, and no packet is checked out. A header whose `abi` is 1 is not polled. Its neighbor keeps the grant it had.

**How it is tested.** Two cdylibs open the same name. The test reads the depth and the free count. One cdylib is built with `abi` 1.

### Gates

- `two_opens_share_the_ring`. A and B both open `"control.cmd"` at depth 4. One ring is stored. The free count is still 8.
- `depth_above_the_cap_is_refused`. Open at depth 9 fails. The free count is 8. The image is not queued for that open.
- `abi_1_is_not_polled`. The image's header `abi` is 1. The loader does not poll it. A second image at `ABI_VERSION` keeps its grant.

## Step 3. Datagram wake

[Status](#status).

**Adds.** `recv` on an empty datagram returns `Pending`, records the image as a waiter, and leaves it off the ready queue. `send` copies into one packet and appends that waiter at its level. The following poll copies into the caller's buffer and returns the packet. The copy length is the caller's `len`. The address in the sender's grant is not the address in the receiver's grant. Writing the sender's buffer after the send leaves the receiver's bytes as they were.

**How it is tested.** Two cdylibs. A awaits `recv`. B sends. The test reads the queue, then polls A. A separate pair sends the bytes `ping` on `"control.cmd"`. A third pair sends the bytes of a `GrantBox` and writes the box again after the send.

### Gates

- `recv_parks_until_send`. A awaits `recv` on an empty datagram. `app_poll` returns `Pending` and A is not on the ready queue. B sends 4 bytes. A is the first id in the queue. A's next `app_poll` returns those 4 bytes. The free count is 8 again.
- `datagram_crosses_two_dylibs`. A sends the bytes `ping` on `"control.cmd"`. The next `app_poll` is B, and B's buffer equals `ping`.
- `grant_pointer_does_not_cross`. A allocates a `GrantBox` and sends its contents. The address A used is not the address B received. Writing through A's box after the send leaves B's buffer unchanged. A's `grant_stats` and B's `grant_stats` are the numbers they had aside from that box.

## Step 4. Wait order

[Status](#status).

**Adds.** One unaddressed `send` appends the oldest waiter and leaves the others parked. A second `send` appends the next oldest. The executor still polls the highest level that has an id. Two waiters at level 0 run in the order they were appended.

**How it is tested.** Three datagram gates. The level gate sets the levels after both images are parked and before the second send, the same stand-in [step 2](../step2/plan.md#step-8-levels) uses.

### Gates

- `wake_order_is_wait_order`. A and B both await `recv` on an empty socket. Both are level 0. A waited first. One `send` wakes A only. B stays off the queue. A second `send` wakes B. The queue order is A then B. Each continuation runs once, A first.
- `higher_level_waiter_is_polled_first`. A is level 0 and B is level 1. A waited first. Two sends queue both. The next poll is B. A's continuation stays 0 until the following turn.

## Step 5. Sender id

[Status](#status).

**Adds.** The kernel writes the sender's image id into the datagram. `recv` returns that id with the bytes. A reply names the id and appends only a waiter with that id. The other waiter stays parked. `try_send` stores the kernel id. An unaddressed datagram, including that `try_send`, appends the oldest waiter. This substep returns from the sender's `app_poll` before the waiter runs. The same-turn stacked call is step 4.

**How it is tested.** Two waiters park on one datagram socket. One sender is an image. One sender is `try_send`.

### Gates

- `recv_returns_the_sender_id`. B sends 4 bytes. A's `recv` returns those bytes and B's id. The id is the id the loader assigned B.
- `reply_appends_only_the_named_waiter`. A and C are parked. The reply names A's id. A is queued. C stays parked. A's next poll reads the reply. C's poll count stays where it was.
- `try_send_wakes_the_oldest_waiter`. A waited before B. `try_send` of one datagram queues A only. A's `recv` returns the kernel id. That id is not A's and not B's.

## Step 6. Depth

[Status](#status).

**Adds.** A socket at depth 4 holds four datagrams. The fifth `send` parks the sender and does not check out a fifth packet. `try_send` of one more returns full, adds one to the drop count, and does not change the queue or the free count. A sender that loops 64-byte datagrams never holds more packets than the depth. The sender's grant is unchanged.

**How it is tested.** One socket opened at depth 4. The test counts packets checked out of the pool of 8.

### Gates

- `full_ring_parks_send_and_try_send_drops`. Four sends fill the socket. The free count is 4. The next `send` returns `Pending` and the free count stays 4. `try_send` of one more datagram returns full, the drop count is 1, and the queue is unchanged.
- `depth_is_a_hard_cap`. A sender loops `send` of 64-byte datagrams. The number of packets checked out never exceeds 4. The sender's `grant_stats` stay what they were before the loop.

## Step 7. Close

[Status](#status).

**Adds.** `Drop` of a socket handle removes that image from the waiter list. The last handle closes the ring when the ring is empty and appends a parked peer. That peer's `recv` returns a closed error. The free count stays 8, because an empty ring holds no packet.

**How it is tested.** A is parked in `recv` on an empty socket. The test drops the last handle. The free count is read before the open and after the close.

### Gates

- `close_wakes_peer_and_frees_packets`. A is parked in `recv`. The ring is empty. Drop the last handle. A becomes ready and `recv` returns a closed error. The free count is 8.

## Step 8. Stream

[Status](#status).

**Adds.** A stream is a byte pipe on the same pool and the same wake. `recv` parked on an empty stream is appended when `send` pushes at least one byte. `recv` returns that byte. A longer `recv` returns what the ring holds, which may be less than `len`.

**How it is tested.** Two images open one stream. A is parked in `recv`. B sends one byte.

### Gates

- `stream_wakes_on_first_byte`. A's stream `recv` is parked. `send` of one byte makes A the next poll, and `recv` returns that one byte. The free count is 8 again after the `recv`.

## Step 9. Kernel event

[Status](#status).

**Adds.** A kernel-event socket is created for the test and bound to one receiving image. The image only recvs. The test calls `try_send` with one sample, which is the port path an interrupt will use. The waiter is appended. `try_send` does not call `app_poll`.

**How it is tested.** One cdylib parks on the kernel-event socket. The test `try_send`s a fixed sample. The entry-call count stays where it was across that `try_send`.

### Gates

- `kernel_event_wakes_the_waiter`. The image is parked. The test `try_send`s one sample. The image is the next poll, and its buffer equals the sample. The entry-call count did not change on the `try_send`.

## Step 10. os.live

[Status](#status).

**Adds.** `os.live` is a datagram. The kernel writes one datagram on it and appends the image. Observing it means the `bereg-api` runtime inside that poll took the datagram. A poll that returns without that observation is killed between polls. The grant is reclaimed. `Drop` of the image does not run on that kill. The image was not on the CPU, so there is no stack restore. Another image's sleep still completes.

**How it is tested.** Two cdylibs. One returns from `app_poll` without the runtime taking `os.live`. The other sleeps. The test writes the datagram, polls the first image, and reads the grant.

### Gates

- `live_datagram_must_be_observed`. The kernel writes one datagram on `os.live` and wakes the image. The next `app_poll` returns without the runtime having observed it. The executor kills the image between polls. The grant is zero. The other image still completes a sleep.

## Step 11. Writer kill

[Status](#status).

**Adds.** Kill of the image that wrote a datagram leaves that datagram in the ring. The writer's grant is zero. The packet stays checked out. A later `recv` copies those bytes and returns the packet. The board sets how long a datagram may sit. On the Mac the test sets that timeout after the send. When the clock passes it and the datagram is still there, the packet returns to the pool. The socket closes because the ring is empty, and a peer parked on `recv` wakes with a closed error.

**How it is tested.** Two cdylibs. A sends 4 bytes on `"control.cmd"` and returns. The test kills A. One gate polls B. The other sets the timeout and advances the clock.

### Gates

- `killed_writer_keeps_the_datagram`. A sends 4 bytes. The test kills A. The free count stays 7 and A's grant is zero. B's `recv` returns those 4 bytes. The free count is 8.
- `datagram_times_out_after_the_writer_is_killed`. A sends 4 bytes. The test kills A and sets the timeout. Before the clock passes it, the free count stays 7. After the clock passes it, the free count is 8. B, parked on `recv`, becomes ready and `recv` returns a closed error.
