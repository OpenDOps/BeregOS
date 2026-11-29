# Sockets

Apps talk to other apps, and receive kernel events, only through sockets. A socket is a kernel object: a ring of bytes or datagrams, a list of waiters, and a grant of packet buffers. Writing data that a listener is waiting on wakes that listener. The executor polls it next. That wake is the interrupt an app gets. The hardware interrupt that caused the data stays in the kernel.

## Kinds

| Kind | `send` / `recv` | Use |
|---|---|---|
| Datagram | One `send` is one `recv`. Boundaries kept. | Samples, commands, kernel events. |
| Stream | A byte pipe. `recv` takes what it asked for, or less. | Logs and protocols. |
| Kernel event | The kernel is the only sender. Apps only `recv`. | Sensor ready, GPIO, ticks, net data. |

Names are short strings fixed when the socket is opened (`"sensor.temp"`, `"control.cmd"`). The manifest the device publishes includes the names each running app has open, so the inventory can show them.

A network connection to the internet is not one of these. The net service owns that connection. It copies payload bytes into a local socket an app is receiving on. Two apps do not share a TCP socket.

## How an app uses one

`bereg-api` is what app code calls. The vtable underneath is `bereg-abi`.

```rust
let mut cmd = host.socket(SocketKind::Datagram, "control.cmd", Cap::Packets(4)).await?;

let note = host.grant().alloc::<Note>()?;
note.set(sample);
cmd.send(note.as_bytes()).await?;

let mut buf = host.grant().alloc_slice(256)?;
let n = cmd.recv(&mut buf).await?;
```

`send` of a full socket awaits until the peer receives. `recv` of an empty socket awaits until a `send` happens. `Drop` of the socket handle removes this app from the waiter list. The last handle closes the ring when the ring is empty and wakes a parked peer with an error, so a deleted app does not leave another app blocked on an empty socket.

Datagrams larger than the MTU fail with `AllocError` or `TooBig`. They are not split. Stream writes may fill the ring partway and await for the rest.

## Wake

```mermaid
sequenceDiagram
  participant App as Listening app
  participant Sock as Socket ring
  participant Exec as Executor
  participant Src as Other app or kernel ISR

  App->>Sock: recv, ring empty
  Sock->>Exec: record app id as waiter, pending
  Src->>Sock: push one datagram or at least one byte
  Sock->>Exec: append this app to the ready queue
  Exec->>App: poll when this app reaches the front
  Sock-->>App: bytes copied into the app grant
```

The kernel writes the sender's image id into every datagram. The sender does not choose that id. `recv` returns the bytes and the id. A reply names that id as its destination and wakes only a waiter with that id. Other waiters stay parked. A datagram with no destination, including a kernel `try_send`, wakes the oldest waiter. Several unaddressed waiters still wake in the order they started waiting. The shared-socket rule is in [architecture/sockets.md](architecture/sockets.md#shared-socket).

The rule is: a successful push into a socket that has at least one matching waiter appends that waiter at its level. That is the same ready queue a `schedule` deadline uses. The waiter runs when its level is the highest that has an id and it is at the front of that level. A push into a socket with no matching waiter only fills the ring. The next matching `recv` returns immediately and does not need a wake.

One send is a stacked call instead of an append. The sender is inside `app_poll`, the next future in that poll is a reply `recv` that returns `Pending`, the oldest waiter is parked, and that waiter is not already on the call stack. The executor polls that waiter before the ready queue, on the sender's deadline. When that poll returns, the sender continues on the time left. Each future is updated in its own grant. A blown deadline reclaims the image on the CPU and the caller that armed it. `try_send` stays an append. The full rule is in [process management](architecture/process.md#stacked-call). The substeps and the gates are in the [step 4 plan](step4/plan.md).

An ISR uses `try_send`. It does not await. If the ring has room, the datagram is queued and the waiter is woken, which is the usual case because a waiting `recv` means the ring was empty. If the ring is full, `try_send` increments a drop counter on the socket and still does not enter the app. The listener observes the counter with a later `recv` error or a socket option, so a flooded app loses samples instead of stalling the interrupt.

Kernel event sockets are created by the board crate and bound to a driver. The temperature interrupt stores the sample and `try_send`s it. The app learns that the sample is ready only by being polled, which happens because the socket woke it.

A `schedule` deadline is the other wake. The timer interrupt queues the image, and the executor polls it. The PWM frame on a leased pin is not a wake. It updates the pin from the period and width the driver stored. The driver reads a command only when a later `poll` resumes it.

## Isolation and backpressure

The ring's buffers come from the kernel packet pool, not from either app's grant. `send` copies in. `recv` copies out, and it writes only the bytes the caller asked for, which is `len` of the destination `GrantBox` and not `capacity`. After `recv`, the sender's buffer can be reused and the receiver owns the copy in its grant. Neither side can write the other's memory. A write past `len` would land on the next slab block's header. The slice API does not offer that length.

Each socket names its cap at `open`. A datagram or a kernel event counts packets. A stream counts payload bytes, which is the cap a TCP copy uses on its local socket. The board caps both. A noisy app fills that cap and then awaits. It cannot grow the kernel pool. The call, the errors, and the two caps are in [architecture/sockets.md](architecture/sockets.md#cap). The board also sets how long a datagram may sit in the ring. A `recv` that empties the ring returns those packets to the pool. So does that timeout. Kill of the image that wrote them leaves the datagrams already in the ring until one of those two happens. The socket closes when the ring is empty.

## What stays out of a socket

The control interrupt that must hit a deadline does not notify an app and wait. It writes the hardware itself, in the kernel. A socket may carry a copy of that event for logging or for a slower app. The actuator update does not depend on that app being polled.

Cross-app calls are sockets, not function calls into the other binary. The vtable is only the kernel ABI. There is no way for app A to take the address of a function in app B.
