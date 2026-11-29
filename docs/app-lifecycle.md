# App install, update, and delete

Apps and installable drivers are signed binaries in their own flash slots. The kernel image is a separate signed binary. Installing, updating, or deleting one of them rewrites that slot and restarts that image. It does not rewrite the kernel and it does not reboot the chip, except when the ABI itself changes.

The operator's view is a list of apps and versions, plus the driver bound to each socket and the pin each image holds. The device's view is one slot commit, and the pin rows in [board management](architecture/board.md#row). A commit that replaces an image releases that image's pins, stops those frames, and drives the pins to the catalog idle level. The new image starts unleased. A commit of an image that holds no pins changes which `poll` runs and which sockets exist.

The gimbal and zoom case that uses these commands is [app-design-example.md](app-design-example.md).

## What the device reports

After the network is up, the management client opens TLS with the device key and publishes:

```text
device: h723-0142
kernel: 0.3.0
abi: 3
memory:
  ram: 65536  reserved: 24576  unreserved: 40960
slots:
  camera: 1.2.0          app     protocol 1    active    grant 8192  used 320
  sensor: 0.9.1          app                   active    grant 8192  used 128
  gimbal: mg996-2axis 1.0.0   driver  binding gimbal  protocol 1  active  grant 4096  used 64
  lens:   empty          driver  binding lens
pins:
  tim1.ch1  pwm   mg996-2axis
  tim4.ch4  pwm   mg996-2axis
  tim4.ch3  pwm   free
  tim3.ch1  pwm   free
```

`used` is that image's slab bytes in use plus its scope bytes in use. The memory block is `device_memory`. An app can read that block and its own `grant_stats`. It cannot read another slot's `used`.

The versions come from the headers the loader accepted, not from a package database on the device. The server stores the report. That store is the inventory. A product app reads this report through the management client when it needs to know which driver is bound.

## Commands

A command names one device, one slot, and one desired artifact.

| Command | Server builds | Device writes | What keeps running |
|---|---|---|---|
| Install | The app crate, against the device's ABI | The empty slot | Kernel, drivers, and the other apps |
| Update | The same crate at a new version, same ABI | The inactive half of that slot | Kernel, drivers, and the other apps |
| Delete | Nothing | A tombstone in that slot | Kernel, drivers, and the other apps |
| Install driver | The driver crate, against the device's ABI, binding, and protocol | The driver slot for that binding. No pin row | Kernel and the product apps. The previous driver for that binding is stopped first, and its pins are released |
| Configure pins | Nothing | One `reassign(pin, image, index)` per entry. The IO stays empty until the image programs it | Kernel. The image keeps running. A pin that was not named stays free |
| Update driver | The same driver at a new version | The inactive half of that driver slot | Kernel and the product apps. That slot's pins go to idle and stay free across the switch |
| Uninstall driver | Nothing | A tombstone, after the kernel stops the frame and releases the pins | Kernel and the product apps. The binding has no driver |
| Kernel update | The kernel, ABI unchanged | The inactive kernel slot, then reboot | Apps and drivers whose ABI still matches, after the new kernel boots |
| ABI change | Kernel and every app and driver | Kernel slot, then each image | Nothing of the old set. Old images are refused. |

The server refuses a command whose ABI does not match the kernel the device is running. It refuses a driver whose capability bits are outside the board allowlist for that binding, a driver whose protocol number is not the one the product app sends, and a pin assignment that names a pin the catalog does not allow for that binding. It also refuses a pair it has not booted in the simulator. Signing an image and signing a kernel does not, by itself, mean that pair is offered.

## How a driver commit differs from an app commit

The bytes follow the same path as an app: erase the inactive half, program it, check the hash, commit the pointer, check the signature. The loader then treats `kind = driver` as a binding handoff.

```mermaid
sequenceDiagram
  participant App as Camera app
  participant Srv as Build server
  participant Dev as Device
  participant K as Kernel PWM

  App->>Srv: bind gimbal to mg996-2axis 1.0.0
  Srv->>Srv: audit, sign, check binding and protocol
  Srv->>Dev: URL, hash, slot gimbal
  Dev->>K: revoke gimbal leases, stop the frame, idle level
  Dev->>Dev: stop the previous gimbal driver, drop its grant and sockets
  Dev->>Dev: program inactive half, commit
  Dev->>Dev: poll mg996-2axis
  K-->>App: motion.command is open again
```

On a successful first `poll`, the driver stores the period on each index that configure has already leased, and opens the binding socket (`motion.command` for a gimbal, `lens.command` for zoom) at the protocol in its header. Install attaches nothing. The frame starts when both the period and the pulse are stored. The product app is still running. It learns the socket is live from the inventory report or from the next `send` succeeding. If the first `poll` never returns, or returns a start error, the loader restores the previous driver half and drives the pin settings still stored for that image. The pulse and the level are empty. If there was no previous half, the slot stays empty and the pins sit at idle.

## Pin assignment

The contract is [board management](architecture/board.md). This section is what the operator sees.

The image lists modes, one entry per index. Install remembers that list and attaches nothing. `pin_leased` is 0 until configure calls `reassign(pin, image, index)`. The image does not receive the catalog id. The inventory lists the pin and the image that holds it.

The device stores that assignment and the pin settings: gpio direction, the pwm period, and pdm armed. A pulse, an output level, and a sample stay in memory and are not written to flash. A reboot restores the mapping and the settings, with every signal empty. `pin_remove`, kill, and uninstall delete the row. The pin stays free until another configure command names it.

A commit that replaces an image idles that image's pins and polls the new image with every entry unleased. The rows stay until that first `poll` succeeds, as in [Release](architecture/board.md#release). A failed first `poll` drives the stored settings again. A successful one deletes the rows. Uninstall deletes the rows, stops the timer channel, and drives the catalog idle level. The kernel then drops that driver's grant and writes the tombstone. A datagram the driver already copied into a ring stays until a `recv` empties the ring or the datagram's timeout passes. The socket closes when the ring is empty, and a peer parked there wakes with the socket closed. The product app stays up.

`pin_set_period` stores the frame on a leased pwm index. The catalog is the allowlist. An MG996 driver stores 20 ms. A period off the list is refused and the stored period does not change. `schedule` is a separate duration. The frame keeps pulsing while the lease holds a period and a pulse, including while that future is parked.

An empty pin list binds nothing. Deleting an app that holds no pins drops its grant and sockets and leaves every other binding as it was. Two apps may run together. Two drivers may run together only when their bindings differ (`gimbal` and `lens`). A second driver for the same binding is a replace, which is the install-driver command aimed at an occupied binding.

## How a slot commit works

The inactive half is erased and programmed. The device checks the hash from the command. It does not switch the active pointer yet.

The record that says which half is active is one committed write: slot id, half, version, sequence number. Power loss before that write leaves the old half selected. Power loss after it leaves the new half selected. The loader's next decision uses that record. That record is per image when the erase is 16 KB or less. Above 16 KB the record names the set, and the inactive half receives the survivors plus the new image, as in [apps](architecture/apps.md).

```mermaid
sequenceDiagram
  participant Op as Operator
  participant Srv as Build server
  participant Dev as Device
  participant Load as Loader

  Dev->>Srv: kernel 0.3.0, abi 3, sensor 0.9.1
  Op->>Srv: update sensor to 0.9.2
  Srv->>Srv: audit, build, sign against abi 3
  Srv->>Dev: URL, hash, slot sensor
  Dev->>Dev: program inactive half, check hash
  Dev->>Dev: commit the active pointer
  Load->>Load: signature, abi, entry inside the slot
  Load->>Dev: stop sensor 0.9.1, poll 0.9.2
  Dev->>Srv: sensor 0.9.2
```

If the new app's first `poll` never returns, or returns a start error, the loader commits the pointer back to the previous half and reports the old version. The other apps are not restarted.

Delete of an app writes a tombstone as the committed record, then kills that app. Delete of a driver is the uninstall command above: stop the frame and revoke the lease first, then the same kill and tombstone. Kill zeroes the grant and hands the region back. A datagram that image already copied into a ring stays until a `recv` empties the ring or the datagram's timeout passes. The socket closes when the ring is empty, and the packets return to the pool then. Kill does not run the image's destructors, and a `poll` that has not returned is abandoned by restoring the kernel stack. The flash is erased afterward. A later install into that slot is a normal commit into an empty slot. The same kill runs for a fault and for a poll that exceeds its budget. When that budget fires, and the separate check for an image that returns and then ignores work, are in [process management](architecture/process.md). What the kill does to the grant is in [kill and reclaim](step1/findings.md#kill-and-reclaim).

## Audit before a signature exists

The build server vendors `Cargo.lock` for the app or the driver. It forbids `unsafe` in that crate and in every dependency. The allowlist is `bereg-api`, `heapless`, and the Embassy crates the runtime needs. Clippy denies `unwrap`, `expect`, and `panic`. Review looks for a loop that never awaits and for buffers sized from input. A driver review also checks that it only calls the capability bits in its header.

The artifact is linked at that slot's flash address, for that board family. An image built for the H723 slot map is not installed on the ESP32. The ABI number is the same on both. The link address is not.

The signature is ed25519 over the header and the body. The kernel holds the public key. The command channel is not trusted to vouch for the bytes. A correct hash with a bad signature is still refused at load.

## Kernel update and ABI change

A kernel update uses MCUboot on Cortex-M and the ESP-IDF bootloader on the ESP32. The new kernel confirms its slot only after the executor has polled once and the watchdog has been kicked. If it never confirms, the bootloader returns to the previous kernel. Apps and drivers are left in their slots. The new kernel loads the ones whose ABI matches.

An ABI change increments the number in `bereg-abi`. The server builds a new kernel and a new copy of every app and driver the device should keep. Old signatures stay valid and are still refused, because the ABI field does not match. That is the one operation that replaces the set together. A running image reads the kernel's ABI with `abi_version`. The kernel release string in the inventory is a different number and is not that check.

## Flash

ESP32 partitions are 4 KB aligned. An app update rewrites that partition's inactive half.

STM32H723 internal flash erases 128 KB at a time, so the apps use the compacted pair in [apps](architecture/apps.md): the survivors are copied into the inactive half and the new image is written beside them. Two blocks hold the set when it fits in 128 KB. Put app slots in external QSPI when the board has it. That NOR erases at 4 KB, which is not above 16 KB, so each image has its own half there.

Config and logs are a data disk on the flash device. They are not signed as code and they are not apps. Slots are programmed on the flash device and are not that disk. Deleting an app does not wipe the disk. The manifest names the data keys that app owned. The kernel drops those keys on delete. The log keeps its records until the oldest page is pruned. The disk, the map, and the log are [storage](architecture/storage.md).

## What this is not

The device does not link LLVM IR, does not relocate an ELF, and does not accept an app that was not signed by this server. There is no path that writes a slot because a network peer asked, unless the management client has already checked the hash and the loader will check the signature.
