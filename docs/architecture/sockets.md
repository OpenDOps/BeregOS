# Sockets

Apps talk to other apps, and receive kernel events, only through sockets. A socket is a kernel object: a ring, a list of waiters, and packets from the kernel pool. `send` copies in. `recv` copies out. Neither side holds a pointer into the other grant.

The cap is chosen at `open`. A datagram counts unread packets. A stream counts unread payload bytes. The gimbal command is a few integers, so `motion.command` is `Cap::Packets`. A stream, including the local end of a TCP copy, is `Cap::Bytes`. The outside TCP connection stays with the net service. It copies payload bytes into that local stream. [Networking](networking.md).

A `recv` on an empty socket returns `Pending` from that image's `app_poll` and records the image as a waiter. A later push appends that image to the ready queue. The executor polls the front. That poll is the interrupt an app receives. A send that is waiting on the reply, with that waiter parked and not already on the call stack, is a [stacked call](process.md#stacked-call): the waiter is polled before the queue on the sender's deadline, and the sender continues on the time left when that poll returns. A blown deadline reclaims the image on the CPU and the caller that armed it. The hardware interrupt that produced the bytes stays in the kernel and uses `try_send`. A `schedule` deadline appends an image the same way. Both are described in [process management](process.md).

A peripheral the kernel owns, a capture channel, a temperature sample, or a network payload, delivers bytes the same way. The service writes a kernel-event socket or a local datagram. The image learns about it by being polled. The pin register and the timer channel are not this path. Those are [board management](board.md). The outside connection is [networking](networking.md). The service copies payload bytes into one of these sockets.

## Scenario

The board allows 8 packets in the kernel pool, 1500 bytes each, and a stream cap of 4096 bytes. The gimbal driver and the camera open `motion.command` with `Cap::Packets(4)`. The log opens `camera.log` with `Cap::Bytes(4096)`.

The camera sends one command datagram: yaw, pitch, roll, zoom. That is one packet. The ring's packet count goes from 0 to 1. Three more commands fit. The fifth `send` finds the count already at 4. It checks out nothing and stays `Pending` until a `recv` drops the count. A `try_send` of that fifth command returns `Full`, adds one to the drop count, and leaves the four packets where they are.

`camera.log` is a stream. A `send` of 1000 bytes copies those bytes and the held-byte count becomes 1000. A later `send` of 4000 bytes copies the 3096 bytes that still fit under 4096 and stays `Pending` with the remainder. `recv` of 256 returns 256 and the held-byte count falls by 256. The parked `send` then copies more. A datagram of 1501 bytes is `TooBig` on `motion.command`. The packet count stays where it was.

Opening `motion.command` with `Cap::Bytes`, or `camera.log` with `Cap::Packets`, returns `BadCap`. The ring is unchanged. Opening either cap at 0, or above the board cap, does the same.

## Cap

```rust
/// Bytes one pool packet carries. A longer datagram is [`SocketError::TooBig`].
pub const PACKET_BYTES: usize = 1500;

/// Packets one datagram or kernel-event socket may hold. The Mac stand-in for the board.
pub const PACKET_CAP: u32 = 8;

/// Payload bytes one stream may hold. The Mac stand-in for the board.
pub const BYTE_CAP: u32 = 4096;

pub enum Cap {
    Packets(u32), // unread datagrams. One send counts as one.
    Bytes(u32),   // unread payload bytes. A stream send copies until this cap.
}
```

`Cap::Packets` is the cap for `Datagram` and `KernelEvent`. The ring stores one pool packet per datagram. A 4-byte command and a 1500-byte sample each count as 1. The pool slot is the unit, because each datagram checks out one whole packet.

`Cap::Bytes` is the cap for `Stream`. The ring stores the sum of the payload lengths. Bytes pack into the tail of the current packet, and the next byte past that tail checks out another packet. The cap is that sum. It stops at `BYTE_CAP` even when the pool has a free packet.

