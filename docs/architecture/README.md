# Architecture index

Bereg. Bound Embedded Runtime, Enduring Grants. One kernel image, many signed apps, one executor. The name is [naming](../naming.md). Boot brings that kernel up. The table is what the kernel then owns. The [plan](../implementation-plan.md) is the build order: memory, process, sockets, the pin service, install, the network stack, the data disk, the counters, then the ports.

## Boot and port

[Boot and port](boot.md). The bootloader checks the kernel image. `bereg-port` copies `.data`, zeroes `.bss`, programs the MPU seatbelt, owns the vectors and the watchdog, and starts the executor. The host port substitutes a mock clock, a pin log, and a flash file.

Related: [Boot and the ports](../architecture.md#boot-and-the-ports), [If the timer cannot enter](process.md#if-the-timer-cannot-enter), [On the Mac](process.md#on-the-mac), [Cortex-M on Renode](../implementation-plan.md#step-10-cortex-m-kernel-on-renode), [Several slots on Renode](../implementation-plan.md#step-11-several-slots-on-renode), [ESP32 on QEMU](../implementation-plan.md#step-12-esp32-kernel-on-qemu).

## Areas

| | Area | What it owns |
|---|---|---|
| 1 | [Memory](memory.md) | One grant per image. The slab, the scope, and the stack. Alloc never borrows from another grant. |
| 2 | [Process](process.md) | `app_poll` on that image's stack. `sleep` and `schedule`. The budget kill. Interrupts stay in the kernel. |
| 3 | [Sockets](sockets.md) | Cross-app bytes and kernel events. A wake is the next `app_poll`. Pin registers are not this path. |
| 4 | [Platform API and ABI](platform-api.md) | `bereg-api` and the C vtable. The header version. The only way an image calls the kernel. |
| 5 | [Services](services.md) | Kernel code an image calls through that API. A service is not an installable image. |
| 6 | [Board](board.md) | The pin service. `board.toml`, the lease, and the frame period the driver stored. |
| 7 | [Storage](storage.md) | A flash device and a data disk. A shared key-value map and one append-only log. No filesystem. |
| 8 | [Networking](networking.md) | One stack on every chip: IPv4, IPv6, UDP, TCP, HTTP, and QUIC, written here. Peripheral drivers are shared per architecture and rebuilt for it. |
| 9 | [Apps](apps.md) | Install, update, delete, and the management command. One pair per image, or one compacted pair when the erase is above 16 KB. |
| 10 | [Observability](observability.md) | `grant_stats` for the running image, device totals, and the inventory's per-image lines. |

Board, storage, and networking are services. The services row is the rule they share. Each of those three has its own page for the resource it owns.

## Related

- Memory: [findings](../step1/findings.md), [step 1](../implementation-plan.md#step-1-memory)
- Process: [life of an image](process.md#life-of-an-image), [kill and reclaim](../step1/findings.md#kill-and-reclaim), [step 2 plan](../step2/plan.md), [step 4 plan](../step4/plan.md)
- Sockets: [sockets](../sockets.md), [step 3 plan](../step3/plan.md)
- Platform API and ABI: [app header](../architecture.md#slots), [the vtable](../architecture.md#async-design), [ABI change](../app-lifecycle.md#kernel-update-and-abi-change), [audit](../app-lifecycle.md#audit-before-a-signature-exists)
- Services: [kernel services](../architecture.md#async-design), [`bereg-services`](../architecture.md#modules)
- Board: [board descriptor](../architecture.md#board-descriptor-and-the-pin-service), [pin assignment](../app-lifecycle.md#pin-assignment), [gimbal and zoom](../app-design-example.md), [peripheral simulations](peripheral-simulations.md), [step 5 plan](../step5/plan.md)
- Storage: [flash and the data partition](../app-lifecycle.md#flash), [step 8](../implementation-plan.md#step-8-storage)
- Networking: [kinds](../sockets.md#kinds), [what the device reports](../app-lifecycle.md#what-the-device-reports), [step 7](../implementation-plan.md#step-7-networking), [ESP32 on QEMU](../implementation-plan.md#step-12-esp32-kernel-on-qemu)
- Apps: [install, update, and delete](../app-lifecycle.md), [gimbal and zoom](../app-design-example.md), [step 6](../implementation-plan.md#step-6-apps-management), [the compacted pair](apps.md#the-compacted-pair)
- Observability: [reports](memory.md#reports), [what the device reports](../app-lifecycle.md#what-the-device-reports), [step 9](../implementation-plan.md#step-9-observability)

## Proposals

- [Import table](proposals/import-table.md) is still open. `memcpy`, `memset`, and panic would live in the kernel at fixed addresses. The vtable stays the way an image calls the kernel. `bereg-api` stays linked into each image until that page is accepted.
- [Kernel pipe](proposals/kernel-pipe.md) is still open. A chain of filters would run on one kernel block and return a verdict. The app would still receive a copy from the last stage.
- [Heap slots](proposals/heap-slots.md) is still open. The first range would be reserved at install. Later slab slots would be taken from unreserved until `grant_cap`.
