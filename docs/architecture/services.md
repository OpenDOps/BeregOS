# Services

A service is kernel code. It lives in `bereg-services`, inside the kernel image, and it is not an installable app. An image calls a service through the [platform API](platform-api.md). The service is what owns the device resource. Replacing a driver does not replace the service.

Bytes a service owes an image go out through a [socket](sockets.md). The image learns about them when the executor polls it. The service does not branch into the image.

The services are:

| Service | What it owns |
|---|---|
| [Board](board.md) | The pin catalog, the lease, and the frame on a leased pin. PWM and capture stay behind this service and the port. |
| [Storage](storage.md) | The data disk. A shared key-value map, and one append-only log that prunes the oldest page. No filesystem. |
| [Networking](networking.md) | One stack written here: IPv4, IPv6, UDP, TCP, HTTP, and QUIC. Drivers are per architecture. Payload bytes are copied into a local socket. |

The pin service is step 5 of the [plan](../implementation-plan.md). Networking is [step 7](../implementation-plan.md#step-7-networking). Storage is [step 8](../implementation-plan.md#step-8-storage). The log is that step's queue. Observability appends to it.

## Related

- [Kernel services stay in the kernel](../architecture.md#async-design)
- [Modules](../architecture.md#modules), the `bereg-services` row
- [Board management](board.md)
- [Sockets](../sockets.md)
- [Gimbal and zoom](../app-design-example.md), where the kernel PWM service is not downloaded
