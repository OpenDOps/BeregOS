# Observability and profiling

Counters return numbers. They do not return a pointer, a freelist, or another image's blocks.

| Who asks | What it receives |
|---|---|
| The running image, `grant_stats` | Its own grant: region, stack, slab used and free, scope used, and the live and freelist counts of each size class. |
| The running image, `device_memory` | The grant RAM pool: size, bytes reserved, bytes still unreserved. Also the packet pool used and free, once sockets exist. Totals only. |
| The kernel inventory | Every image's name, version, grant size, and slab and scope bytes in use. Also each pin of the asked mode, and the image that holds it, or free. No app vtable entry. |
| The kernel record | Each image's poll-budget use, and each kill of that image. |

The budget figure is the time that image's poll clock ran. The clock runs only while its `poll` is in progress. A kill record names the image and the cause: the poll budget, a fault, or a delete or uninstall. When a shared deadline reclaims the image on the CPU and the outermost caller, both kills are recorded.

The published list is every installed app and driver, with the version from the header the loader accepted. An empty slot is listed with no version. Those versions are the slot headers, the same list [app lifecycle](../app-lifecycle.md#what-the-device-reports) prints.

The shapes, `Grant::stats`, and `RamPool` are already in [memory](memory.md). This step publishes `grant_stats` and `device_memory` on the vtable, fills the packet-pool fields, prints `image_memory` in the inventory, and publishes that list with each image's budget use and kills. The inventory text is in [app lifecycle](../app-lifecycle.md). A kill and a budget record are appended to the [storage log](storage.md). The UART prints the same line. Neither view polls an image to ask.

This is step 9 of the [implementation plan](../implementation-plan.md).

## Related

- [Reports](memory.md#reports)
- [One poll](process.md#one-poll) and [response budgets](process.md#response-budgets)
- [What the device reports](../app-lifecycle.md#what-the-device-reports)
- [Services](services.md)
- [Storage](storage.md), the log
- [Step 9. Observability](../implementation-plan.md#step-9-observability)
