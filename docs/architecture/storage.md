# Storage

There is no filesystem. Config is a key-value map. The log is a separate append-only queue that prunes the oldest page. Apps and drivers share both. A slot holds an image. This partition does not.

The flash device and the disk are different drivers.

A flash device reads, programs, and erases one chip. Every board of one architecture shares that device source, and the port rebuilds it for the architecture. `board.toml` names the device and where the data disk sits on it.

| Flash device | Erase | Linked into |
|---|---|---|
| STM32 internal FLASH | 128 KB | Cortex-M images that store slots there. |
| STM32 QSPI or OCTOSPI NOR | 4 KB | Cortex-M images whose board has that chip. |
| ESP32 SPI flash | 4 KB | The ESP32 image. ESP-IDF programs it. |

A disk is a run of erasable pages on one flash device. The page size is that device's erase size. The data partition is one disk. The map uses one range of its pages. The log uses another range. A prune of the log erases a log page and leaves the map's pages in place.

Code slots are programmed on the flash device. They are not this disk. The slot commit stays in [app lifecycle](../app-lifecycle.md#flash). The erase size of the device `board.toml` assigns to those slots selects the layout in [apps](apps.md): above 16 KB, one compacted pair for every app and driver; 16 KB or less, a pair per image. The data disk's page size does not select it.

The map is [`sequential-storage`](https://docs.rs/sequential-storage/). A put appends a record. A get returns the latest record of that key. A page is erased when every record on it is dead, and pages are used in a circle.

The kernel stamps the owner id into the stored key. The owner is the slot of the app or the driver that called. The image passes the name only. Two images may use the same name. Each get returns that caller's value. One owner has a cap on keys. A put past the cap returns an error, and the other owner's keys still fit.

A pin config row is specified in [board management](board.md#row). The key is the catalog pin. The value is the mapping and the settings. A pulse, a level, and a sample are not in it. The pin service writes it under a kernel owner, which is not a slot. An image's get of that key returns missing. The board file does not name the image.

Deleting an app or a driver drops the keys with that owner id. The manifest names those keys. That delete does not remove pin rows. The pin service deletes those keys on release. Every other key stays. The log is not scrubbed.

The log is the queue in the same crate, on its own pages. A record is a timestamp, the owner id, and the bytes. The writer appends. When the queue is full, the oldest page is erased. One ring serves the whole device. [Observability](observability.md) appends a kill and a budget record here. The UART prints the same line.

An image reaches the map and the log through the [platform API](platform-api.md). It does not program the flash device and it does not erase a page.

The data disk wants 4 KB pages: the ESP32 data partition, or QSPI on an H723 board that has it. Internal H723 sectors are 128 KB. When the board keeps code slots there, the apps use the compacted pair. A QSPI NOR used for those slots erases at 4 KB, and each image has its own half.

The host port stands a byte array in for the flash device. The disk is a slice of that array. The Mac page is 256 bytes so the gates fit in RAM. A board page is the chip erase size.

This is step 8 of the [implementation plan](../implementation-plan.md). The Mac gates use the byte array. The chip flash device is the device session after the solid version.

## Related

- [Flash](../app-lifecycle.md#flash)
- [Services](services.md)
- [Apps management](apps.md)
- [Observability](observability.md)
- [Step 8. Storage](../implementation-plan.md#step-8-storage)
