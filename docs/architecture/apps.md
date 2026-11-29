# Apps management

Apps and installable drivers are signed binaries. Installing, updating, or deleting one restarts that image. It does not rewrite the kernel and it does not reboot the chip, except when the ABI itself changes.

The code-slot flash device reports its erase size. `board.toml` names that device. The layout follows the size.

- **Above 16 KB.** One compacted pair holds every app and driver. An install reads the images that stay from the active half, writes them into the inactive half at the same offsets, writes the new image into the free tail or over the range it replaces, and commits that half. A neighbor is not moved.
- **16 KB or less.** Each image has its own pair. The install programs the inactive half of that image only. A neighbor's bytes are not read and are not written.

16 KB is `COMPACT_ERASE`. The H723 internal flash erases 128 KB, so those slots are the compacted pair. ESP32 flash and a QSPI NOR erase 4 KB, so each image keeps its own half. The kernel pair is neither layout. MCUboot or the ESP-IDF bootloader owns it, on every board. An app install does not copy the kernel and does not reboot.

The loader checks the signature, the ABI, and that the entry is inside the image's range. A driver also has to name a binding, capability bits that are pin modes, and the protocol the peer app sends. An image that fails is not polled.

The operator's path is the management client. A command names one device, one slot, and one artifact. The device programs the inactive half and commits one record. Only that commit changes which half is polled. On a compacted board the half is the set. On a small-erase board it is the one image. Delete on a small-erase board writes a tombstone, then the process manager kills the image. Delete on a compacted board writes the survivors and leaves that image out, then the same kill. Uninstall of a driver asks the pin service to drop the leases first, on both layouts.

The commands, the slot record, and the audit before a signature exists are in [app lifecycle](../app-lifecycle.md). The gimbal and the camera are in [app design example](../app-design-example.md).

This is step 6 of the [implementation plan](../implementation-plan.md). It uses the poll from [process management](process.md), the sockets from [sockets](sockets.md), and the pin service from [board management](board.md).

## The compacted pair

The apps and the installable drivers share one pair when the erase is above 16 KB. The halves are A and B. One commit record names the active half. The record holds the half, a sequence number, and one entry per image: name, offset, length, version, hash. Programming the inactive half does not change the record. Only the commit write does.

At 16 KB and below, each image keeps its own half and a neighbor is not copied. Step 6 of the [plan](../implementation-plan.md#step-6-apps-management) tests both.

## Install

Install, update, and delete are the same transfer on a compacted pair. The device reads every image that should survive from the active half and writes those bytes into the inactive half at the same offsets. The downloaded image is written into the free tail, or over the range of the image it replaces when the new bytes fit in that range. A delete writes the survivors and leaves the deleted image out.

The hash of each copied image is checked against the active record before the commit. A neighbor whose bytes changed is not a copy, and the commit does not run. A short download, a hash miss, a bad signature, or a reset leaves the commit on the active half.

```mermaid
sequenceDiagram
  participant Srv as Build server
  participant Dev as Device
  participant A as Half A, active
  participant B as Half B

  Note over A: camera, gimbal
  Srv->>Dev: install lens, hash, offset of the free tail
  Dev->>A: read camera and gimbal
  Dev->>B: write camera and gimbal at the same offsets
  Dev->>B: write lens in the free tail
  Dev->>Dev: hashes match the active record, lens matches the command
  Dev->>Dev: commit B
  Note over A: camera and gimbal were polled from A while B was programmed
```

Camera and gimbal keep running from A while B is programmed. The commit is what starts lens.

Rollback is the previous half. The new image's first `poll` returns a start error, or never returns. The loader commits the record back to A. Lens is not polled. Camera and gimbal are the bytes already in A. Rolling back the new lens returns the whole set to the previous commit. A neighbor that was only copied comes back as the same bytes. One command updates one image, so the set rolls back that one change.

A confirmed install leaves A as the spare. The following update reads from B, writes the survivors and the replaced image into A, and commits A. One previous set is kept. A second confirmed install replaces that spare. Rolling back undoes the latest commit, not an older one.

## Layout

Images are packed in the half. The half is erased in the chip's erase unit. The tail of the last unit is the only padding.

On the H723 a set that fits in 128 KB costs two blocks, 256 KB, for every app and driver together. The same three images in their own halves would cost six blocks, 768 KB, before the kernel pair. A board whose erase is 16 KB or less does not use this packing. ESP32 flash and a 4 KB QSPI NOR stay on a pair per image.

A neighbor is copied at its old offset, or the command is refused. The new image occupies a free range that does not overlap a survivor: the free tail, or the range of the image it replaces when the new bytes fit. An image that fits in neither is refused. The server then rebuilds the set, linked at the new offsets, and that rebuild is one commit. Holes from a delete stay. Compaction would move a neighbor, and a neighbor is not relocated.

The inventory reports each offset and the free tail. The server links a new image for the address where that offset sits once the half is mapped. A replace that fits the old range is linked at the address it already has.

## Addresses

An image is linked for the address where the active half is mapped. The loader does not relocate. Copied images keep their offsets, so an entry still points at the same place inside the mapping.

Where the port can map either half at that address, the commit changes the map and invalidates the cache. The kernel is not in that window. Neighbors were copied at the same offsets, so a future in a grant still points at the same code. The new image is started. The others are not restarted. The executor applies the map between polls, while the CPU is in the kernel.

H723 internal flash cannot map the app half alone. `SWAP_BANK` exchanges the whole flash, kernel included, and the kernel pair already owns that bit. The commit stops polls, copies the finished half back onto the active addresses, and leaves the inactive half as the backup. Neighbors pause across that copy. Their futures stay valid because the addresses did not change.

A driver replace revokes that binding's leases and drives the idle level before the new half is entered. The replaced image is not resumed.

The kernel stays in its own pair. An app commit does not pack the kernel into the app half.

## Power loss

The commit record is one write. Loss before it leaves the old half mapped. The new bytes may be present and are not entered.

Loss during the H723 copy-back is recovered by copying the inactive half onto the active addresses again before any poll. The record names that recovery until the copy finishes. Where the commit only changes the map, the old half was never erased.

## What stays

Signature, ABI, binding, capability, and protocol are checked on the downloaded image. Copied neighbors were checked when they were first committed. The hash check is against the active record. On every boot the loader checks each signature in the active half, and an entry that does not fall inside that image's range is not polled.

A driver commit still revokes the previous leases before the new driver is polled. Delete of a driver still idles the pins first, then writes the set without that image. The camera grant is not touched by a gimbal install. A datagram already copied into a ring stays until it is received or it times out.

Kernel update and an ABI change are unchanged. The kernel pair is confirmed only after one poll and a watchdog kick. An ABI change still replaces the kernel and every image. Those steps are [kernel update and ABI change](../app-lifecycle.md#kernel-update-and-abi-change).

## Related

- [App install, update, and delete](../app-lifecycle.md)
- [Audit before a signature exists](../app-lifecycle.md#audit-before-a-signature-exists)
- [Kernel update and ABI change](../app-lifecycle.md#kernel-update-and-abi-change)
- [Gimbal and zoom](../app-design-example.md)
- [Platform API and ABI](platform-api.md)
- [Storage](storage.md)
- [Step 6. Apps management](../implementation-plan.md#step-6-apps-management)
