# Bereg

Bound Embedded Runtime, Enduring Grants. The name is [naming](naming.md).

One kernel image, many signed apps, one async executor per core. Apps are built and installed separately. They enter the kernel through a versioned ABI and talk to each other, and to kernel events, through sockets. The kernel hands out memory, processor time, and pins. Memory is an owned value returned by `Drop`. Time is a deadline the image arms with `sleep` or `schedule`. A pin is a lease management attaches and the kernel can take back.

The same kernel runs on the STM32H723ZGT6, on other Cortex-M parts, and on the ESP32. Timer interrupts and pin registers stay inside the kernel image. An installable driver is a signed binary that maps a socket command onto those kernel services. Replacing the driver does not move the interrupt.

The areas are indexed in [architecture/README.md](architecture/README.md). Boot and the port sit above that table.

Related docs:

- [Process management](architecture/process.md)
- [App install, update, and delete](app-lifecycle.md)
- [Sockets](sockets.md)
- [App design example: gimbal and zoom](app-design-example.md)
- [Peripheral simulations](architecture/peripheral-simulations.md)
- [Implementation plan](implementation-plan.md)
- [Naming](naming.md)

## Modules

| Module | Runs where | What it owns |
|---|---|---|
| Boot contract | MCUboot or ESP-IDF bootloader | Signature and A/B slots for the **kernel** image. Not written here. |
| `bereg-port` | One crate per family, plus `bereg-port-host` for Mac tests | Clocks, vectors, static MPU seatbelt, watchdog, the flash device, the data disk, "start the executor". The host crate substitutes a mock clock, a pin log, a flash file for slots, and a byte array for the flash device. |
| `bereg-alloc` | In the kernel image | Grants, slabs, the socket-buffer pool. |
| `bereg-kernel` | In the kernel image | Executor, app loader, ready queue, sockets, supervision, time, faults. On kill it calls the pin service. |
| `bereg-abi` | Header shared by kernel and apps | Version number, C vtable, app header layout. No generics. |
| `bereg-api` | Linked into each app and each installable driver | Safe Rust wrappers over the vtable. The only crate an app or driver may import. |
| `bereg-services` | In the kernel image | The key-value map, the log, network, management client, the pin service, and the chip services a driver may call (PWM, capture). Registers live behind the port. |
| `board` | Linked into the kernel image | Compiles `board.toml` into the descriptor: pin catalog, the modes each pin can take, allowed periods, idle level, slot map, and the grant RAM pool. |
| `apps` | One signed binary per app or driver, fixed flash slot | One `poll` entry each. Depend only on `bereg-api`. |
| Build server | Off device | Audit, ABI pin, sign each artifact, desired-set command, inventory. |

`bereg-kernel` never names a peripheral register. An app never names one either. An installable driver never names one either. If a register appears outside `bereg-port` or a kernel chip service, the boundary has leaked.

```mermaid
flowchart BT
  apps[signed app binaries]
  api[bereg-api]
  abi[bereg-abi]
  services[bereg-services]
  kernel[bereg-kernel]
  alloc[bereg-alloc]
  port[bereg-port]
  board[board crate]
  boot[MCUboot or ESP-IDF bootloader]
  build[Build server]

  apps --> api
  api --> abi
  kernel --> abi
  services --> kernel
  kernel --> alloc
  kernel --> port
  board --> kernel
  board --> services
  board --> port
  build --> apps
  build --> boot
  boot --> board
```

Arrows mean "depends on". The kernel binary does not link the apps. The bootloader checks the kernel signature and jumps to it. The kernel loader checks each app signature and the ABI version, then polls the app.

## Boot and the ports

The short page is [boot and port](architecture/boot.md). Startup of the kernel is the same everywhere. Copy `.data`, zero `.bss`, program the MPU seatbelt once, verify app slots, start the executor. There are no page tables on Cortex-M. The ESP32 flash-cache map was already built by its bootloader. The host port skips the seatbelt and the bootloader. The test calls the loader on a flash file.

The Cortex-M port starts RTIC. Hardware interrupts stay above the executor. Embassy runs at the lowest RTIC priority. The timer interrupt can therefore enter during a spinning `poll`, abandon that image, and let the executor poll the next one. The watchdog kick stays in that interrupt. The budget and the kill are in [process management](architecture/process.md).

The ESP32 port starts one FreeRTOS task on the application core and runs that same executor inside it. The network stack is the same source as on Cortex-M, polled from the net service on that core. The protocol core runs the Wi-Fi and Bluetooth drivers when the board uses them. Apps are not FreeRTOS tasks. The stack and the drivers are [networking](architecture/networking.md).