A second open of the same name passes the same kind and the same cap and receives the same ring. A different kind or a different cap is `BadCap`.

## Who calls what

| Function | Who calls it | When |
|---|---|---|
| `socket` | The app, through `bereg-api` | It needs a named ring. Fails with `BadCap` or `BadName` and creates nothing. |
| `send` | The app | It copies bytes in. A datagram is one packet. A stream copies until the byte cap. |
| `reply` | The app | Same copy as `send`, and the datagram wakes only the named image. |
| `recv` | The app | It copies bytes out into its own grant. An empty ring returns `Pending` and records the waiter. |
| `Socket` `Drop` | The compiler | This image's handle closes. The last handle on an empty ring wakes a parked peer. |
| `try_send` | The kernel. An interrupt, a kernel-event source, or the net service. | The bytes are ready and the caller must not park. A full cap drops the attempt. |

## Open

```rust
pub enum SocketKind {
    Datagram = 0,
    Stream = 1,
    KernelEvent = 2,
}

pub fn socket(kind: SocketKind, name: &str, cap: Cap) -> Result<Socket, SocketError>;
```

`socket` creates the ring or returns the one already stored under `name`. `name` is the open string, at most 32 bytes, with no interior zero. An empty name is `BadName`.

`Cap::Packets(0)`, `Cap::Packets` above `PACKET_CAP`, `Cap::Bytes(0)`, and `Cap::Bytes` above `BYTE_CAP` are `BadCap`. `Cap::Bytes` on a datagram or a kernel event is `BadCap`. `Cap::Packets` on a stream is `BadCap`. Each of those returns before a packet is checked out. A ring that already existed keeps its cap and its packets.

A kernel-event socket is created by the board and bound to one receiving image. A second image's open of that name is `BadCap`. The image only recvs. Its `send` is `BadCap`.

The handle is not `Copy`. `id` is the ring index the vtable calls use.

## Send, reply, and recv

```rust
pub struct Incoming {
    pub len: usize,
    pub sender: u32,
}

pub fn send<'a>(socket: &Socket, bytes: &'a [u8]) -> impl Future<Output = Result<usize, SocketError>>;

pub fn reply<'a>(
    socket: &Socket,
    bytes: &'a [u8],
    to: u32,
) -> impl Future<Output = Result<usize, SocketError>>;

pub fn recv<'a>(
    socket: &Socket,
    buf: &'a mut [u8],
) -> impl Future<Output = Result<Incoming, SocketError>>;
```

`send` on a packet cap copies one datagram into one new packet. `bytes.len()` above `PACKET_BYTES` is `TooBig`, and the ring's count stays where it was. The datagram is not split. The kernel writes the sender's image id into the packet. The sender does not choose that id. A `send` whose count is already at the cap checks out nothing and returns `Pending`. The image is recorded on the send-waiter list. A later `recv` that frees a slot appends that waiter.

`reply` is that copy with a destination. The wake names `to`. Another waiter on the socket stays parked.

`send` on a byte cap copies while `held + n` stays within the cap and each new packet fits in the pool. The call's `Ok` length is the number of bytes copied in this poll. A remainder stays with the future, and the future returns `Pending` until a `recv` frees bytes. A `send` of zero bytes copies nothing and completes.

`recv` on a packet cap copies one datagram into `buf`, at most `buf.len()`, and returns that length with the stamped sender id. The packet returns to the pool. `buf.len()` shorter than the datagram keeps the first `buf.len()` bytes. The tail is not delivered as a second datagram. `recv` on an empty ring returns `Pending` and records this image as a waiter, oldest first.

`recv` on a byte cap copies the bytes the ring holds, up to `buf.len()`, which may be shorter than `buf.len()`. The held-byte count falls by the copied length. A packet whose payload has been fully copied returns to the pool.

