# Implementation plan

Each step is done and tested on the Mac before the next one starts. A device is flashed only after the solid-version gate. Until that gate, "it works" means the gate tests for that step passed.

The build order is memory, the executor, sockets on real polls, the two calls through that executor, the pin service, install, the network stack, the data disk, then the counters. Ports come after those. The area index is [architecture/README.md](architecture/README.md). Boot and the port sit above that table. The platform API, services, storage, and networking are in the table. Networking is [step 7](#step-7-networking). Storage is [step 8](#step-8-storage).

Installable drivers use the same slot commit as apps, plus a binding and a capability check. That path is specified in [app lifecycle](app-lifecycle.md) and shown on a gimbal and a zoom lens in [app-design-example.md](app-design-example.md). The poll budget and the kill of a stuck image are in [process management](architecture/process.md). The camera app, the gimbal driver, and the zoom driver are built at the three points in [camera with gimbal](#camera-with-gimbal).

Simulators:

- Host tests, `cargo test` on the Mac, for alloc, the executor, sockets, the two calls, the loader, the slot state machine, the network stack against a fake driver, and the data disk against a byte-array flash device.
- `bereg-port-host` on the Mac for the timer interrupt and pin edges. The test advances a mock clock. The kernel timer handler is the one the chip vector will call. Pins are a log of edges, not a GPIO register.
- Separate app binaries loaded with the system loader (`dlopen`) so the ABI is a real boundary, not two crates in one link.
- Renode on an STM32H743 or H753 model for the Cortex-M port. The H723 does not have a finished Renode board. The H753 is the stand-in.
- Espressif QEMU (`idf.py qemu`) for the ESP32 kernel boot, the executor, and local sockets. Wi-Fi is not part of this simulator.

A step is complete only when every gate listed under it is automated and green. A later step may not start on a red gate.

## Status

Change the status cell when that step's gates are all green. **Done** means those gates passed. **Started** means some of that step's gates are green and later ones are still open. **Not started** means this tree has no code for that step yet. The device column names the board session that repeats that step after the solid version. **None** means the Mac, Renode, or QEMU gate is the whole test.

| Step | Delivers | Device test | Status |
|---|---|---|---|
| [1. Memory](#step-1-memory) | Per-app grants and slabs | None | Done |
| [2. Process](#step-2-process) | `app_poll`, schedule, stall, kill | None | Done |
| [3. Sockets](#step-3-sockets) | Datagrams, streams, wake through a real poll | None | Done |
| [4. Two calls](#step-4-two-calls) | A calls B by socket and by pointer, both through the executor | None | Done |
| [5. Board](#step-5-board) | Descriptor, pin service, frame | None | Started |
| [6. Apps](#step-6-apps-management) | Install, update, delete, inventory, driver bind | None. The download through the stack is [step 7](#step-7-networking) | Not started |
| [7. Networking](#step-7-networking) | IPv4, IPv6, and HTTP, including QUIC, after the copy and the hostile-frame audit | [H723](#first-device-experiments) and [ESP32](#first-device-experiments), one UDP datagram, then one install and one update on the real link | Not started |
| [8. Storage](#step-8-storage) | Shared key-value map and an append-only log on a fake flash device | [H723](#first-device-experiments) and [ESP32](#first-device-experiments), one put and one get on the data disk | Not started |
| [9. Observability](#step-9-observability) | Grant counters, device pool, inventory lines, log records | None | Not started |
| [10. Cortex-M kernel on Renode](#step-10-cortex-m-kernel-on-renode) | H753 port and one app | [H723](#first-device-experiments), UART transcript and timer wake | Not started |
| [11. Several slots on Renode](#step-11-several-slots-on-renode) | Camera, gimbal, and zoom in emulated flash; install, update, and a kernel upgrade through MCUboot | [H723](#first-device-experiments), neighbor hash and rollback on QSPI when the board has it | Not started |
| [12. ESP32 kernel on QEMU](#step-12-esp32-kernel-on-qemu) | The same executor on Xtensa, local sockets, one install and update on QEMU flash, and a kernel upgrade | [ESP32](#first-device-experiments), datagram and rollback on the real UART. Wi-Fi and the second core have no QEMU gate | Not started |
| [Solid version](#solid-version) | Steps 1–12 green on the Mac, Renode, and QEMU | None. Passing it is what allows a board | Not started |
| [First device experiments](#first-device-experiments) | H723 and ESP32, then a real servo pulse | H723 and ESP32 | Not started |

## Camera with gimbal

The camera app and its drivers are built at three points. Each point starts when the step before it is green. The images are `camera`, `mg996-2axis`, and `lens-zoom`. The command layout is in [app-design-example.md](app-design-example.md).

**Mac, [step 6](#step-6-apps-management), after [step 5](#step-5-board).** Write the three images and load them with the system loader. A test datagram carries yaw, pitch, roll, and zoom. `bereg-port-host` advances a mock clock and calls the kernel timer handler. Pins are a log of edges. `camera` writes `motion.command` and `lens.command`. `mg996-2axis` binds `gimbal`, stores a 20 ms period, and maps 0–180000 millidegrees onto 1000–2000 µs. `lens-zoom` binds `lens`. The gates are `install_driver_binds_gimbal`, `camera_command_sets_two_pulses`, and `zoom_sets_lens_only`.

**Renode, [step 11](#step-11-several-slots-on-renode), after [step 10](#step-10-cortex-m-kernel-on-renode).** Place those three images in emulated flash on the H753 model. The Renode timer calls the same handler. The pin log is the step 5 log. `three_apps_wake_only_the_listener` sends on `lens.command` and polls `lens-zoom` next. `driver_replace_does_not_erase_camera` replaces `mg996-2axis` with `mg996-3axis` and leaves the camera slot's hash unchanged.

**Board, [first device experiments](#first-device-experiments), after the [solid version](#solid-version).** Flash the H723. Replay the step 6 command on a real timer channel. The same millidegrees produce the same pulse widths as the Mac edge log. On the ESP32, after the radio is on, the step 7 install and update over the air bind `mg996-2axis` and then replace that image.

## Step 1. Memory

[Status](#status). `bereg-alloc` is the only way an app gets memory. It has no global heap. Two mechanisms live inside each app's memory, because they free in different ways. The area is [memory](architecture/memory.md).

**Per-app grant.** When an app is installed it receives one fixed region of RAM, for example 8 KB. That region belongs to that app until the app is deleted. Allocations for app A are carved out of A's region. If A is full, the allocator returns an error even if app B is empty.

**Size-class slab.** The grant is not handed out byte by byte. It is split into blocks of a few fixed sizes: 32, 64, 128, 256 bytes, and one MTU-sized class. A request is rounded up to the next class. A 20-byte note comes out of a 32-byte block. Each class keeps a freelist, a stack of blocks that are not in use. Alloc pops one entry. Free pushes it back. There is no search.

**`GrantBox` drop.** The value the app holds is a `GrantBox<T>`. It is not `Copy`, so there is only one owner. When that value goes out of scope, `Drop` runs and pushes the block back onto its class freelist. App code never calls `free`.

**`AllocError` when the grant is full.** If that class's freelist is empty and the grant has no unused room left to make a new block, `alloc` returns `Err(AllocError)`. It does not panic, and it does not borrow from another grant.

**Scope bump reset.** The second mechanism is for scratch space that lives only for one task and is released all at once. A pointer starts at the beginning of a reserved tail of the grant and advances on each allocation. Individual free does not exist, so a hole in the middle cannot be reused. Calling reset moves the pointer back to the start. Everything allocated in that scope is free again, including objects the caller never explicitly released.

The function list, who calls each one, and what it does on the bytes is in [memory](architecture/memory.md). The review findings and their fix status are in [step1/findings.md](step1/findings.md).

`Grant::stats` counts one grant. `RamPool` counts the descriptor's grant pool: `reserve` before `Grant::new`, `release` after reclaim, `device_memory` for the totals, `image_memory` for one image's size and bytes in use. `stack_bytes` is 0 until [step 2](#step-2-process) reserves the image stack. Packet-pool counts and the inventory text are [step 9](#step-9-observability).

### Gates

- `slab_rounds_up_to_class`. A 20-byte alloc returns a 32-byte block. A 40-byte alloc returns a 64-byte block. The wasted tail is not visible to the caller as a second object.
- `drop_returns_the_same_block`. Alloc, record the address, drop the `GrantBox`, alloc again. The second address equals the first.
- `grant_is_isolated`. Fill grant A until `alloc` returns `AllocError`. Grant B still satisfies an alloc of the same size. A's freelist after those drops is never handed to B.
- `full_grant_is_an_error`. Fill every class in one grant. The next alloc is `Err(AllocError)`. A previous box is still readable. Dropping one box makes exactly one alloc succeed.
- `scope_reset_reclaims_without_individual_free`. Allocate three objects from a scope, do not drop them, reset the scope. The next alloc returns the scope's start address. A later alloc does not overlap that object.
- `grantbox_is_not_copy`. A compile-fail test that tries to copy a `GrantBox` does not build.
- `stats_count_one_grant`. A fresh grant reports `slab_used_bytes == 0` and `uncarved_bytes` equal to the slab. One 20-byte alloc adds one used block of class 32, header included, and `freelist_blocks[0]` stays 0. Dropping it moves that block onto the freelist and `slab_used_bytes` returns to 0.
- `stats_do_not_cross`. Fill grant A until `alloc` returns `Exhausted`. A's `slab_free_bytes` is 0. Grant B's `stats` are the numbers it had before A's allocs. Neither call returns the other's addresses.
- `scope_used_tracks_the_bump`. Three scope allocs increase `scope_used_bytes`. `reset` returns it to 0. The slab counts are unchanged.
- `device_memory_is_totals_only`. Two grants reserve their regions. `reserved_bytes` is the sum. `unreserved_bytes` is the pool minus that sum. The report has no per-image field. Dropping a box does not change `reserved_bytes`.
- `image_memory_reads_one_grant`. The query for one grant returns that grant's size and its slab bytes in use. It does not reserve pool bytes.
- `oversize_grant_is_refused`. A pool of 100 bytes already holds a 64-byte grant. Reserving 64 more fails before `Grant::new`. The first grant's region and its `stats` are unchanged. A region above `grant_cap` fails the same way on an empty pool.
- `miri_accepts_the_grant_tests`. `MIRIFLAGS=-Zmiri-ignore-leaks cargo +nightly miri test -p bereg-alloc` passes. The test regions are leaked on purpose, because a grant holds a `'static` slice. The run checks pointer aliasing and alignment. It does not replace the gates above.

## Step 2. Process

[Status](#status). One executor. An image is `app_poll` on its own stack. There are no sockets and no pins. Two cdylibs only sleep. The area is [process](architecture/process.md). The work is nine substeps in the [step 2 plan](step2/plan.md). Each one has its own gates, and the next substep starts only when those gates are green.

The kernel switches to the image stack for `app_poll` and switches back when it returns `Pending`. The timer handler queues an image whose deadline has passed. It does not run the future. A `poll` that is still running past its stuck budget is abandoned from that handler: the kernel stack is restored, that grant is reclaimed without `Drop`, and the executor polls the other image when that image's own deadline is due. A higher level queued inside the switch budget preempts first and resumes that poll afterward. Substep 9 tests both. A stacked call, which keeps the caller's deadline armed and reclaims the caller with the callee, is [step 4](#step-4-two-calls).

## Step 3. Sockets

[Status](#status). Add the kernel packet pool, datagram sockets, stream sockets, and kernel-event sockets. The ready queue holds image ids from step 2. A wake is the executor's next `app_poll`, not a call the test makes by hand. The area is [sockets](architecture/sockets.md). The kinds and the depth cap are in [sockets.md](sockets.md). The work is eleven substeps in the [step 3 plan](step3/plan.md). Each one has its own gates, and the next substep starts only when those gates are green.

A packet comes from a kernel pool shared by sockets, not from an app grant. `send` copies bytes into a packet and holds it on the ring. `recv` copies bytes out into the caller's buffer and returns the packet to the pool. The copy length is the caller's `len`, never the size class past that `len`.

`recv` on an empty socket returns `Pending` from that image's `app_poll` and records the image as a waiter. A later push appends that image at its level. The executor polls the highest level that has an id, and each level is first in, first out. `try_send` is the interrupt path. It never parks. If the ring is full it increments a drop counter and returns. A poll that sends and then awaits the reply, with the oldest waiter parked and not already on the call stack, is a [stacked call](architecture/process.md#stacked-call): that waiter is polled before the queue on the sender's deadline, and the sender continues on the time left when that poll returns. A blown deadline reclaims the image on the CPU and the caller that armed it. The gates below cover the append path.

A peripheral the kernel owns delivers bytes by `try_send` on a kernel-event socket. The test appends one sample. The waiting image is the next poll.

### Gates

- `recv_parks_until_send`. Image A awaits `recv` on an empty datagram socket. `app_poll` returns `Pending` and A is not on the ready queue. Image B sends 4 bytes. A is now the first id in the queue, and A's next `app_poll` returns those 4 bytes.
- `wake_order_is_wait_order`. A and B both await `recv` on an empty socket. One `send` wakes A only. A second `send` wakes B. The queue order is A then B.
- `full_ring_parks_send_and_try_send_drops`. Fill the socket to its depth. The next `send` parks the sender and does not grow the depth. `try_send` of one more datagram returns full, increments the drop counter by one, and leaves the queue unchanged.
- `close_wakes_peer_and_frees_packets`. A is parked in `recv` on an empty ring. Drop the last handle. A becomes ready and `recv` returns a closed error. The packet pool's free count stays at its start value.
- `killed_writer_keeps_the_datagram`. A sends 4 bytes and is killed. The datagram stays in the ring and A's grant is zero. B's `recv` returns those 4 bytes, and the packet returns to the pool.
- `datagram_times_out_after_the_writer_is_killed`. A sends 4 bytes and is killed. The test sets the datagram timeout. Before the clock passes it, the packet stays checked out. After the clock passes it, the packet is back in the pool and B's parked `recv` returns a closed error.
- `depth_is_a_hard_cap`. A sender loops `send` of 64-byte datagrams. The number of packets checked out of the pool never exceeds the socket depth. The sender's grant is unchanged.
- `stream_wakes_on_first_byte`. A stream `recv` is parked. `send` of one byte makes that image the next poll, and `recv` returns that one byte.
- `datagram_crosses_two_dylibs`. Image A sends the bytes `ping` on `"control.cmd"`. The next `app_poll` is image B, and B's buffer equals `ping`.
- `grant_pointer_does_not_cross`. A allocates a `GrantBox` and sends its contents. The address A used is not equal to the address B received. Writing through A's box after the send does not change B's buffer.
- `kernel_event_wakes_the_waiter`. The test appends one sample. The port `try_send`s it. The image parked on that kernel-event socket is the next poll, and its buffer equals the sample.
- `live_datagram_must_be_observed`. The kernel writes one datagram on `os.live` and wakes the image. The next `app_poll` returns without the runtime having observed it. The executor kills the image between polls. The other image still completes a sleep. No stack restore is required.

## Step 4. Two calls

[Status](#status). A calls B two ways. Both run on the executor from [step 2](#step-2-process). The test loads two cdylibs and does not call B's entry itself. One executor turn polls A, then B, then A again. A third image C is already on the ready queue. C is not polled until that call has returned. The socket path is [sockets](architecture/sockets.md). The pointer path is [a transport window](architecture/process.md#a-transport-window). The work is eleven substeps in the [step 4 plan](step4/plan.md). Each one has its own gates, and the next substep starts only when those gates are green.

The deadline armed when A enters `app_poll` stays armed while B runs. B does not arm a budget of its own. When B returns, A continues with `deadline - now` left. The futures stay in their grants. The executor does not copy a future.

**Socket.** A sends one datagram and awaits the reply. The kernel stamps A's image id. B is parked on `recv`. B's buffer is a copy: its address is not the address A sent from. B sends the reply with destination A's id. A's next poll in this same turn receives those bytes. The packet pool's used count is back to its start. A second image parked on the reply socket is not polled.

**Pointer.** A's header sets `window_bytes`. `Grant::new` reserves that span between the scope and the stack. A fills it and awaits the lend. The executor holds the pointer, the length, and B's id. No packet is checked out. B's poll reads that pointer through one vtable call that returns the span, or nothing when the poll has no lend. The address B reads equals A's window. B writes a completion word at the last byte and returns. A reads that word in the same span. B's `slab_used_bytes` is unchanged. A requested length above the span returns an error and does not read the following byte.

### Gates

- `socket_call_runs_b_before_the_queue`. C is queued. A awaits the reply. The next poll the executor makes is B, then A. C is still the front of the ready queue and its poll count is 0.
- `socket_call_copies`. The address of A's send buffer is not the address of B's recv buffer. Writing A's buffer after the send does not change B's bytes. B's reply bytes are what A's following poll reads.
- `reply_wakes_the_caller`. A second image is parked on the reply socket. The reply names A's id. That image's poll count stays 0. A's poll receives the reply.
- `pointer_call_is_the_same_span`. The pointer B receives equals A's window. The completion byte B stores is the byte A's following poll reads. The packet pool's used count does not change. B's `slab_used_bytes` does not change.
- `pointer_call_runs_b_before_the_queue`. C is queued. The executor polls B, then A. C's poll count is 0 until the call returns.
- `lend_longer_than_len_is_refused`. The span is 16 bytes. A request for 17 returns an error. The byte after the window is a canary and is unchanged. B is not entered for that request.
- `deadline_is_shared`. The deadline value when B is entered equals the deadline armed for A's poll. When A is entered again it is that same value, and the time left is `deadline - now`.
- `blown_deadline_reclaims_both`. B's poll does not return. The test advances `now` past A's deadline and calls `timer_handler`. A and B are reclaimed. Their grants are zero, including A's window. C is the next poll.

## Step 5. Board

[Status](#status). Compile `board.toml` into the descriptor. The pin service in `bereg-services` is the only reader. A test image from step 2 stores a period and a width on an index management has attached. Nothing is installed through the management client yet. The area is [board](architecture/board.md). The order and the gates are the [step 5 plan](step5/plan.md). Each substep starts only when the one before it is green. The boards are [NUCLEO-H723ZG](step5/stm32h723.board.toml) and [ESP32-DevKitC](step5/esp32.board.toml). The Mac gates compile the [host descriptor](step5/host.board.toml).

The test descriptor lists four pwm pins, and each also lists gpio. Three pins allow 5 ms as well as 20 ms, and two of those share one timer. The file names no product role. An image lists the modes it needs. Install remembers that list and leases nothing. The test calls `reassign(pin, image, index)`. The image asks `pin_leased` for an index. It does not receive a catalog id. A config row records the pin, the image, the index, the mode, and the settings. A pulse, a level, and a sample are not in the row. An image with an empty pin list still gets the pin entries. Every index is outside the list. Substeps 5.1–5.8 keep that row in memory. Loading and storing it waits until [step 8](#step-8-storage) is green.

The timer handler emits a frame only for a bound pwm pin that has a stored period and pulse. Kill calls the pin service, which drops that image's rows and idles the channels. The pins stay free.

### Gates

- `install_leases_nothing`. An image that lists two pwm entries is polled. Both `pin_leased` results are 0. No row is written.
- `attach_binds_the_named_index`. `reassign` of `tim1.ch1` onto index 0 and `tim4.ch4` onto index 1 returns 0. Both `pin_leased` results are 1. The image does not receive the catalog ids. A reserved pin is refused.
- `driver_period_sets_the_frame`. After that attach, the image stores 20 ms and a yaw width of 1500 µs. Advancing the mock clock by 20 ms logs a high edge and a low edge 1500 µs of virtual time later. The image is not polled by the frame. A `pin_set_period` of 1 ms is refused, and the next frame is still 20 ms. Storing 5 ms on the pin that allows it emits one frame after 5 ms.
- `schedule_does_not_move_the_pin`. The image awaits `schedule` and also holds a lease. A frame elapses while it is parked. The pin log gains edges. The image is not the next poll until its schedule deadline.
- `kill_frees_the_pin`. Kill, including the step 2 kill path, stops the channel. Further clock advances add no edges. The idle level is the one in the descriptor. No image is polled to release the pin. A second image that was unleased stays unleased.

## Step 6. Apps management

[Status](#status). Install, update, delete, and rollback of one image against a file that stands in for flash. Then the management client. Then driver install on top of the pin service and the sockets. The area is [apps](architecture/apps.md). The commands are in [app lifecycle](app-lifecycle.md). The camera, the gimbal, and the zoom lens are in [app-design-example.md](app-design-example.md).

The flash file reports an erase size, the way the chip device will. That size selects the layout in [apps](architecture/apps.md). At 16 KB and below, each image has two halves. The loader polls whichever half that image's record names. The record holds the slot id, the half, the version, and a sequence number. Above 16 KB, every image shares one pair. An install copies the survivors into the inactive half at the same offsets and writes the new image beside them. Programming the inactive half does not change which half is polled. Only the commit write does.

The management client talks to a fake server on `127.0.0.1`. That server is the trusted repo. A command names one slot, one version, one URL on that server, and the hash. Install, upgrade, and downgrade are the same transfer: the client writes the body into the inactive half the erase size selected, and the commit runs after the stored length and the hash both match. A transfer that stops short resumes from the byte already stored. A short body, a hash mismatch, a reset, or a URL on another host leaves the commit on the old half. Delete on a small erase writes a tombstone and downloads nothing. Delete on a compacted pair writes the survivors and leaves that image out.

The gates through `protocol_or_capability_rejected` set the file's erase to 4 KB. A neighbor's bytes are not written. The `compact_` gates set the erase to 128 KB.

Extend the header with `kind`, `protocol`, `binding`, and `capabilities`. Write the cdylibs:

- `camera`, kind app, protocol 1. A test datagram stands in for the network and carries yaw, pitch, roll, and zoom. The app writes `motion.command` and `lens.command`.
- `mg996-2axis`, kind driver, binding `gimbal`, capability `pwm`. It lists two `pwm` entries and names no catalog pin. The test calls `reassign(tim1.ch1, gimbal, 0)` and `reassign(tim4.ch4, gimbal, 1)`. The driver stores a 20 ms period, awaits `schedule(20 ms)`, and maps 0–180000 millidegrees onto 1000–2000 µs. Roll is ignored.
- `lens-zoom`, kind driver, binding `lens`, capability `pwm`. It lists one `pwm` entry. The test calls `reassign(tim3.ch1, lens, 0)`. The driver stores that pin's allowed period and maps `zoom_milli` 0–1000 onto the same pulse range.

`mg996-3axis` lists three `pwm` entries. The test attaches `tim4.ch3` to index 2 after the replace. `servo-360-cont` answers `rate_only` on `motion.status` and does not change a pulse. `gimbal-precise` stores 5 ms on the attached pin whose allowlist includes it.

Before a new driver is polled, the pin service stops that slot's frames and releases the previous rows. The new image starts unleased.

### Gates

- `crash_before_commit_keeps_old`. Write a new image into the inactive half, stop the process, reopen the file. The loader polls the old version. The new bytes may be present and are not entered.
- `crash_after_commit_runs_new`. Commit the record, stop, reopen. The loader polls the new version.
- `failed_first_poll_rolls_back`. The new image's first `app_poll` returns a start error. The record names the old half again. A second app's slot file bytes are identical before and after.
- `delete_tombs_and_wakes`. Delete app A while app B is parked on a socket A owned. The record is a tombstone. A's grant is reclaimed without running A's destructors. B's `recv` returns closed, and A's half is not polled.
- `one_region_one_grant`. The loader records the origin pointer of each live grant. Install and kill never call `Grant::new` on a range that overlaps a live grant. A test that feeds one file range to two slots is rejected before `Grant::new`.
- `manifest_lists_active_versions`. After one update and one delete, the manifest text contains the kernel version, ABI, the surviving app's version, and does not contain the deleted app's name.
- `install_from_the_server`. The sensor slot is empty. The command names version 0.9.1 and a URL on `127.0.0.1`. The stored length equals the artifact, the hash matches, and the commit names that version. The loader polls it.
- `command_updates_one_slot`. The command "update sensor to 0.9.2" commits only the sensor slot. The other app's half and version stay put. The next inventory shows 0.9.2. The loader polls 0.9.2.
- `downgrade_commits_the_older_image`. Sensor is 0.9.2. The command names 0.9.1 from the same server, with that artifact's hash. After commit the inventory shows 0.9.1 and the loader polls that image. The other slot is unchanged.
- `download_completes_before_commit`. The client finishes the body. The inactive half's length equals the artifact and the hash equals the command. The commit is the next write. The loader polls the new version only after that commit.
- `resume_finishes_the_same_artifact`. The server closes after 1000 bytes. The inactive half holds those bytes and the commit still names the old version. The client requests the remainder from byte 1000. The finished half hashes to the command. One commit follows, and the loader polls the new version.
- `short_download_leaves_the_old_version`. The server ends the body early, or the connection resets after a partial body. The stored length is short of the artifact. The hash check fails. The commit record is unchanged and the old version is still polled.
- `untrusted_url_writes_nothing`. The command names a host other than the fake server. The client opens no connection. The flash file and the commit record are unchanged.
- `command_deletes_one_slot`. "Delete logger" tombs that slot. The client opens no download. The following inventory omits logger.
- `abi_mismatch_is_rejected`. The server is offered an app built for a different ABI than the device reports. No bytes are written to the flash file.
- `bad_hash_is_rejected`. The download's hash does not match the command. The commit record is unchanged and the old version is still polled.
- `install_driver_binds_gimbal`. The inventory has the camera app and an empty `gimbal` slot. The command "bind gimbal to mg996-2axis 1.0.0" commits that slot and writes no pin row. The test then calls `reassign(tim1.ch1, gimbal, 0)` and `reassign(tim4.ch4, gimbal, 1)`. The next inventory shows kind driver, binding `gimbal`, protocol 1, and those two pins held by that image. The camera version is unchanged.
- `camera_command_sets_two_pulses`. The test datagram is yaw 90000 and pitch 0. After the driver's `schedule` wakes it, the stored widths are yaw 1500 µs and pitch 1000 µs. The roll and zoom widths are untouched.
- `zoom_sets_lens_only`. With `lens-zoom` installed, zoom 1000 sets the zoom entry to 2000 µs. The yaw entry stays 1500 µs.
- `app_cannot_set_a_pulse`. The camera app calls `pin_set_pulse`. The call returns a capability error. The table is unchanged.
- `replace_idles_then_runs_3axis`. The command binds `mg996-3axis` over `mg996-2axis`. The previous pins are idled and those frames stop before the new driver's first poll. Until that poll succeeds the map still names `mg996-2axis` and its IO. After the poll succeeds the slot has no pin rows. The test attaches `tim1.ch1`, `tim4.ch4`, and `tim4.ch3` to indexes 0, 1, and 2. The driver stores a period, and a command with a non-zero roll changes index 2. `mg996-2axis` is not polled again.
- `continuous_reports_rate_only`. Binding `servo-360-cont` and sending a yaw leaves every pulse unchanged. `motion.status` carries `rate_only`.
- `uninstall_parks_idle_and_closes`. Uninstall `gimbal`. The leases are revoked and the yaw, pitch, and roll frames stop. Advancing the clock adds no edges on those pins. The camera app's next send on `motion.command` returns closed. `lens-zoom` still sets zoom.
- `protocol_or_capability_rejected`. A driver with protocol 2 is refused. `reassign` of a missing pin, a reserved pin, an index outside the list, or a pin whose modes omit that entry's mode is refused. The commit record and the rows stay as they were.
- `erase_of_16k_does_not_copy`. The erase is 16 KB. Update sensor. The other image's range is not read and not written. The commit names sensor's inactive half only.
- `compact_copies_the_neighbor`. The erase is 128 KB. The active half holds camera. The command installs `mg996-2axis`. The inactive half holds camera at camera's offset and the driver in the free tail. Camera's hash equals the hash taken before the install. The commit names the inactive half. The loader polls the driver. Camera's version is unchanged.
- `compact_rollback_is_the_old_half`. The new driver's first `app_poll` returns a start error. The commit names the old half again. The driver is not polled. Camera's bytes in the active half are the bytes from before the copy.
- `compact_refuses_a_move`. The free tail is smaller than the image, and the image does not fit the range it would replace. No commit is written. Camera's offset is unchanged.

## Step 7. Networking

[Status](#status). Write one network stack in this tree. The IP stack takes the lwIP ideas: IPv4 and IPv6, ARP and neighbor discovery, UDP as one datagram, TCP as a byte stream beside UDP, DHCP or a static IPv4 address, and SLAAC or a static IPv6 address. PPP and SLIP stay out. lwIP is not linked. HTTP/1.0, HTTP/1.1, and HTTP/2 run on the TCP connection the service owns. HTTP/3 is QUIC on UDP, and the service owns that connection. The same source is what the later ports compile. The area is [networking](architecture/networking.md).

The performance audit is the first code. A received frame is one packet checked out of the pool. The driver queue holds that pointer, four of them, and does not keep a second copy of the frame. `checkout` of `len` bytes leaves the tail past `len` untouched. A frame the driver marks checked is not checksummed again. On the H723 the MAC is what marks it. The install programs the inactive half from the receive buffer. The half is the one step 6 selected from the erase size. A compacted install copies the survivors into that half and writes the image from the receive buffer. The image does not pass through a local socket or a grant. The host file in this step erases at 4 KB, so the gates program one image's half. The compacted copy is the step 6 `compact_` gates.

The security audit is the same step. A short frame, a length above 1500, and a bad checksum are dropped and counted. The waiter stays parked. Nothing past the packet is read. `recv` copies into the caller's grant. The address the app receives is not the pool packet and not the driver buffer.

The host fake driver injects one Ethernet frame and records one frame the stack sends. The net service polls the stack from the executor. The test enqueues a pointer the way the chip driver will. That path does not call the stack and does not poll an image. A full queue drops the frame and counts the drop.

The data partition is not in this step. The test writes the address the service reads. One image owns UDP port 9000 through the local datagram `"net.udp"`. A second image cannot take that port. A TCP payload uses the local stream `"net.tcp"`. An HTTP response body uses the local stream `"net.http"`. The image's buffer is not the frame the driver holds. The image does not hold the TCP connection, the HTTP/2 session, or the QUIC connection.

The step 6 management client then downloads through this stack. The fake server is the same repo. The slots are still the flash file. The host's own sockets are not the path. Renode and QEMU do not repeat this download: the H753 model has no Ethernet in these gates, and the ESP32 radio stays idle.

### Gates

- `frame_is_one_pool_packet`. The fake driver checks out one packet and enqueues the pointer. The address the stack reads is that packet. The queue holds no second copy. A 4-byte frame leaves byte 4 as the canary painted before the checkout.
- `checked_frame_skips_the_second_checksum`. The driver marks the frame checked. The stack accepts it and does not walk the payload again. A frame the driver does not mark is checked by the stack.
- `install_programs_the_slot_from_the_receive_buffer`. The inactive half receives the image bytes from the receive buffer. The packet pool's checked-out count does not grow with the image size. No grant holds the image.
- `short_frame_is_dropped`. The declared UDP length is longer than the frame. The drop count increments by one. The waiter on `"net.udp"` stays parked. No grant byte changes.
- `length_above_mtu_is_dropped`. The length field is 1501. The byte after the packet is a canary and is unchanged. The drop count increments by one. The waiter stays parked.
- `bad_checksum_is_dropped`. The checksum does not match. The drop count increments by one. The waiter stays parked. The pool packet returns.
- `recv_copies_into_the_grant`. A's buffer address is not the pool packet and not the driver buffer. Writing A's buffer after `recv` leaves the pool packet unchanged.
- `udp_payload_is_a_local_datagram`. The service address is 192.168.1.10. The fake driver injects 4 bytes to UDP port 9000 from 192.168.1.1. Image A is parked on `"net.udp"`. A's next poll returns those 4 bytes, and the peer address the service wrote is 192.168.1.1.
- `udp_send_is_one_frame`. Image A sends the bytes `ping` on `"net.udp"` to 192.168.1.1 port 9000. The frame the fake driver records carries `ping` as the UDP payload and 192.168.1.10 as the source. The address of A's buffer is not the address of that frame.
- `one_port_one_image`. Image A owns UDP port 9000. Image B's bind of port 9000 returns an error. The injected datagram wakes A only. B's poll count stays 0.
- `tcp_payload_is_a_local_stream`. The fake driver completes a TCP handshake on `"net.tcp"`. It then injects one payload byte. The image parked on that stream is the next poll and reads that byte. A second image parked on `"net.udp"` is not polled.
- `full_driver_queue_drops_the_frame`. Four packet pointers sit in the driver queue. The fifth enqueue increments the drop count by one. No fifth datagram is delivered. The packet pool's free count is unchanged.
- `dhcp_sets_the_address`. The service starts with no address. The fake driver answers DHCP with 192.168.1.20. The address the service reports is 192.168.1.20. The next UDP send uses that source.
- `static_address_skips_dhcp`. The test sets 192.168.1.10. The fake driver records no DHCP discover. The UDP send uses 192.168.1.10 as the source.
- `ipv6_udp_payload_is_a_local_datagram`. The service address is 2001:db8::10. The fake driver injects 4 bytes to UDP port 9000 from 2001:db8::1. Image A is parked on `"net.udp"`. A's next poll returns those 4 bytes, and the peer address the service wrote is 2001:db8::1.
- `neighbor_discovery_answers`. The fake driver sends a neighbor solicitation for 2001:db8::10. The frame the driver records is a neighbor advertisement for that address. No image is polled.
- `static_ipv6_skips_slaac`. The test sets 2001:db8::10. The fake driver records no router solicitation. The UDP send uses 2001:db8::10 as the source.
- `http10_body_is_a_local_stream`. The fake driver completes a TCP connection and carries one HTTP/1.0 response whose body is the byte `z`. The image parked on `"net.http"` reads `z`. The next read returns closed.
- `http11_keepalive_second_body`. The same connection carries a second HTTP/1.1 response whose body is the byte `y`. The image reads `y` on `"net.http"`. The connection stays open.
- `http2_one_stream_is_a_local_stream`. The fake driver completes an HTTP/2 connection and one stream whose body is the byte `x`. The image parked on `"net.http"` reads `x`. A second image parked on `"net.udp"` is not polled.
- `http3_quic_stream_is_a_local_stream`. The fake driver completes a QUIC handshake on UDP port 443 and one HTTP/3 stream whose body is the byte `w`. The image parked on `"net.http"` reads `w`. The address of that buffer is not the UDP datagram. The image parked on `"net.udp"` is not polled.
- `install_through_the_stack`. The sensor slot is empty. The command names version 0.9.1 and a URL on the fake server. The client downloads through the stack and the fake driver, and programs the inactive half from the receive buffer. The stored length equals the artifact, the hash matches, and the commit names that version. The loader polls it.
- `update_through_the_stack`. Sensor is 0.9.1. The command names 0.9.2 from the same server. The download is through the stack. After commit the loader polls 0.9.2. The other slot is unchanged.

## Step 8. Storage

[Status](#status). A byte array stands in for the flash device. The data disk is a slice of that array, with 256-byte pages. The map and the log use different page ranges. The map is `sequential-storage`. The log is its queue. There is no filesystem. The area is [storage](architecture/storage.md). The chip flash device is the device session after the solid version.

The kernel stamps the owner id into each stored key. The image passes the name. Apps and drivers use the same map. Each owner may hold 4 keys. The log record is a timestamp, the owner id, and the bytes. A full log erases the oldest page.

The vtable gains get, put, delete, and log append. It has no program and no erase.

### Gates

- `put_then_get_returns_the_value`. Image A puts the name `ssid` and the bytes `home`. The next get returns `home`. The stored key includes A's id. The address of A's buffer is not an address in the byte array.
- `owner_id_is_stamped`. Image B puts the name `ssid` and the bytes `shop`. A's get still returns `home`. B's get returns `shop`.
- `delete_drops_one_owner`. Delete A. A's get of `ssid` returns missing. B's get still returns `shop`. The log's record count is unchanged.
- `key_cap_refuses_one_more`. A already holds 4 keys. The next put returns an error. B's put of a new name still returns the value.
- `log_appends_in_order`. A appends `one`, then `two`. A read from the start returns `one` then `two`, each with A's id.
- `full_log_prunes_the_oldest_page`. Append until the log range is full, then append one more record. The oldest page is erased. The new record is present. The record that lived on the oldest page is gone. The map's `ssid` value is unchanged.
- `torn_put_keeps_the_previous`. A has put `home`. The next put of `away` fails before the new record's CRC is written. Reopen the byte array. A's get returns `home`.

## Step 9. Observability

[Status](#status). Publish the counters from [step 1](#step-1-memory). They already read one grant and the RAM pool. This step fills `packet_used_bytes` and `packet_free_bytes`, exposes `grant_stats` and `device_memory` on the vtable, and prints `image_memory` in the inventory. It does not change alloc, free, or who is polled. A kill and a budget record are appended to the [step 8](#step-8-storage) log. The area is [observability](architecture/observability.md).

`grant_stats` is that image's own vtable entry. `device_memory` is the same totals for every image. The kernel inventory is the only caller of `image_memory`.

### Gates

- `device_memory_counts_the_packet_pool`. Fill one socket to its depth. `packet_used_bytes` equals that depth times the packet size, and `packet_free_bytes` is the rest of the pool. The sender's `grant_stats` is unchanged. Closing the socket returns `packet_used_bytes` to 0.
- `grant_stats_is_private`. Image A allocates one block. A's `grant_stats` shows that block. B's `grant_stats` stays at B's own numbers. Both `device_memory` calls return the same reserved total. There is no vtable entry that returns A's stats to B.
- `image_memory_names_each_grant`. The kernel query for A returns A's grant size and A's used bytes. The query for B returns B's. The numbers are the step 1 `image_memory`. The names are the slot record.
- `inventory_lists_grant_use`. The published inventory contains `device_memory` and each image's grant size and used bytes. Deleting an image removes its line and returns its grant to `unreserved_bytes`.
- `kill_is_a_log_record`. Kill image A for a fault. The log gains one record that names A and the fault. The UART line is that same text. Deleting A does not remove the record.

## Step 10. Cortex-M kernel on Renode

[Status](#status). Bring up `bereg-port-cortex-m` on the Renode H753 model. UART, a hardware timer as the Embassy clock, the MPU seatbelt programmed once, and one app linked at a fixed address in emulated flash. The loader checks the header and polls that address. H723-only peripherals are out of scope. The image layout is still the one the H723 will use.

### Gates

- `uart_prints_manifest`. The Renode UART transcript contains the kernel version, ABI, and the one app version.
- `timer_wakes_sleep`. The app calls sleep. It is not polled again until the emulated timer fires. The following UART line is the app's "awoke" message.
- `modeled_irq_wakes_socket`. A Renode script writes the register that the test driver treats as a sensor-ready interrupt. The driver `try_send`s one datagram. The app's next poll prints that payload.
- `seatbelt_faults_a_ram_execute`. A test instruction fetch from SRAM raises a fault the kernel records. The app slot in flash is still executable.
- `same_gates_as_step_3_on_this_image`. The datagram exchange and the wrong-ABI refusal pass against this ELF, not against a Mac dylib.

## Step 11. Several slots on Renode

[Status](#status). Place the step 6 images in emulated flash: `camera`, `mg996-2axis`, and `lens-zoom`. MCUboot wraps the kernel image only. The kernel loader checks signatures. Reuse the step 6 commit rules on this flash. The H753 model erases internal flash in 128 KB blocks, which is above 16 KB, so those images and the sensor share one compacted pair. A neighbor hash is the image bytes at that image's offset. The update copies those bytes into the inactive half and does not change the offset. Those three images are placed by the test. An empty sensor slot is programmed by `bereg-port-cortex-m` from the step 6 artifact. This step does not download it. The port also programs the next kernel into the inactive kernel slot. MCUboot boots that image. The new kernel confirms only after the executor has polled once and the port has kicked the watchdog. An image that never confirms boots the previous kernel on the next reset. The app set stays. The kernel image is one this tree already built. A Renode reset is the reboot. The data disk is not written. The Renode timer calls the same kernel timer handler the host mock calls. The pin log is the step 5 log.

### Gates

- `update_does_not_erase_neighbors`. Update slot 2. The inactive half receives slot 1 and slot 3 at their old offsets. A hash of those copied images matches the hashes taken before the update. After commit, slot 1 and slot 3 still answer.
- `bad_signature_falls_back_one_slot`. Flip a byte in slot 2's new half after commit and reset. Slot 2 runs its previous half. Slots 1 and 3 still answer a datagram.
- `reset_mid_commit_keeps_old_half`. Reset Renode after the inactive half is programmed and before the commit record is written. After boot, slot 2 is still the old version.
- `three_apps_wake_only_the_listener`. The lens driver is parked on `recv`. The camera app sends on `lens.command`. The next poll after the send is `lens-zoom`, not the gimbal driver. A gimbal driver parked on `schedule` is not woken by that send.
- `driver_replace_does_not_erase_camera`. Replace `mg996-2axis` with `mg996-3axis`. A hash of the camera slot matches the hash taken before the replace. The UART transcript shows those frames stopped before the new driver's first poll.
- `install_on_emulated_flash`. The sensor slot is empty. `camera`, `mg996-2axis`, and `lens-zoom` are already placed. `bereg-port-cortex-m` copies those three into the inactive half at their old offsets, programs the step 6 sensor image 0.9.1 in the free tail, and writes the commit record. Reset Renode. After boot the loader polls 0.9.1. Hashes of the camera, gimbal, and zoom images match the hashes taken before the install.
- `update_on_emulated_flash`. Sensor is 0.9.1. The port copies the other images, programs 0.9.2 over sensor's range, and writes the commit record. Reset Renode. After boot the loader polls 0.9.2. The camera image's hash is unchanged.
- `kernel_upgrade_confirms_after_one_poll`. The port programs the next kernel, same ABI, into the inactive kernel slot. Reset. MCUboot boots it. The executor polls once, the port kicks the watchdog, and the image confirms. A second reset still boots that version. The camera, gimbal, and zoom versions are unchanged.
- `unconfirmed_kernel_boots_the_previous`. The new image never confirms. The next reset boots the previous kernel. The app-slot hashes match the hashes taken before the attempt.
- `bad_kernel_signature_keeps_the_old`. MCUboot rejects the inactive kernel image. The following boot is the previous kernel. No app slot is rewritten.
- `abi_change_refuses_the_old_images`. The new kernel's ABI is one higher. After confirm, the old camera image is not polled. A camera image rebuilt for the new ABI is polled. The gimbal image built for the old ABI stays unpolled.

## Step 12. ESP32 kernel on QEMU

[Status](#status). Bring up `bereg-port-esp32` as one FreeRTOS task running the same executor. `bereg-kernel`, `bereg-alloc`, and `bereg-abi` are the crates from the earlier steps, rebuilt for this target, not rewritten. Local sockets only. The radio core stays idle. There is no Wi-Fi association and no download. ESP32 flash erases at 4 KB, which is not above 16 KB, so each image keeps its own half. The compacted pair is not used on this port. One empty slot is programmed by the ESP-IDF flash calls from the step 6 artifact. The ESP-IDF bootloader owns the kernel A/B pair. The port programs the next kernel into the inactive kernel slot. The new kernel confirms only after one poll and a watchdog kick. An image that never confirms boots the previous kernel on the following start. App versions stay. A restart of QEMU is the reboot. The step 7 download stays on the Mac fake driver.

### Gates

- `qemu_uart_manifest`. `idf.py qemu` UART output contains the kernel version, ABI, and both app versions.
- `two_apps_exchange_on_xtensa`. The step 3 datagram exchange passes with the apps linked at ESP32 slot addresses.
- `one_slot_rollback_on_qemu`. The step 6 failed-first-poll rollback passes. The other app's version in the manifest does not change.
- `radio_core_is_idle`. The test does not open a Wi-Fi driver and does not allocate the vendor radio buffers.
- `install_on_qemu_flash`. One app slot is empty. The port erases the inactive half, programs the step 6 image 0.9.1, and writes the commit record. Restart QEMU. The UART manifest contains 0.9.1. The other app's version is unchanged.
- `update_on_qemu_flash`. That slot is 0.9.1. The port programs 0.9.2 and writes the commit record. Restart QEMU. The manifest contains 0.9.2. The other app's version is unchanged.
- `kernel_upgrade_confirms_on_qemu`. The next kernel has the same ABI. The ESP-IDF bootloader enters it. One poll runs, the watchdog is kicked, and the image confirms. Restart QEMU. The UART manifest shows the new kernel version and the same app versions.
- `unconfirmed_kernel_returns_on_qemu`. The new image does not confirm. The following boot's manifest shows the previous kernel version. The app versions are unchanged.

## Solid version

[Status](#status). The tree is solid when all of the following are true:

- Every gate in steps 1 through 12 is automated and green.
- The pin service is the only path that leases a pin. The descriptor it reads is the compiled `board.toml`.
- Step 6 has installed `mg996-2axis` and `lens-zoom`, and one mock-clock frame has logged the yaw and zoom edges.
- The H753 Renode script and the ESP32 QEMU script both boot the kernel, poll the camera app and one driver, deliver one socket wake, roll back one bad driver update, poll a version the port flash device committed before a reset, confirm one kernel upgrade, and boot the previous kernel when the new image never confirms.
- No app binary is linked into the kernel image. The loader is the only path that reaches `app_poll`.
- A written note lists what was not modeled: H723 ADC, DMA, the Ethernet MAC, external QSPI, the ESP32 Wi-Fi and Bluetooth drivers, and the chip flash device under the data disk. The step 7 stack is the fake driver. The step 8 disk is the byte array.

That note is the list of reasons to pick up a board. It is not a reason to skip a red gate.

## First device experiments

[Status](#status). Only after the solid version. The sessions below are the device-test cells in that table.

**STM32H723.** Flash the kernel through the probe. Confirm the UART transcript and the timer wake match the Renode gates. Then, one at a time: the real clock and wait states, ITCM for the kernel hot path, a GPIO, and the slot map on this chip's flash. Internal flash erases at 128 KB, so the apps are the compacted pair from step 11. If the board has QSPI, move app slots there. That NOR erases at 4 KB, so each image has its own half, and the step 11 neighbor-hash and rollback gates are repeated on that layout: a neighbor's bytes are not written. The first servo session replays the step 6 command: the same millidegrees must produce the same pulse widths on a real timer channel. Then repeat the step 7 UDP datagram on the Ethernet MAC. The payload and the peer address match the Mac gate. Then repeat `install_through_the_stack` and `update_through_the_stack` over that link: one image installs, the next command replaces it, and the neighbor image's hash is unchanged. Then repeat the step 8 put and get on the data disk. Any other H723-only peripheral starts after that.

**ESP32.** Flash the kernel. Repeat the QEMU datagram and rollback gates on the real UART. The erase is 4 KB, so the install still programs one image's half. Then enable the Wi-Fi driver, repeat the step 7 UDP datagram on that link, check the inventory against a real server, and repeat `install_through_the_stack` and `update_through_the_stack` over the air for `mg996-2axis`: the install binds it, and the update replaces that image. Then repeat the step 8 put and get on the data disk. The second core is part of this experiment. The QEMU idle-radio gate is not coverage for it.

Stop a device session when the behavior differs from a gate, and add a Mac regression for the software part of that difference before changing the kernel again.
