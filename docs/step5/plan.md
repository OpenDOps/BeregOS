# Step 5 board plan

Each substep is done and tested on the Mac before the next one starts. A substep is complete only when every gate listed under it is automated and green. A later substep may not start on a red gate. Steps 1 through 4 of the [main plan](../implementation-plan.md) stay green throughout. None of these substeps flash a board.

The contract is [board management](../architecture/board.md). That page describes the finished contract. This file is the order, the fixtures, the gates, and which part of the contract each substep turns on. A gate names the section it locks. What that contract still does not decide is [remaining](remaining.md) and [design issues](plan-design-issues.md).

Substeps are numbered 5.1 through 5.12, plus 5.6b, 5.8a, and 5.8b. "Step N" with no point always means step N of the [main plan](../implementation-plan.md). For example, main-plan [step 8](../implementation-plan.md#step-8-storage) is storage, and substep 5.8 is release.

## Order

| Substep | Starts when these are green | Blocks |
|---|---|---|
| 5.1–5.8 | The substep before it | The substep after it |
| [5.6b. Software timer](#substep-56b-software-timer) | 5.6 | Nothing |
| [5.8a. Capture](#substep-58a-capture) | 5.6 and 5.8. Its kill gate needs the release that 5.8 lands | 5.8b, and the gates in 5.9 and 5.10 marked as waiting for 5.8a |
| [5.8b. Docs](#substep-58b-docs) | 5.8a | Nothing |
| 5.9–5.12 | 5.8 and main-plan [step 8](../implementation-plan.md#step-8-storage) | The substep after it |

Substeps 5.1–5.8 and 5.8a have no storage map. The row is held in memory, and a new process starts with no rows. In those substeps the in-memory row is the publish in [Row](../architecture/board.md#row), and a put cannot fail. A slot replace keeps the previous image's rows and IO in memory. Those substeps may finish while main-plan step 8 is not started. Substeps 5.9–5.12 put, delete, and load the same rows through the map.

The test image is a cdylib from the [step 2 plan](../step2/plan.md). `kind`, `protocol`, `binding`, and `capabilities` stay step 6. Kill still reclaims the grant without `Drop`, and on the way it calls the pin service.

The STM board is the NUCLEO-H723ZG (MB1364, STM32H723ZGT6). The ESP32 board is the Espressif ESP32-DevKitC V4 with an ESP32-WROOM-32E module. The pin drawings are [NUCLEO-H723ZG](nucleo-h723zg-pins.canvas.tsx) and [ESP32-DevKitC](esp32-devkitc-pins.canvas.tsx).

## Status

Change the status cell when that substep's gates are all green. **Done** means those gates passed. **Not started** means this tree has no code for that substep yet.

| Substep | Depends on | Delivers | Status |
|---|---|---|---|
| [5.1. Descriptor](#substep-51-descriptor) | Main-plan step 4 | The board catalog, and the image's ordered list of modes | Done |
| [5.2. Vtable](#substep-52-vtable) | 5.1 | ABI 4, the first seven entries of the [signature](../architecture/board.md#signature) | Done |
| [5.3. Record](#substep-53-record) | 5.2 | Install remembers the list and leases nothing | Not started |
| [5.4. Attach](#substep-54-attach) | 5.3 | `reassign` is the only way a row appears | Not started |
| [5.5. Signal](#substep-55-signal) | 5.4 | GPIO direction, level, listen, and remove | Not started |
| [5.6. Frame](#substep-56-frame) | 5.5 | The pwm frame, `pin_restart`, the shared timer, and one published row | Not started |
| [5.6b. Software timer](#substep-56b-software-timer) | 5.6 | A timeline of pin changes, separate from the channel timer | Not started |
| [5.7. Schedule](#substep-57-schedule) | 5.6 | The frame runs while the image stays parked | Not started |
| [5.8. Release](#substep-58-release) | 5.7 | Kill drops the rows. The pins stay free | Not started |
| [5.8a. Capture](#substep-58a-capture) | 5.6, 5.8 | `pin_capture` arms a pdm data pin and its clock | Not started |
| [5.8b. Docs](#substep-58b-docs) | 5.8a | The other pin pages quote the board page | Not started |
| [5.9. Store](#substep-59-store) | 5.8, main-plan [step 8](../implementation-plan.md#step-8-storage) | The row, including IO, is put and deleted in the map | Not started |
| [5.10. Load](#substep-510-load) | 5.9 | The next open restores the binding and the IO | Not started |
| [5.11. Holes](#substep-511-holes) | 5.10 | A missing index stays unleased. A free pin stays free | Not started |
| [5.12. Reject](#substep-512-reject) | 5.11 | A row that cannot apply is dropped | Not started |

## Fixtures

The Mac gates compile [host.board.toml](host.board.toml) and link that table. The H723 crate compiles [stm32h723.board.toml](stm32h723.board.toml). The ESP32 crate compiles [esp32.board.toml](esp32.board.toml). Every substep links the host file. Substep 5.4 also reads the H723 table for `ld1` and a reserved pin. Substep 5.8a reads it for `mic.clk` and the data pins. The pin ids, the periods, the idle level, and which channels share a timer are the [catalog](../architecture/board.md#catalog).

On the host file timer `tim4` allows 20000 µs and 5000 µs, and both of its channels name that timer. A 5000 µs store on one of them while the other runs at 20000 µs is therefore refused by the [Timer](../architecture/board.md#timer) rule and not by the allowlist. Timer `tim3` allows only 20000 µs, and `tim3.ch1` is the pin a gate uses for an off-list refusal.

The host pool stays the step 2 pool: `ram_bytes = 16384`, `grant_cap = 8192`. A normal image asks for `grant_bytes = 4096` with a slab of 2048 and a stack of 1024. `window_bytes` stays 0. The two PCB files set `ram_bytes = 65536` and `grant_cap = 8192`. That is the grant pool, not the whole SRAM. The H723 has 564 KB. The ESP32 has 520 KB, and the radio takes its own share once it is on.

`ABI_VERSION` was 3 in [step 4](../step4/plan.md). It is 4. `MIN_ABI` is 4. The loader polls `MIN_ABI..=ABI_VERSION`. Substep 5.2 lands `pin_count`, `pins`, and the first seven pin entries, `pin_leased` through `pin_set_pulse`, and their seven `bereg-api` wrappers. Substep 5.6 appends `pin_restart` and its wrapper. Substep 5.8a appends `pin_capture` and `pin_sample` and their wrappers. Neither append raises `ABI_VERSION`. An entry introduced above an image's `abi` stays null for that image. Until 5.6 is green, `pin_restart` does not exist. Until 5.8a is green those two capture entries and wrappers do not exist, and a `pdm` row cannot be armed.

| Crate | What step 5 adds, and in which substep |
|---|---|
| `bereg-services` | 5.1. The compiled table. 5.3. The remembered list. 5.4. `reassign`. 5.5. Level, listen, and remove. 5.6. The frame, `pin_restart`, the shared timer, and one published row. 5.6b. The software timeline. 5.8. Kill drops the rows. 5.8a. Capture and the shared clock. 5.9–5.12. Put, delete, and load through the map. |
| `bereg-abi` | 5.2. `MIN_ABI`, `ABI_VERSION` 4, `PinNeed`, `pin_count`, `pins`, and the seven pin entries. 5.6. `pin_restart`, at the same `ABI_VERSION`. 5.8a. `pin_capture` and `pin_sample`, at the same `ABI_VERSION`. |
| `bereg-api` | 5.2. The wrappers. A null entry returns `PinError::Unavailable` and is not called. Each ABI code maps to its `PinError`. `pin_level` maps `NotReady` to `None`. 5.6. The `pin_restart` wrapper. 5.8a. The capture wrappers. `pin_sample` maps `NotReady` to `None`. |
| `bereg-kernel` | 5.2. The loader checks the pin list and accepts `MIN_ABI..=ABI_VERSION`. 5.3. Install records the list before the first poll and writes no row. 5.8. Kill calls the service before the grant is reclaimed. 5.10. Boot applies stored rows as the image is installed. |
| `bereg-port-host` | 5.5. `drive_level`, `drive_idle`, `set_input`, and `on_input`. 5.6. `arm_frame`. The handler copies the published row. 5.6b. `schedule_edge` and `apply_edges`. 5.8a. `arm_pdm` and `on_pdm`. The handler appends edges for a running pwm pin and queues an image only for a schedule deadline, a gpio sample, or a pdm sample. |
| Docs | 5.8b. The pin pages quote [board management](../architecture/board.md). |

## Substep 5.1. Descriptor

[Status](#status).

**Adds.** One board table type. The host file, the H723 file, and the ESP32 file all compile into it. The executor tests link the host table. One image fixture carries `PinNeed` entries and no catalog id. Locks [Catalog](../architecture/board.md#catalog).

**How it is tested.** `cargo test` in `bereg-services`. The test compiles the three files and reads the fixture header. A compile-fail test builds a `Pin` the catalog does not allow. No cdylib, no clock.

### Gates

- `catalog_is_the_file`. The host table has the timers, the four pins, the modes, and the idle level from [host.board.toml](host.board.toml). `tim1` and `tim4` allow 20000 µs and 5000 µs. `tim3` allows 20000 µs. `tim1.ch1` names `tim1`. `tim4.ch4` and `tim4.ch3` name `tim4`. `tim3.ch1` names `tim3`. Each pin lists `pwm` and `gpio`. No pin carries `periods_us`. No pin has a binding, a role, an image, or an assignment. `ram_bytes` is 16384. `grant_cap` is 8192.
- `board_files_match_the_modes`. Every pwm pin in both PCB files lists `pwm`, names a declared timer, and idles low. H723 `tim1` and ESP32 `ledc.timer0` allow 20000 µs and 5000 µs. H723 `tim4` and `tim3`, and the other ESP32 timers, allow 20000 µs. Those two files have a pad on every pwm pin. The host file has none. On the H723 file `ld1`, `ld2`, and `ld3` idle `low`. `b1`, `usb.dm`, `usb.dp`, and every `mic.*` pin idle `float`. `mic.clk` has `role = "clock"`. `mic.d1` through `mic.d5` name `clock = "mic.clk"`. No file names an image.
- `layout_follows_the_erase`. The host file and the ESP32 file erase at 4096 and say `per-image`. The H723 file erases at 131072 and says `compact`. `qspi` on the H723 file is false.
- `reserved_pin_lists_only_reserved`. Each reserved pin in the H723 table and the ESP32 table lists only `reserved`. It has no timer and no idle.
- `table_refuses_a_bad_pin`. A `Pin` that lists `reserved` and `gpio` does not compile. A reserved pin with an idle does not compile. A leasable pin with no idle does not compile. A timer with no `periods_us` does not compile. A pwm pin whose timer is not declared does not compile. A pdm data pin with no `clock` does not compile. A data pin whose `clock` is not a declared clock pin does not compile.
- `image_lists_modes_only`. The fixture header has `pin_count` 3. The modes are `pwm`, `pwm`, `gpio`, in that order. No field in the fixture is a catalog id.

## Substep 5.2. Vtable

[Status](#status).

**Adds.** The [signature](../architecture/board.md#signature) at `ABI_VERSION` 4, with the first seven pin entries, as in [Fixtures](#fixtures). The loader polls `MIN_ABI..=ABI_VERSION`. `bereg-api` returns `PinError::Unavailable` from a null entry and is not called.

**How it is tested.** One cdylib is built with `abi` 3. One is built at `ABI_VERSION` with `pin_count` 0, and the test reads the seven pointers and calls the wrappers. One is built with `pins` outside its range. One lists mode 0, one lists a bit outside the three modes, and one lists `PIN_PWM | PIN_GPIO`. The compile-fail test names `pad`, `catalog_id`, and `config_row` on the vtable. Fixtures built against this crate follow `ABI_VERSION`, so the earlier suites stay green.

### Gates

- `abi_3_is_not_polled`. The image's header `abi` is 3. The loader does not poll it. A second image at `ABI_VERSION` keeps its grant.
- `empty_list_fills_the_pin_entries`. `pin_count` is 0. The seven pin pointers are filled. The wrappers for `pin_leased`, `pin_set_level`, `pin_listen`, and `pin_remove` each return `Unavailable`. The image is polled.
- `pin_codes_keep_their_meaning`. A filled entry returning `-1`, `-2`, `-3`, and `-5` is `Unavailable`, `Unleased`, `Mode`, and `Conflict`. `-4` from `pin_set_pulse` is `NotReady`. `-4` from `pin_level` is `Ok(None)`. A return of 0 from `pin_level` is `Ok(Some)`. Any other negative code is `Unavailable`.
- `older_abi_nulls_the_new_entry`. `pin_entry` for an image at `MIN_ABI` and a call introduced at `ABI_VERSION + 1` is null. The same call for an image at that higher `abi` is filled. `ABI_VERSION` stays 4.
- `pins_outside_the_image_are_refused`. `pins` does not point inside the image. The loader does not poll it.
- `bad_mode_is_not_polled`. One image's mode is 0. Another's sets a bit outside `PIN_PWM`, `PIN_GPIO`, and `PIN_PDM`. The loader polls neither. A neighbor at `ABI_VERSION` keeps its grant.
- `mode_mask_is_polled`. The entry's mode is `PIN_PWM | PIN_GPIO`. The loader polls it. The pin pointers are filled.
- `vtable_has_no_pin_id`. A program that reads `pad`, `catalog_id`, or `config_row` on the vtable does not build.

## Substep 5.3. Record

[Status](#status).

**Adds.** Install remembers the list and writes no row, as in [Entry](../architecture/board.md#entry). The image exports `pin_leased` for each index. The test reads the rows.

**How it is tested.** Cdylibs with different `pins` lists. The test reads the exported flags, the rows, and that each image was polled. No clock. No `reassign`.

### Gates

- `install_leases_nothing`. One image lists two `pwm` entries. Both `pin_leased` results are 0. No row is written. The image is polled.
- `second_image_also_leases_nothing`. That image stays installed. A second image lists two `pwm` entries. All four `pin_leased` results are 0. The row set stays empty.
- `empty_list_binds_nothing`. `pin_count` is 0. Install writes no row. The image is polled.

## Substep 5.4. Attach

[Status](#status).

**Adds.** `reassign(pin, image, index, mode)` follows [Attach](../architecture/board.md#attach). The test calls it. The images export `pin_leased` only.

**How it is tested.** Two cdylibs. The test reads the rows, the flags, the boot log, and the idle level of a detached channel. One run uses the H723 table for `ld1` and for a reserved pin.

### Gates

- `boot_drives_every_pin_idle`. Before any install, the host log has one idle record for each of the four catalog pins, and no other record. Each timer channel is disabled.
- `attach_binds_the_named_index`. Image A lists `pwm`, then `gpio`. `reassign(tim1.ch1, A, 0, PIN_PWM)` returns 0. `reassign(tim4.ch4, A, 1, PIN_GPIO)` returns 0. Index 0 is `tim1.ch1` and the row binds `pwm`. Index 1 is `tim4.ch4` and the row binds `gpio`. Both IO values are empty. Both `pin_leased` results are 1. A's exports contain no catalog id. The log gains no edge for the bind. `reassign(tim1.ch1, A, 0, PIN_GPIO)` returns `Mode` when index 0's mask is only `pwm`. The row stays `pwm`.
- `second_image_stays_unleased`. A holds both of those pins. Image B lists one `pwm` entry. B's `pin_leased` is 0. No third row is written.
- `attach_same_entry_changes_nothing`. The pin is already on A at index 0. `reassign` of it onto A index 0 returns 0. The row and the flags stay. The log gains no edge.
- `move_frees_the_donor`. A holds `tim1.ch1` at index 0. B lists one `pwm` entry. `reassign(tim1.ch1, B, 0, PIN_PWM)` returns 0. B's index 0 is leased and the row binds `pwm`. A's index 0 is not leased. The log records `tim1.ch1` idle before the call returns. No other image gains a row.
- `attach_refuses_a_bad_target`. An unknown pin, an image that is not installed, and an index outside the list each return `Unavailable`. The rows stay.
- `attach_refuses_reserved`. The pin is reserved on the H723 table. `reassign` returns `Mode`. No row is written.
- `attach_refuses_a_mode_the_pin_lacks`. `ld1` lists `gpio` and not `pwm`. `reassign` of `ld1` onto a `pwm` index returns `Mode`. The rows stay.

## Substep 5.5. Signal

[Status](#status).

**Adds.** A leased `gpio` entry follows [GPIO](../architecture/board.md#gpio). `pin_remove` follows [Release](../architecture/board.md#release).

**How it is tested.** The test attaches `tim1.ch1` to index 0, which is `gpio`, and leaves a `pwm` index without a row or attaches it separately. One cdylib exports the level it read and its leased flags, and no catalog id. The test reads the mock log, the flags, and the rows. One run calls `on_input` while the image is parked.

### Gates

- `set_level_drives_the_mock_pin`. Index 0 is leased and its row is `tim1.ch1` as `gpio`. `pin_set_level(0, PIN_HIGH)` returns 0. The log records `tim1.ch1` high at the current time, before the call returns. The row stores output and high. The image's exports contain no catalog id. `pin_set_level` on a `pwm` index returns `Mode`. The log gains no record for that pin. An unleased index returns `Unleased`.
- `listen_stores_one_level`. The image calls `pin_listen(0)` and parks. The log gains an input record for `tim1.ch1` and no idle record for that call. `on_input(tim1.ch1, PIN_LOW)` stores `PIN_LOW`. The image is appended at its level. `pin_level(0)` writes `PIN_LOW`. A second sample before that poll overwrites the level and does not append the image again. Before the first sample, `pin_level` returns `None`. `pin_listen` on a `pwm` index returns `Mode`. `pin_set_level` after listen selects output and disarms listen.
- `remove_idles_and_stays_free`. The level is high. `pin_remove(0)` returns 0. The log records `tim1.ch1` at idle before the call returns. `pin_leased(0)` is 0. The row is gone. A second image with an unleased `gpio` entry stays unleased. `pin_remove` of an unleased index returns `Unleased`.

## Substep 5.6. Frame

[Status](#status).

**Adds.** The pwm frame follows [PWM](../architecture/board.md#pwm). `pin_restart` is appended after `pin_set_pulse`. `ABI_VERSION` stays 4. The shared counter follows [Timer](../architecture/board.md#timer). The publish follows [Row](../architecture/board.md#row). The test attaches `tim1.ch1` to index 0 before the stores.

**How it is tested.** One cdylib stores the period and the width on an index and exports its poll count and its leased flags. The test advances the mock clock and reads the log. A second image is attached to `tim3.ch1`. One run stores a new pulse every 10 ms across 100 ms. One run calls `pin_restart` at 10 ms. One run stores 5 ms while the 1500 µs low edge is armed. One run gives `tim1.ch1` to a third image during that same edge. `PinService::set_prepublish_hook` is compiled only under `cfg(test)`. The service calls that hook after the next value is built and before it replaces the published row. Those two runs call the handler from the hook, and again with the hook empty after the call returns.

### Gates

- `driver_period_sets_the_frame`. The image stores 20 ms and a width of 1500 µs on index 0. Advancing the mock clock by 20 ms logs a high edge and a low edge 1500 µs of virtual time later, on `tim1.ch1`. The image is not polled by the frame. A second `pin_set_period` of 20 ms returns 0, and the next high stays one period after the first store. A `pin_set_period` of 1 ms returns `Conflict`, and the next frame is still 20 ms. Storing 5 ms on index 0 emits one frame after 5 ms. The second image stores 20 ms on its `tim3.ch1` index. Storing 5 ms there returns `Conflict` because 5000 is not on timer `tim3`'s list, and that pin's period stays 20000.
- `unleased_index_refuses_the_store`. `pin_leased` for that index is 0. `pin_set_period`, `pin_set_pulse`, and `pin_restart` return `Unleased`. The log gains no edge for it.
- `pulse_width_is_inside_the_period`. The period is 20000 µs and the stored width is 1500. A pulse of 0, a pulse of 20000, and a pulse of 20001 each return `Conflict`. The stored width stays 1500. The following frame is still 1500 µs wide. A pulse before any period returns `NotReady`. `pin_restart` before the pulse returns `NotReady`. A store of 15000 µs returns 0. `pin_set_period(0, 5000)` then returns `Conflict`. The period stays 20000 and the pulse stays 15000. A store of 5000 µs returns 0 and keeps the origin. `pin_set_period(0, 5000)` returns `Conflict` because that period equals the pulse. The period stays 20000 and the pulse stays 5000.
- `pulse_update_keeps_the_cadence`. The period is 20000 µs and the first pulse is 1500 µs, both stored at time 0, so the origin is 0. The image then stores a new pulse every 10 ms through 90 ms: 2000 µs at 10000, 1000 µs at 30000, and further widths at 50000, 70000, and 90000. The log has high edges at 20000, 40000, 60000, 80000, and 100000 µs. The low edge after 20000 µs is 2000 µs wide. The low edge after 40000 µs is 1000 µs wide. Each low edge uses the pulse published before that high.
- `restart_begins_at_the_call`. The frame is running with period 20000 µs, pulse 1500 µs, and timer origin 0, so the next high is at 20000 µs. At 10000 µs, `pin_restart(0)` returns 0. The period stays 20000 and the pulse stays 1500. The high that was due at 20000 µs is absent. The next high is at 30000 µs, and its low edge is 1500 µs later. `pin_restart` on a gpio index returns `Mode`, and the timer origin stays. This channel is the one running on its timer.
- `shared_timer_refuses_a_retune`. `tim4.ch3` and `tim4.ch4` are both leased as `pwm`. Timer `tim4` allows 5000 µs. One channel has a stored period of 20000 µs. A store of 5000 µs on the other returns `Conflict`, and both stored periods stay. A store of 5000 µs on `tim4.ch4` while `tim4.ch3` is leased and has no stored period returns 0. A store of 5000 µs while the sibling lease is `gpio` returns 0.
- `shared_timer_shares_the_phase`. `tim4.ch4` stores period 20000 µs and pulse 1500 µs at time 0. The timer origin is 0. At 7000 µs, `tim4.ch3` stores period 20000 µs and pulse 800 µs. Both channels' highs land at 20000, 40000, and 60000. `tim4.ch4` stays high for 1500 µs. `tim4.ch3` stays high for 800 µs. The origin stays 0.
- `last_pwm_release_untunes_the_timer`. Both `tim4` channels store 20000 µs. `pin_remove` on one of them returns 0. A store of 5000 µs on the remaining channel returns 0.
- `store_publishes_one_row`. Index 0 is `tim1.ch1` with period 20000 µs and pulse 1500 µs. The high edge is in the log and the low edge is due 1500 µs later. `pin_set_period(0, 5000)` builds one row and then publishes it. The prepublish hook runs the handler. That copy logs the 1500 µs low edge, and the next high follows the new period. The other run leaves the hook empty and runs the handler after the call returns. That copy logs no edge at the old low time. The next high is one new period after the store.
- `reassign_publishes_one_row`. The same low edge is armed. `reassign(tim1.ch1, B, 0, PIN_PWM)` builds B with empty IO and then publishes that row. The prepublish hook runs the handler, and that copy logs the 1500 µs low edge. The other run leaves the hook empty and runs the handler after the call returns. That copy logs no edge at that time. Both runs idle the pin before the call returns. B stores no period and no pulse. A's index is unleased.

## Substep 5.6b. Software timer

[Status](#status). Starts when substep 5.6 is green. Substeps 5.7–5.12 do not wait for it.

**Adds.** The timeline follows [Software timer](../architecture/board.md#software-timer). `schedule_edge` and `apply_edges` are port operations. `schedule_edge` clears that pin's hardware pulse. `arm_frame` drops that pin's software edges.

**How it is tested.** One cdylib holds a gpio lease on `tim3.ch1` and a running pwm lease on `tim1.ch1`. The test reads the log, the armed interrupt time, and the poll count.

### Gates

- `edge_arms_the_next_change`. `schedule_edge(tim3.ch1, PIN_HIGH, 1000)` and `schedule_edge(tim3.ch1, PIN_LOW, 2500)` return 0. The interrupt is armed at 1000 µs. `apply_edges` at 1000 µs logs `tim3.ch1` high and arms 2500 µs. `apply_edges` at 2500 µs logs `tim3.ch1` low and leaves no interrupt armed. The image is not polled and it is not appended.
- `hardware_frame_drops_the_timeline`. `tim1.ch1` has a software edge at 5000 µs. The image then stores period 20000 µs and pulse 1500 µs. `arm_frame` runs, and the timeline no longer names `tim1.ch1`. The next high stays one period after the store.
- `software_edge_clears_the_pulse`. `tim4.ch4` runs with pulse 1500 µs and `tim4.ch3` runs with pulse 800 µs. The timer origin is 0 and the period is 20000 µs. `schedule_edge(tim4.ch4, PIN_HIGH, 5000)` returns 0. `tim4.ch4` has no stored pulse and no further hardware high. `tim4.ch3` keeps pulse 800 µs and its highs at 20000, 40000, and 60000. The origin stays 0. The interrupt is armed at 5000 µs.

## Substep 5.7. Schedule

[Status](#status).

**Adds.** The frame does not append the image, as in [PWM](../architecture/board.md#pwm). A gpio sample appends a parked image that is not already going to run, and a second sample stores the level, as in [GPIO](../architecture/board.md#gpio).

**How it is tested.** One cdylib, the step 2 sleep path under the name `schedule`. The test reads the queue and the log at 20 ms and at 100 ms. One run is the gimbal waiter: the camera has pushed it, it listens on `tim4.ch4`, and it awaits `schedule` at 100 ms. One run finds that image already in its level queue.

### Gates

- `schedule_does_not_move_the_pin`. The image awaits `schedule` and also holds a running pwm lease. A frame elapses while it is parked. The pin log gains edges. The image is not the next poll until its schedule deadline.
- `sample_skips_a_second_wake`. The camera has pushed the driver. `on_input(tim4.ch4, PIN_LOW)` stores `PIN_LOW`. The driver is not appended. The next poll is the stacked driver poll, and the camera resumes after it. The 100 ms deadline stays armed. When the driver is already in its level queue, the sample stores the level, that queue keeps one entry, and the deadline stays armed.

## Substep 5.8. Release

[Status](#status).

**Adds.** Kill and uninstall follow [Release](../architecture/board.md#release). A second image that was unleased stays unleased.

**How it is tested.** The frame cdylib and a second image whose `pwm` entry has no row. One run kills the holder and reads the other image's flag and the rows. One run kills after the high edge and before the low edge. The test reads the log, the idle level, the rows, and the poll count. The kill run also reads both grants.

### Gates

- `kill_frees_the_pin`. The holder of `tim1.ch1` is killed. That row is gone. The channel is idle. The other image's `pwm` entry stays unleased. The dying image is not polled. `Drop` does not run. The other image's grant is unchanged.
- `kill_mid_pulse_drives_idle`. The high edge is in the log and the low edge is not yet due. Kill runs the service, then reclaims the grant. The log gains the idle edge. Further clock advances add no edges on that pin. The dying image is not polled.

## Substep 5.8a. Capture

[Status](#status). Starts when substeps 5.6 and 5.8 are green. It needs the frame's publish from 5.6 and the kill release from 5.8. Substeps 5.9–5.12 do not wait for it, except the gates there marked as waiting for 5.8a.

**Adds.** A leased pdm data pin follows [PDM](../architecture/board.md#pdm). `pin_capture` and `pin_sample` are appended after `pin_restart`. `ABI_VERSION` stays 4. `arm_pdm` starts the clock. `on_pdm` delivers one sample.

**How it is tested.** One cdylib lists two `pdm` entries. One is built at `ABI_VERSION` with `pin_count` 0. The test links the H723 table, attaches `mic.d1` and `mic.d2`, and reads the log, the samples, and the rows. One run calls `on_pdm` while the image is parked. One run kills the holder. Fixtures built against this crate follow `ABI_VERSION`, so the earlier suites stay green.

### Gates

- `empty_list_fills_the_capture_entries`. `pin_count` is 0. All ten pin pointers are filled, including `pin_restart`, `pin_capture`, and `pin_sample`. Their wrappers return `Unavailable`. The image is polled.
- `capture_starts_the_clock`. `reassign(mic.d1, A, 0, PIN_PDM)` returns 0. `pin_capture(0)` returns 0. The log records `mic.clk` running and `mic.d1` armed before the call returns. The row stores armed. `pin_capture` on a `pwm` index returns `Mode`. The log gains no record for that pin. `pin_set_level`, `pin_listen`, `pin_set_period`, `pin_set_pulse`, and `pin_restart` on the pdm index each return `Mode`.
- `sample_stores_the_pair`. The image calls `pin_capture(0)` and parks. `on_pdm(mic.d1, 1, 1000)` stores 1000 at slot 0. `on_pdm(mic.d1, 2, 2000)` stores 2000 at slot 1. `pin_sample` writes each value. A slot past `mics` returns `Unavailable`. Before the first sample for a slot, `pin_sample` returns `None`. The image is appended once. A second sample before that poll overwrites the slot and does not append the image again.
- `clock_pin_is_not_attached`. Index 0 is a `pdm` entry. `reassign(mic.clk, A, 0, PIN_PDM)` returns `Mode`. No row is written. The clock stays idle.
- `last_release_stops_the_clock`. `mic.d1` and `mic.d2` are both capturing, so `mic.clk` is running. `pin_remove` on one index stops that data pin and leaves the clock running. `pin_remove` on the other stops the clock. The log records `mic.clk` idle before that call returns. A second image with an unleased `pdm` entry stays unleased.
- `kill_stops_the_clock`. The holder of `mic.d1` is killed while capture is armed and it is the only armed data pin. The row is gone. The log records `mic.clk` idle. The dying image is not polled.

## Substep 5.8b. Docs

[Status](#status). Starts when substep 5.8a is green, which means 5.1–5.8 are green too. It does not wait for main-plan [step 8](../implementation-plan.md#step-8-storage). Substeps 5.9–5.12 do not wait for this substep.

**Adds.** A check that the other pin pages quote [board management](../architecture/board.md) and do not describe a second attach rule. A call the vtable has is named with the arguments in the [signature](../architecture/board.md#signature). A call the vtable does not have is absent. A rule a test contradicted is rewritten on the board page, and those pages follow it.

The pages are [architecture](../architecture.md#board-descriptor-and-the-pin-service), [pin assignment](../app-lifecycle.md#pin-assignment), the pin calls in [gimbal and zoom](../app-design-example.md), the step 5 section of the [main plan](../implementation-plan.md#step-5-board), [platform API](../architecture/platform-api.md), and the pin paragraph of [storage](../architecture/storage.md).

**How it is tested.** `cargo test` in `bereg-abi`. `docs_name_the_landed_calls` parses the `rust` code blocks of the board page with `syn` and compares entry names and argument types with the `Vtable` struct. `docs_omit_a_call_the_code_lacks` fails on `pin_alloc`, a role argument, or an image read of the config row in the listed pages. `docs_quote_the_board_page` checks the links under `docs/`. No new cdylib. The tests for 5.1–5.8 and 5.8a stay green.

### Gates

- `docs_quote_the_board_page`. Those pages point at the board page for the calls, the row, and attach. They do not say that install binds a free pin, and they do not say that a release fills a waiter. Every relative link under `docs/` resolves.
- `docs_name_the_landed_calls`. The board page's `rust` blocks list the pin entries in `Vtable` order, with the same argument types. The page lists ten. An entry the struct does not have yet is a suffix of that list. When the struct has ten pin entries the lists are the same length. An example there passes an index. It does not pass a catalog id.
- `docs_omit_a_call_the_code_lacks`. Those pages do not name `pin_alloc`, a role as a vtable argument, or an image read of the config row, unless that call is present in `bereg-abi`.

## Substep 5.9. Store

[Status](#status). Starts when substep 5.8 and main-plan [step 8](../implementation-plan.md#step-8-storage) are green.

**Adds.** `reassign`, a successful IO store, and kill put and delete the [row](../architecture/board.md#row). The owner is the kernel. A slot replace idles the pins and leaves the rows, as in [Release](../architecture/board.md#release).

**How it is tested.** The byte array and the map from main-plan step 8. The test reads the map after an attach, after a period and pulse store, after a `reassign` move, and after a kill. One run fails the put before the new record is durable. One run fails the delete inside a kill. One run deletes the occupant and then fails the put. One image calls get on the pin key.

### Gates

- `attach_puts_the_row`. `reassign` binds `tim1.ch1` at index 0. The map value names that image, that index, and `pwm`, with empty IO. The image's get of the key returns missing. The image still holds fewer than 4 of its own keys, and a fifth image key is still the one the cap refuses.
- `io_put_follows_the_store`. The image stores 20000 µs and 1500 µs on that index. The map value holds both numbers. A refused period leaves the previous numbers.
- `move_puts_the_new_row`. `reassign` moves `tim1.ch1` to another image and index. The map value names the new image and the new index, with empty IO. The donor's index is absent.
- `kill_deletes_the_row`. Kill idles that image's pins, then removes its pin keys. A get by the kernel owner returns missing. A neighbor's pin key stays.
- `failed_delete_still_idles`. The delete inside a kill fails. The log has the idle record. The pin has no further edges. After reopen the row is gone.
- `failed_put_keeps_the_row`. The put of a new binding fails before the record is durable. No other pin holds that index. The in-memory row is the previous binding. The log gains no idle edge, and no other image gains a row.
- `reassign_fails_between_keys`. Index 0 is `tim4.ch4`. `reassign(tim1.ch1, A, 0, PIN_PWM)` deletes that occupant, then the put fails. The call returns `Unavailable`. Index 0 is unleased. `tim4.ch4` and `tim1.ch1` are idle. Neither pin has a row.
- `pdm_put_stores_armed`. This gate also waits for substep 5.8a. `pin_capture` on `mic.d1` puts armed and no sample. `pin_remove` deletes that key.

## Substep 5.10. Load

[Status](#status). Starts when substep 5.9 is green.

**Adds.** Opening the map applies rows as the image is installed, as in [Row](../architecture/board.md#row). A stored period and pulse arm the frame without a new store.

**How it is tested.** The array from main-plan step 8, closed and reopened in a new process. The same image id is installed. The test reads `pin_leased`, the rows, and the edge log before any new period store.

### Gates

- `load_restores_the_binding_and_the_io`. The map has `tim1.ch1` at index 0 with period 20000 µs and pulse 1500 µs, and `tim4.ch4` at index 1 with the same IO. After that image is installed, both `pin_leased` results are 1. The rows name the same pins. Advancing the clock by 20 ms, with no new store, logs one frame on `tim1.ch1`.
- `load_restores_a_gpio_level`. The map has a gpio output high on the bound pin. After install, and before the image is polled, the log has driven that pin high.
- `load_restarts_the_pdm_clock`. This gate also waits for substep 5.8a. The map has `mic.d1` at index 0 armed. After install, and before the image is polled, the log records `mic.clk` running. `pin_sample` returns `None`.
- `replace_keeps_the_rows`. The map has `tim1.ch1` for image A at index 0 with period 20000 µs and pulse 1500 µs. A slot replace idles the pin. The map value still names A and those numbers. The new image's index is unleased. Closing and reopening before that image's first `poll` succeeds installs A, and the row is leased with that IO. A failed first `poll` drives that IO again. A successful first `poll` deletes the row.

## Substep 5.11. Holes

[Status](#status). Starts when substep 5.10 is green.

**Adds.** Load keeps stored indexes and leaves the rest unleased. A pin with no row stays free. Locks the hole rule in [Row](../architecture/board.md#row).

**How it is tested.** The map is prepared with one row. The image lists two `pwm` entries. The test reads both flags and the rows after install. A second free pin is never named.

### Gates

- `load_leaves_holes_empty`. The map has `tim4.ch4` at index 1. The image lists two `pwm` entries. After install, index 1 stays `tim4.ch4`. Index 0 stays unleased. `tim1.ch1` has no row.

## Substep 5.12. Reject

[Status](#status). Starts when substep 5.11 is green.

**Adds.** Load drops a row it cannot apply, as in [Row](../architecture/board.md#row). The pin is then free. A row that applies is kept.

**How it is tested.** The map is prepared with bad rows and one good row. The test installs the image the good row names, reads the rows after that install, and reads them again after the slot scan.

### Gates

- `load_drops_a_row_that_cannot_apply`. One row names a pin that is not in the catalog. One names a reserved pin. One names an image id that is not installed. One names an index past `pin_count`. One names a mode that is clear in that index's mask. One names a 5000 µs period on `tim4.ch3` after `tim4.ch4` was restored at 20000 µs, so it would retune a timer already restored from an earlier pin. One names period 5000 µs and pulse 15000 µs. One names period 5000 µs and pulse 5000 µs. Each is absent after the apply point for that check, and the pin is free when it exists. A good row for `tim4.ch4` at index 0 stays, and `pin_leased` for that index is 1.