```mermaid
flowchart TD
  subgraph cortex [Cortex-M port including STM32H723]
    mcuBoot[MCUboot checks the kernel]
    loaderM[Kernel loader checks each app slot]
    rtic[RTIC owns interrupt priorities]
    mac[Ethernet MAC driver]
    stackM[The same network stack]
    execM[Embassy at the lowest priority]
    mcuBoot --> loaderM --> rtic --> execM
    mac --> stackM
    stackM --> execM
  end

  subgraph esp [ESP32 port]
    idfBoot[ESP-IDF bootloader checks the kernel]
    loaderE[The same app loader]
    radio[Protocol core runs the Wi-Fi and Bluetooth drivers]
    task[One FreeRTOS task on the app core]
    stackE[The same network stack]
    execE[The same executor]
    idfBoot --> loaderE --> task --> execE
    radio --> frames[Frame queue into the stack]
    frames --> stackE
    stackE --> execE
  end

  subgraph host [Host port on the Mac]
    flashFile[Flash file stands in for slots]
    loaderH[The same app loader]
    mockClock[Test advances the mock clock]
    timerH[The same timer handler]
    pinLog[Pin edge log]
    fake[Fake net driver]
    stackH[The same network stack]
    execH[The same executor]
    flashFile --> loaderH --> execH
    mockClock --> timerH
    timerH --> pinLog
    timerH --> execH
    fake --> stackH
    stackH --> execH
  end

  execM --> kernel[bereg-kernel]
  execE --> kernel
  execH --> kernel
```

### Host simulator

`bereg-port-host` is how the kernel runs in a Mac test with hardware mocks. The kernel services are the ones a driver calls on a board. The port underneath them is swapped.

The mock clock holds virtual time in microseconds. The test advances it. When the advance crosses a deadline, the port calls the kernel timer handler. That is the same function the Cortex-M vector and the ESP32 timer ISR call. The handler queues an image whose `sleep` or `schedule` deadline has passed. It also emits one PWM frame for each leased pin that has a stored period and a stored pulse, once that period has elapsed. Those two numbers are the ones the driver stored on that lease. A pin with no lease emits nothing. The MG996 driver in the step 6 test stores 20 ms. The test does not wait that long of wall time.

Pins are a log the test reads. Each leased pin stores edges as time and level. `pin_set_pulse` stores a width. The timer handler is what records the high edge and the low edge. A 1500 µs pulse is those two edges 1500 µs apart on the mock clock. The frame does not poll the driver. A `schedule` deadline does.

Flash slots are a file. Driver install programs the inactive half of that file and commits the record. The loader reads the same file. Capture is the other direction: the test appends an encoder sample and the port `try_send`s it on the kernel-event socket, which wakes the precise gimbal driver.

The network stack on the host is the same source as on the boards. The test injects one frame through a fake driver, and the net service copies the payload into a local socket.

The test invokes the timer handler between polls. A timer that arrives while an app is inside `poll` is a Renode gate, because the host process has no NVIC priority. The crystal, the electrical pin, the MPU fault, and the radio stay on the device list. The pulse width the mock recorded is the number the H723 timer channel has to reproduce.

Other Cortex-M chips reuse `bereg-port-cortex-m`. M0+ parts that have no MPU skip the seatbelt. M33 TrustZone stays off. A Cortex-A board, including the STM32MP1 A7, would be a new port. The MP1's Cortex-M4 can use the Cortex-M port as it stands.

## Slots

The kernel occupies an A/B pair so a kernel update can roll back. Apps and drivers use the layout in [apps](architecture/apps.md). An erase above 16 KB packs them into one compacted pair, and an install copies the images that stay. An erase of 16 KB or less gives each image its own previous copy, so installing one image does not rewrite the others.

On the ESP32, flash erase is 4 KB and each image has its own half. On the STM32H723, internal flash erases in 128 KB blocks, so the apps share one compacted pair. A board with external QSPI stores app slots there, erases 4 KB, and each image has its own half again. The kernel stays in internal flash.

An app is linked at the slot's fixed address. The loader does not relocate it. The header starts the slot:

```rust
#[repr(C)]
struct AppHeader {
    magic: u32,
    abi: u16,
    grant_bytes: u32,
    window_bytes: u32, // 0 when this image lends nothing. The span sits between the scope and the stack.
    entry: extern "C" fn(*mut AppCtx) -> PollStatus,
    pin_count: u16,
    pins: *const PinNeed, // inside this image
}
```