`recv` writes `buf.len()` and no further. The grant slice is that length. The bytes land in the caller's grant. The address in the sender's grant is a different address.

## Close

```rust
impl Drop for Socket {
    fn drop(&mut self);
}
```

`Drop` drops this image's handle. The image leaves the recv-waiter list and the send-waiter list. The last handle, on a ring that holds no packet, marks the ring closed and appends every parked peer. Those peers' `recv` and `send` return `Closed`. The free count of the pool is unchanged, because an empty ring holds no packet.

A ring that still holds packets stays open after the last sender handle drops. Kill of the writer leaves those packets. A later `recv` copies them out. The board sets how long a datagram may sit. When that time passes and the packet is still there, it returns to the pool. An empty ring then closes, and a peer parked on `recv` wakes with `Closed`.

## try_send

```rust
/// Kernel path. Does not park. Does not call `app_poll`.
pub fn try_send(name: &str, bytes: &[u8]) -> Result<usize, SocketError>;
```

`try_send` is the interrupt path and the net service's path. The sender id it stores is the kernel id. That id matches no loaded image.

On a packet cap it copies one datagram when `count` is under the cap, and appends the oldest waiter. At the cap it returns `Full`, adds one to the drop count, and leaves the ring and the ready queue as they were. `bytes.len()` above `PACKET_BYTES` is `TooBig`.

On a byte cap it copies the chunk when the whole chunk fits under the cap. A chunk that does not fit returns `Full`, adds one to the drop count, and leaves the held bytes as they were. The interrupt does not keep a remainder.

## Errors

```rust
pub enum SocketError {
    Pending, // this poll cannot finish the copy. The image is a waiter.
    Closed,  // the last handle closed an empty ring
    Full,    // try_send found the cap already reached
    TooBig,  // a datagram longer than PACKET_BYTES
    BadCap,  // cap type, zero, above the board cap, or a second open that disagrees
    BadName, // empty name, or no ring under that name for try_send
}
```

`Pending` is the future staying pending. The vtable integer for that wait is `SOCK_PENDING`. The other errors are `Err` on the completed call. A full image `send` waits. A full `try_send` returns `Full`.

## Shared socket

Several images may send on one socket. The binding still has one receiving image. Two product apps send on `motion.command`. Only the gimbal driver receives there.

The kernel writes the sender's image id into every datagram. The sender does not choose that id and cannot write another image's id. `recv` returns the bytes and the id. A kernel `try_send` has no sending image. That id is the kernel's.

A reply names that id as its destination. The datagram wakes only a waiter with that id. Other waiters on the socket stay parked. The stacked call uses this for the status: the caller id pushed with the call is the destination, so the camera that sent the command is the one resumed. A datagram with no destination wakes the oldest waiter, which is the binding's receiver, or the single waiter on a kernel-event socket.

Kill of the writer leaves a datagram already in the ring. A later `recv` copies it out. The board sets how long that datagram may sit. When the ring is empty, on that `recv` or on the timeout, the socket closes and the packets return to the pool. A peer parked on the empty ring wakes with the socket closed. The same rule is in [process management](process.md#a-poll-that-never-awaits).

The kinds and the wake order are in [sockets.md](../sockets.md). The cap above is the depth those pages call a packet count, plus the byte cap for a stream.

This is step 3 of the [implementation plan](../implementation-plan.md). The substeps and the gates are in the [step 3 plan](../step3/plan.md). Those gates open datagrams and kernel events with `Cap::Packets`. The stream gate opens with `Cap::Bytes`. The gates call `app_poll` from [process management](process.md). An integer id is not an image. The stacked call those gates leave for later is the [step 4 plan](../step4/plan.md).

## Related

- [Sockets](../sockets.md)
- [Process management](process.md)
- [Networking](networking.md)
- [Board management](board.md)
- [Step 3. Sockets](../implementation-plan.md#step-3-sockets)
- [Step 4 plan](../step4/plan.md)
