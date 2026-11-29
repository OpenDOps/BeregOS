# Process management

There is one executor and no scheduler. An app and a driver are the same kind of image: one `poll` entry, one grant, one stack. The kernel calls `app_poll` on that image's stack. It switches away when `poll` returns, when a higher level's switch budget is due, or when the stuck budget kills the image. The timer interrupt stays in the kernel. It queues a wake or notices a deadline. The executor starts the next image.

`.await` is Rust. The compiler turns `async fn run` into a state machine inside the app binary. `bereg-api`, linked into that binary, implements `app_poll` and the futures the app awaits: sleep, schedule, socket open, send, recv, reply, a lend of the transport window, and, for a driver, pin alloc and the other capability calls its header allowed. When a future cannot finish, it returns `Pending`. That return leaves `app_poll`. The kernel does not contain the app's future type. It only knows the app id and the entry address.

The return is the liveness signal. The app does not kick a watchdog and does not report a heartbeat of its own.

```rust
// What the loader actually calls. bereg-api implements this.
extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus;
```

```mermaid
sequenceDiagram
  participant App
  participant Abi as bereg-abi vtable
  participant Exec as Kernel executor
  participant Sock as Socket
  participant Irq as Kernel ISR

  App->>Abi: recv await
  Abi->>Exec: pending, app id stored on the socket
  Irq->>Sock: push one datagram
  Sock->>Exec: append this app to the ready queue
  Exec->>App: poll when this level is the highest with an id
  Abi-->>App: the datagram, in the app grant
```