This is the header step 5 substep 5.2 compiled. The field order is the [signature](architecture/board.md#signature). Step 6 adds `kind`, `version`, `name`, `protocol`, `binding`, and `capabilities` into this struct.

The signature covers the header and the body. The public key lives in the kernel. A slot with the wrong ABI, a bad signature, or an entry outside the slot is not polled. The previous copy of that image stays active.

## Installable drivers

A driver is the same kind of signed binary as an app: own slot, own grant, own `poll`, sockets for every byte it exchanges with an app. Step 6 records `kind`, the binding name, the capability bits, and the protocol in this header. The loader then checks that the capability bits are pin modes and that the protocol number is the command schema the peer app sends.

The pin entries are null when the image's pin list is empty. The list is one mode per pin the image needs. Install attaches nothing. Management attaches a catalog pin to an index. The image asks whether an entry is leased. The calls and the argument widths are the [signature](architecture/board.md#signature).

## Board descriptor and the pin service

`board.toml` is the descriptor for one PCB. The board crate compiles it into a static table linked into the kernel. The device does not parse the file at boot. The H723 crate and the Mac test compile the same kind of table. The port underneath is what changes.

```toml
ram_bytes = 65536
grant_cap = 8192

[[timer]]
id = "tim3"
periods_us = [20000]

[[pin]]
id = "tim3.ch1"
timer = "tim3"
modes = ["pwm", "gpio"]
idle = "low"
```

The table says which pins exist, the modes each one can take, the periods a timer allows, and the idle level when nothing holds the row. It also says how much RAM the loader may hand to grants, and the cap on one grant. Changing this file is a new kernel image. The file does not name an image.

The pin service in `bereg-services` is the only code that reads that table and changes a pin. Install remembers the image's pin list and writes no row. `reassign(pin, image, index, mode)` is the management command that creates a row. The row names `mode`. The image calls the pin functions by index. The finished signature is eleven entries at `ABI_VERSION` 4, in [board management](architecture/board.md#signature). The vtable in this tree fills the prefix through `pin_set_pulse`. Substep 5.8b is when this page names each call the vtable has. The service refuses a period off that timer's list. The timer interrupt stays in the service and emits a frame only for a leased pwm entry that has a stored period and pulse. On uninstall or kill, `bereg-kernel` calls the service. The service drops that image's rows, stops the channels, and drives the idle level. The pin stays free. The image is not the pin manager.

An image asks whether an index is leased. It does not open `board.toml` and it does not see the pad or the catalog id. Some of its entries may be leased while others are not. The inventory prints each config row: the pin and the image that holds it.

`pin_set_period` stores the frame the driver selects. An MG996 driver stores 20 ms. A faster servo stores a shorter period from that timer's list. `pin_set_pulse` stores the width. The timer interrupt applies both and does not call the driver. `sleep` and `schedule` are a different deadline: they decide when the executor resumes the future. The frame keeps pulsing while the lease holds both numbers.

One binding has one active driver. A second driver for `gimbal` replaces the first. Two product apps can run beside it. They talk to the driver only on the binding's datagram socket. The worked example is [gimbal and zoom](app-design-example.md). Install and uninstall of that slot are specified in [app lifecycle](app-lifecycle.md). A test puts a virtual servo or a virtual microphone on the other side of a pin as in [peripheral simulations](architecture/peripheral-simulations.md).

## Async design

There is one executor, in the kernel. An app is a `poll` function the kernel calls. Inside the app, `bereg-api` still presents `async fn run(host)`. A host call that cannot finish returns pending and stores this app as the waiter. The kernel does not contain the app's future type. It only knows the app id and the entry address. The poll budget, the parked case, and the two ways an image is killed are in [process management](architecture/process.md).

```rust
// What the loader actually calls. bereg-api implements this.
extern "C" fn app_poll(ctx: *mut AppCtx) -> PollStatus;
```

`Host` methods are the vtable in `bereg-abi`, specified as the [platform API](architecture/platform-api.md): sleep, socket open, socket send, socket recv, grant alloc, grant free, and the pin calls in the [signature](architecture/board.md#signature). That signature is eleven pin entries at `ABI_VERSION` 4. The vtable in this tree fills the prefix through `pin_set_pulse`. They are function pointers. The compiler cannot inline them into the app, and that is the accepted cost of installing apps separately. A sensor read or a socket wait hides those cycles. A hardware deadline never uses the vtable. It is an RTIC handler in the kernel. The driver call stores a period or a pulse width. The timer interrupt is already running.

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
  Exec->>App: poll when this app reaches the front
  Abi-->>App: the datagram, in the app grant
```

Rules:

- Hardware interrupts run kernel code only. They enqueue an event, wake a socket, or queue an image whose `schedule` deadline has passed. They do not branch into an app. A PWM frame updates the pin and does not queue the driver.
- Each image has a level the board sets. The ready queue is one FIFO list per level, and the executor polls the highest level that has an id. A `sleep` or `schedule` deadline appends that image at its level. A socket write appends a waiting `recv` the same way. A stacked call polls the waiter next on the caller's deadline, ahead of every level, then continues the caller on the time left. Each future is updated in its own grant. An image already on the call stack is not pushed. When that deadline passes, the image on the CPU and the caller that armed it are both reclaimed. A PWM frame does not append anyone. The rules are in [process management](architecture/process.md#stacked-call).
- `Host` is not `Send` to the ESP32 protocol core. That core runs the Wi-Fi and Bluetooth drivers and pushes frames. The network stack and the net service run on the application core and write the local socket. [Networking](architecture/networking.md).
- Each app and each driver has a fixed stack at the top of its grant. The kernel switches to that stack for `poll` and switches back when `poll` returns. A higher level inside the switch budget resumes that same stack after the higher image returns. A fault, a kill command, or the stuck budget restores the kernel stack and does not resume the image. The grant is then reclaimed without running that image's destructors. The other images keep running. [Process management](architecture/process.md). [Kill and reclaim](step1/findings.md#kill-and-reclaim).
- A `poll` that disables interrupts cannot be abandoned that way. The watchdog, kicked from an interrupt, resets the chip if the executor stops making progress. The build lints a loop with no `.await`.
- Kernel services are futures of the kernel executor. PWM, capture, storage, and the network stay there. An installable driver calls those services. It is not a substitute for them.

## Memory

The type is a compile-time label. The runtime object is a pointer plus a length. Free is `Drop`, which pushes a block back onto a freelist. There is no map from address to owner.

| Type | Where it lives | Free |
|---|---|---|
| `GrantBox<T>` | A slab inside that app's grant. Size classes 32, 64, 128, 256, and the MTU. | `Drop` returns the block to that class. |
| `Packet` | The kernel pool used by sockets and the network. | `Drop`, or completion of a send, returns it. |
| `Scope` | A bump pointer inside the grant. | Reset when the scope ends. |

Each installed app gets one grant, sized by its header and capped by the board descriptor. The top of that grant is the image's stack. The rest is the slab and the scope. The kernel does not take bytes from another grant while the image is alive. On kill it takes the whole region back, zeroes it, and does not run `GrantBox` or `ScopeBuf` destructors. Socket payloads are copied into the kernel pool and copied out into the receiver's grant. Apps never hold a pointer into another app or into the kernel heap.

Three reports count bytes. None of them returns a pointer.

| Who asks | What it receives |
|---|---|
| The running image, `grant_stats` | Its own grant: region, stack, slab used and free, scope used, and the live and freelist counts of each size class. |
| The running image, `device_memory` | The grant RAM pool: size, bytes reserved by grants, bytes still unreserved. Once sockets exist, also the packet pool used and free. Totals only. |
| The kernel inventory | Every image's name, grant size, and slab and scope bytes in use. |

A running `alloc` cannot grow its grant from unreserved RAM. That number is what the loader can still give the next install. The loader refuses a header whose `grant_bytes` is above the descriptor cap or above the unreserved bytes. The calls, the structs, and the byte rules are in [memory](architecture/memory.md). The vtable entries and the inventory lines are [observability](architecture/observability.md).

Allocation failure is `Err(AllocError)`. Apps are linted against `unwrap`. Interrupt handlers use `try_send` on a socket and do not allocate.

## What is written, and what is reused

Written:

- `bereg-alloc`, `bereg-kernel`, `bereg-abi`, `bereg-api`
- the network stack: IPv4, IPv6, UDP, TCP, HTTP, and QUIC, from the lwIP ideas for IP, not the lwIP sources
- `bereg-port-host`, `bereg-port-cortex-m`, and `bereg-port-esp32`
- one `board` crate per PCB
- the management client and the build pipeline

Reused:

- MCUboot, or the ESP-IDF bootloader, for the kernel image only
- Embassy executor and `embassy-time`
- RTIC on Cortex-M
- Embassy chip HALs on STM32 and the other Cortex-M families
- `sequential-storage`, for the shared key-value map and the append-only log
- ESP-IDF for the ESP32 Wi-Fi and Bluetooth drivers, the SPI flash device, and flash encryption

Not written: a bootloader, a filesystem, page tables, a thread per app, a global heap map, a loader that relocates arbitrary machine code.