Hardware interrupts run kernel code only. They enqueue an event, wake a socket, or queue an image whose `schedule` deadline has passed. They do not branch into an app. A PWM frame updates the pin and does not queue the driver. A gpio sample and a pdm sample call [notify](#notify).

Each image has a level. The board sets it on the image record. The ready queue is one FIFO list per level. The executor polls the highest level that has an id. Within that level it polls the front and appends new ids at the back. An id already queued is not added again. A socket write is one way onto that queue: `send` or `try_send` into a socket with a waiting `recv` appends that waiter at its own level. It runs when its level is the highest that has an id and it is at the front of that level. The other way on is a `sleep` or `schedule` deadline. The timer handler appends that image when the deadline has passed. The first poll after a successful load also runs the image. A PWM frame does not. A stacked call is the exception: the waiter is polled next on the caller's deadline, ahead of every level, and the caller continues on the time left. The rules are [below](#stacked-call).

## Life of an image

1. The loader accepts the slot: signature, ABI, entry inside the slot. A driver also has to name a binding, capability bits that are pin modes, and the protocol the peer app sends. A slot that fails is not polled. The previous half stays active.
2. The kernel reserves one grant, capped by the board. The stack sits at the top. The slab and the scope sit under it. `window_bytes` on the header reserves the span between the scope and the stack. `Grant::new` zeroes the region.
3. The executor calls `app_poll` on that stack with the stuck budget armed. A start error, or a first `poll` that passes the stuck budget, commits the slot back to the previous half. The other images keep running.
4. After that, the image is in the poll cycle below. It runs only while the executor has called it. Between calls it is parked, or it is not installed.
5. Delete, uninstall, a fault, or a failed liveness check kills it. A driver kill revokes its pin leases first: the frame stops, and the pin goes to the catalog idle level. Reclaim zeroes the grant and does not run `Drop`. The executor then polls whoever is next, on that image's own stack.

Install, update, and delete of the slot are in [app lifecycle](../app-lifecycle.md). What reclaim does to the grant bytes is in [kill and reclaim](../step1/findings.md#kill-and-reclaim).

## One poll

Two clocks run while an image is on the CPU. The switch budget is how long this poll may keep going after a higher level is queued, so it can still reach an `.await`. The stuck budget is how long this poll may occupy the CPU before the kernel kills it. The board sets both. The switch budget is the shorter one. Time parked or preempted counts for neither. Unset, a higher level waits for `.await`. Zero, that level runs as the interrupt returns.

```text
kernel enters camera poll, records stuck deadline = now + stuck budget
camera runs until an .await
app_poll returns Pending
kernel clears both deadlines and switches back to its own stack
later, a socket write or a schedule deadline appends the camera at its level
the executor polls it when that level is the highest with an id, and the camera is at the front of it
```

```text
camera grant
  [ stack | slab and scope ]
       ^
       kernel SP points here only while camera is inside poll

gimbal driver is parked on motion.command
its stack is not current
```

A parked app, waiting on `recv`, `sleep`, or `schedule`, has already returned. It is healthy and is not killed. A camera waiting for the next command is idle, not stuck.

Waking is a socket, a deadline, or [`notify`](#notify). A socket or a deadline appends the image at its level, except a stacked call. The executor polls a stacked callee before it pops any level, and that poll spends the caller's deadline. Otherwise it polls the front of the highest level that has an id, on that image's stack, and arms that image's stuck budget. A higher level queued during the poll also arms the switch budget. The hardware interrupt that produced the bytes, or that noticed the deadline, stays in the kernel. `try_send` enqueues and wakes. It does not enter the image. A PWM frame is not a wake.

## Notify

`notify(image)` appends that image at its level. It is idempotent. A call while the image is parked, absent from the level queue, and not the waiter of a stacked call appends it once. A call while the image is in the level queue, is that waiter, is on the CPU, or is already appended leaves the existing wake. The stacked poll stays next, and the caller resumes on the time left. The `schedule` deadline stays armed. After the image has been polled, a later `notify` may append it again. `notify` does not finish `schedule` or `sleep`, and it does not poll the image.

A gpio sample and a pdm sample call it, once per reader the sample is for. The frame handler does not. An image whose kill has started is not notified.

Each app and each driver has a fixed stack at the top of its grant. The kernel switches to that stack for `poll` and switches back when `poll` returns. A higher level queued inside the switch budget resumes that same stack after the higher image returns. The future stays where the preempted poll is writing it. A fault, a kill command, or the stuck budget restores the kernel stack and does not resume the image. The grant is then reclaimed without running that image's destructors. The other images keep running.

## Schedule

`sleep` and `schedule` are one kernel call. The image passes the duration. An image that awaits it is selecting when it runs next. The camera uses it for a one-shot sleep. A command driver parks on `recv` instead, so a stacked call can enter it. The frame period is `pin_set_period`, not this call.

```text
image calls schedule(period) and app_poll returns Pending
timer interrupt sees the deadline
  it appends this image at its level
  it does not call the future
executor polls the image when its level is the highest with an id, and it is at the front of that level
  the future continues on the line after schedule
  it arms the next deadline by awaiting schedule again
```

The kernel keeps one deadline for the image. A tick that arrives while that poll is still in progress does not start a second copy of the future. The next deadline is armed when the image awaits `schedule` again.

The frame on the pin is a different number. The driver stores it with `pin_set_period` on a leased index. The timer interrupt emits that frame whether or not the driver is due to run. The command driver parks on `recv`. That parked `recv` is what a stacked call continues.

## Stacked call

A stacked call is three polls on one stuck deadline. The caller returns at its reply `recv`. The waiter runs next, as its own `app_poll` on its own stack, ahead of every level. The stuck deadline armed when the outermost caller entered `app_poll` stays armed. The waiter does not arm a stuck budget of its own, and the switch budget stays unarmed for this call. When that poll returns, the caller runs again on the time left, `deadline - now`. Each future stays in its own grant and is updated in place. The executor does not copy a future. The stack holds caller ids, so a waiter can itself call further. The ready queue waits while a caller is on that stack.

The gimbal driver parks on `motion.command`. The camera sends one datagram there and awaits `motion.status`.

```rust
pub struct Incoming {
    pub len: usize,
    pub sender: u32,
}

pub fn send<'a>(
    socket: &Socket,
    bytes: &'a [u8],
) -> impl Future<Output = Result<usize, SocketError>>;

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

`send` followed by `recv` in the same poll is the push. `reply` names `Incoming.sender`, so the camera that sent the command is the image resumed. `recv` writes a copy into the caller's grant.

```rust
let command = socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))?;
let status = socket(SocketKind::Datagram, "motion.status", Cap::Packets(4))?;
send(&command, &yaw_pitch).await?;
let mut buf = [0u8; 4];
let answer = recv(&status, &mut buf).await?;
```

The driver is already parked on the command. The stacked poll copies the datagram into `buf` and continues at the line after `recv`.

```rust
let command = socket(SocketKind::Datagram, "motion.command", Cap::Packets(4))?;
let status = socket(SocketKind::Datagram, "motion.status", Cap::Packets(4))?;
let mut buf = [0u8; 8];
let message = recv(&command, &mut buf).await?;
reply(&status, b"ok", message.sender).await?;
```

A driver that calls further uses the same pair on a second socket. The deadline that stays armed is the camera's. The datagram the inner image already sent is what the driver's next `recv` returns.

```rust
let drive = socket(SocketKind::Datagram, "drive.command", Cap::Packets(4))?;
let drive_status = socket(SocketKind::Datagram, "drive.status", Cap::Packets(4))?;
send(&drive, &inner).await?;
let mut got = [0u8; 4];
let from_zoom = recv(&drive_status, &mut got).await?;
```

```mermaid
sequenceDiagram
  participant Cam as Camera
  participant Exec as Executor
  participant Cmd as motion.command
  participant Drv as Gimbal driver
  participant St as motion.status

  Cam->>Cmd: send the command datagram
  Cam->>St: recv returns Pending, camera future stored in its grant
  Exec->>Exec: push the camera id, camera deadline stays armed
  Exec->>Drv: app_poll on the driver stack, same deadline
  Note over Exec: the ready queue is not popped
  Cmd-->>Drv: command copied into the driver grant
  Drv->>St: send the status datagram
  Drv->>Cmd: recv returns Pending, driver future stored in its grant
  Exec->>Cam: pop, app_poll, time left is deadline minus now
  St-->>Cam: status copied into the camera grant
```

The executor pushes a call when all of these hold:

1. The caller is the image on the CPU. In this poll it has sent one datagram, and the next future is a `recv` that returns `Pending`. That return writes the caller's future in its grant.
2. The waiter for this datagram is parked. A reply names the caller id, so the waiter is that image. A datagram with no destination uses the oldest waiter. That waiter is not in the ready queue.
3. That waiter is not already on the call stack. The current image counts as on the stack. A cycle is not pushed: the datagram stays in the ring, and the sender's reply `recv` parks.
4. The sender is an image poll. `try_send` from an interrupt appends the waiter and does not push.

The command is copied into the ring. The caller id is pushed. The caller's stuck deadline stays armed. The executor saves its context and switches to the waiter's stack. The timer's stack restore returns to that save. The timer checks that same stuck deadline.

When the waiter's `app_poll` returns `Pending` before that deadline, its future in its grant is whatever that poll wrote. The caller that pushed this waiter is next, ahead of the ready queue. The executor pops it and switches to its stack. The deadline is unchanged. The time left is `deadline - now`. This is the same whether the waiter sent the reply or parked on another `recv`.

If the reply datagram is in the ring, this poll copies it into the caller's grant and continues at the line after the `recv`. The ready queue still waits, and this poll may push another call.

If the reply ring is empty, the resumed `recv` returns `Pending` again and the caller parks. The executor then resumes the next caller on the stack the same way. When the stack is empty it polls the highest level that has an id.

```text
camera poll returns Pending, camera id pushed, camera deadline stays armed
driver poll runs on that deadline
driver sends status and awaits recv
driver poll returns Pending before the deadline
camera poll continues, time left is deadline minus now
status is copied into the camera grant

driver poll returns Pending without sending status
camera poll continues on the time left
motion.status is empty, so the camera recv returns Pending
camera parks, deadline cleared
executor polls the highest level that has an id
```

The image on the CPU is the one a stuck budget kills. Its future is left as the abandoned poll wrote it, and reclaim zeroes that grant, so there is no cursor to restore. A switch budget leaves that future in place and resumes the same stack.

```text
1. Timer IRQ. The gimbal is on the CPU. The camera deadline has passed.
2. Kernel stack restored. The gimbal poll is not resumed.
3. The gimbal is reclaimed. Its pin leases are revoked first. The grant, including the half-written future, is zeroed. There is no second copy of that future.
4. The camera is reclaimed. The deadline that passed was its stuck budget.
5. A caller id still on the stack is popped and appended. Its future is already at its reply recv. Its next poll uses its own stuck budget. A datagram already in the ring is copied into that recv. The socket closes when the ring is empty, and that recv then observes the closed socket.
6. The executor polls the highest level that has an id.
```

A deeper chain spends that same camera stuck deadline. The camera called the gimbal, the gimbal called the zoom, and the deadline passes during the zoom poll. The zoom and the camera are reclaimed. The gimbal id is appended. Its next poll uses the gimbal stuck budget. A datagram the zoom already sent stays in the ring for that recv. An empty ring closes, and the recv observes the closed zoom socket.

A send with no pending reply `recv` in that poll appends the waiter. A waiter already in the ready queue stays a single entry, and the caller parks. A waiter already on the call stack is not pushed.

```text
camera is pushed, waiting on the driver's reply
driver sends to the camera and awaits a reply
the camera is already on the call stack, so it is not pushed
driver poll returns Pending
the camera poll continues on the time left
```

Apps are polled by one executor. On the STM32H723 that is the only core. On the ESP32 it is the application core. The protocol core runs the Wi-Fi and Bluetooth drivers and does not run images. The callee's grant is entered only by its own `app_poll`. A command that fits a size class is copied through the two rings. A larger span is lent, as [the next section](#a-transport-window) describes.

## A transport window

A datagram above 1500 bytes does not enter a socket. The slab and the scope both stop at that size. The transport window is memory in the caller's grant, between the scope and the stack. The stacked call passes a pointer and a length. The receiver writes the response into that same span and sets the last byte. The receiver's grant does not receive a copy. The receiver's poll still runs on the receiver's stack and spends the caller's deadline.

The gimbal command stays a socket copy. It is a few integers. The transport window is for a frame or a sample block.

```rust
pub const KERNEL_ID: u32 = u32::MAX;

pub struct LendSpan {
    pub ptr: *mut u8,
    pub len: u32,
}

pub fn window() -> Option<LendSpan>;

pub fn lend_to(callee: u32, len: u32) -> impl Future<Output = Result<(), i32>>;

pub fn accept_lend(len: u32) -> impl Future<Output = Result<LendSpan, i32>>;

pub fn lend_now(callee: u32, len: u32) -> (i32, LendSpan);

pub fn lend_into(callee: u32, len: u32, out: &mut LendSpan) -> i32;

pub lend: extern "C" fn(
    ctx: *mut AppCtx,
    callee: u32,
    len: u32,
    out: *mut LendSpan,
) -> i32;
```

`window()` is `lend` with `KERNEL_ID` and a length of 0. It returns this image's span and does not suspend. `None` means the header reserved no window.

`lend_to` is the owner's await. A `len` that fits returns `Pending` from this poll. The executor pushes the owner and polls `callee`. When that poll returns, `lend_to` completes with `Ok`. A `len` above `window_bytes`, or a `len` of 0, completes with `Err(-1)` and leaves `out` unchanged. The executor stays with the owner.

`accept_lend` is the callee's await. While the executor holds the lend, a `len` within that span yields the pointer and the requested length. The bytes are the owner's window. A poll that holds no lend stays pending, and `lend_now(KERNEL_ID, len)` on that poll returns `-1` and a null span. `lend_into` with a `len` above the held span returns `-1` and leaves `out` unchanged.

The owner fills the window, clears the last byte, and awaits the lend. After `Ok`, that byte is the completion word. A zero byte means this poll returns `Pending` again, and the window stays as the owner wrote it. The callee writes the body, then the last byte, and returns. That return resumes the owner.

```rust
async fn send_frame(driver: u32, frame: &[u8]) {
    let span = window().expect("window");
    let last = span.len as usize - 1;
    unsafe {
        ptr::copy_nonoverlapping(frame.as_ptr(), span.ptr, frame.len().min(last));
        *span.ptr.add(last) = 0;
    }
    lend_to(driver, span.len).await.expect("lend");
    if unsafe { *span.ptr.add(last) } == 0 {
        core::future::pending::<()>().await;
    }
}
```

```rust
async fn take_frame() {
    let span = accept_lend(16).await.expect("span");
    let last = span.len as usize - 1;
    unsafe { *span.ptr.add(last) = 0x5A };
}
```

The driver's future keeps the span for this poll only. The pointer is dropped when `take_frame` returns.

```text
camera poll fills its transport window and returns Pending
camera id pushed, camera deadline stays armed
the executor holds pointer + length, and nothing else from that grant
driver poll runs on that deadline
  the driver reads and writes only that span
  the driver writes the response there and sets the last byte
  the pointer is not stored in the driver future
driver poll returns Pending
the pointer is dropped
camera poll continues on the time left and reads its own transport window
```

The owner awaits the lend the way it awaits a reply `recv`. The future in the owner grant records that await. The transport window bytes stay where they are. `reserved` on the pool does not change. The driver's slab does not grow.

The receiver sets the last byte last. The caller's next poll trusts the body only when that byte is set. The receiver does not call a wake. Returning from `app_poll` resumes the caller. The executor polls the caller next and drops the pointer. A return that leaves the last byte unset parks the caller, the same as an empty reply ring. The bytes stay as the caller wrote them.

The owner's deadline covers the driver's poll. When it passes, the driver is reclaimed and the owner is reclaimed with it. The transport window is zeroed with the owner grant. The pointer dies with the driver poll. There is no snapshot of the driver future.

An image already on the call stack is not lent a transport window. The owner's poll parks, and the waiter is appended if it is not already queued.

Both calls are [step 4](../implementation-plan.md#step-4-two-calls). The substeps and the gates are in the [step 4 plan](../step4/plan.md).

## Response budgets

The board crate sets the switch budget and the stuck budget. The image does not. `bereg-api` returning from `app_poll` is the clean handoff. The switch budget expiring is the preempt. The stuck budget expiring is the kill.

| Image | Stuck budget | What fits in it |
|---|---|---|
| Gimbal or zoom driver | Short | Store a period and a pulse on a leased index, return at the next `.await`. |
| Camera app | Longer | Parse one command and await the socket. |
| Pin frame | The period stored on a live lease | The timer interrupt applies the stored width. It is not a poll budget. The frame exists only while the lease does. |
| Chip watchdog | The whole device | Fires when the kernel itself stops making progress, including when a `poll` has disabled interrupts so the timer cannot enter. |

The switch budget is armed only while a higher level is queued and this image is on the CPU. A same level or a lower level waits for `.await`. An empty queue leaves the switch budget unarmed, and the poll runs on until `.await` or the stuck budget. A stacked call does not use the switch budget. The callee runs next and spends the caller's stuck budget.

`pin_set_pulse` only stores the width. `pin_set_period` only stores the frame. The driver stuck budget is the time to compute the next width when the driver is polled from its level. A stacked call spends the outermost caller's stuck deadline instead. The driver stuck budget is not the time the servo is allowed to move. The board crate lists the periods a timer may take. The driver picks one. Twenty milliseconds is the period an MG996 driver stores, not a period compiled into the kernel.

## A poll that never awaits

A stuck `poll` is one that never reaches an `.await` and then passes its stuck budget. The state machine never returns, so `app_poll` does not return, and the stuck deadline stays armed while that image is on the CPU.

The timer interrupt sees the image on the CPU. A higher level is queued and the switch budget is due: the kernel leaves that image's stack in place, pauses its stuck budget, and polls the higher level. When that poll returns, the kernel returns into the preempted poll and arms the stuck deadline again with the time that was left. The future is not copied. The interrupt does not call `app_poll` for the preempted image a second time.

The stuck budget due: the kernel restores the kernel stack pointer saved for that poll and does not resume the image. That is the same stack switch already used to enter `poll`, run in reverse, from the interrupt. No second app is scheduled inside the interrupt. The executor then kills that image. When the deadline belongs to a stacked caller and the image on the CPU is a callee, that caller is reclaimed too, as [the stacked call](#stacked-call) describes. Otherwise the executor polls whoever is next.

```text
1. Timer IRQ. Housekeeping is on the CPU. A higher level is queued and the switch budget is due.
2. Housekeeping stack stays. Its stuck budget pauses. The future stays in its grant.
3. Executor polls the higher image on that image's stack, with that image's stuck budget.
4. The higher poll returns.
5. Kernel returns into housekeeping. The stuck deadline is armed with the time left.
```

```text
1. Timer IRQ. Camera poll is past its stuck budget. Gimbal driver is parked.
2. Kernel stack restored. Camera frames are left behind.
3. Idle is not required for an app. For a driver, the kernel revokes the pin leases first. The frame stops. The pin is driven to the catalog idle level.
4. Reclaim zeroes the camera grant. Its Drop does not run.
5. Executor polls the gimbal driver on the driver's own stack.
```

Reclaim, after the pin frame is stopped when the image is a driver, zeroes the region including the stack and hands the region back. A datagram that image already copied into a ring stays there until a `recv` empties the ring or the datagram's timeout passes. The board sets that timeout. The socket closes when the ring is empty, and a peer parked on that empty ring wakes with the socket closed. The packets return to the pool then. The other grant is untouched. Another binding's leased pins keep the period their own driver stored.

A fault and a kill command use the same stack restore when they arrive while that image's stack is current. Delete and uninstall are specified in [app lifecycle](../app-lifecycle.md). A grant that `bereg-alloc` has marked killed is reclaimed the same way, without panicking the kernel.

## A poll that returns and then ignores work

An image that returns `Pending` quickly and then ignores work is a different check. The deadline is already clear, because `poll` returned. The kernel writes one datagram on `os.live` and wakes the image. If the next `poll` returns without the runtime having observed that datagram, the executor kills it between polls. No stack restore is required.

Observing it means the `bereg-api` runtime inside that `poll` took the datagram. App code does not read `os.live` itself. A camera that is honestly parked on `recv` is woken, the runtime records the datagram, and the camera goes back to waiting. That `poll` is healthy.

`os.live` is a datagram, so the gate that checks it waits until [sockets](sockets.md) exist.

## If the timer cannot enter

If a `poll` has disabled interrupts, the timer cannot enter, neither deadline is checked, and neither the switch nor the kill runs. Apps have no API for disabling interrupts. The chip watchdog then resets the whole device. That watchdog is the backstop for a kernel that itself stops making progress. The per-app stuck budget is what keeps one stuck camera or one stuck driver from taking the other down with it. The watchdog itself is [boot and port](boot.md).

The build also lints a loop with no `.await`. The stuck budget is what happens when a binary does it anyway.

## On the Mac

Sleep and wake tests advance the mock clock and call `timer_handler` while the image is parked. The host thread is not preempted for those tests. The spin gates are the exception, and only those gates: the image is on its own stack, the kernel context was saved with `setjmp`, and a signal on that thread calls the same handler. The handler returns into the image when a higher level is inside the switch budget. It leaves that stack in place and polls the higher level when the switch budget is due. It `longjmp`s when the stuck budget is due. It does not call `app_poll` again for the image already on the CPU. Renode enters that same handler from the modeled IRQ. The host process has no NVIC priority. The numbers and the gates are in the [step 2 plan](../step2/plan.md).

## This step

This is step 2 of the [implementation plan](../implementation-plan.md). The crates, the vtable, and the gates are in the [step 2 plan](../step2/plan.md). It comes before sockets. Two images that only sleep are enough. There are no sockets and no pins in that step, so `os.live` and the pin revoke are specified above and gated later. The image calls sleep through the [platform API](platform-api.md).

## Related

- [Kill and reclaim](../step1/findings.md#kill-and-reclaim)
- [App install, update, and delete](../app-lifecycle.md)
- [Sockets](sockets.md)
- [Gimbal and zoom](../app-design-example.md)
- [Boot and port](boot.md)
- [Platform API and ABI](platform-api.md)
- [Board management](board.md)
- [Step 2 plan](../step2/plan.md)
- [Step 4 plan](../step4/plan.md)

