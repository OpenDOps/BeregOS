# Step 5 board plan

Each substep is done and tested on the Mac before the next one starts. A substep is complete only when every gate listed under it is automated and green. A later substep may not start on a red gate. Steps 1 through 4 of the [main plan](../implementation-plan.md) stay green throughout. None of these substeps flash a board.

The contract is [board management](../architecture/board.md). That page describes the finished contract. This file is the order, the fixtures, the gates, and which part of the contract each substep turns on. A gate names the section it locks. A gate that reads the host log compares a sequence of [`LogRecord`](../architecture/board.md#port). What that contract still does not decide is [remaining](remaining.md) and [design issues](plan-design-issues.md).

Substeps are numbered 5.1 through 5.17, plus 5.6b, 5.8a, and 5.8b. "Step N" with no point always means step N of the [main plan](../implementation-plan.md). For example, main-plan [step 8](../implementation-plan.md#step-8-storage) is storage, and substep 5.8 is release. The [step 2](../step2/plan.md), [step 3](../step3/plan.md), and [step 4](../step4/plan.md) plans keep substeps numbered 1, 2, 3 inside their own files. Those numbers sit under a plan that is already step 2, 3, or 4, so they do not name a main-plan step. A step 5 test file names its substep in the first line, as `5.N`.

## Order

| Substep | Starts when these are green | Blocks |
|---|---|---|
| 5.1–5.8 | The substep before it | The substep after it |
| [5.6b. Software timer](#substep-56b-software-timer) | 5.6 | Nothing |
| [5.8a. Capture](#substep-58a-capture) | 5.6 and 5.8. Its kill gate needs the release that 5.8 lands | 5.8b, 5.16, and the gates in 5.9 and 5.10 marked as waiting for 5.8a |
| [5.8b. Docs](#substep-58b-docs) | 5.8a | Nothing |
| 5.9–5.12 | 5.8 and main-plan [step 8](../implementation-plan.md#step-8-storage) | The substep after it |
| [5.13. Device file](#substep-513-device-file) | 5.12 | 5.14 and 5.15 |
| [5.14. Servo](#substep-514-servo) | 5.13 | Nothing |
| [5.15. Schedule](#substep-515-schedule) | 5.13 | 5.16 |
| [5.16. Play](#substep-516-play) | 5.15 and 5.8a | 5.17 |
| [5.17. Decode](#substep-517-decode) | 5.16 | Nothing |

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
| [5.6. Frame](#substep-56-frame) | 5.5 | The pwm frame, the period owner, `pin_restart`, the shared timer, and one published row | Not started |
| [5.6b. Software timer](#substep-56b-software-timer) | 5.6 | A timeline of pin changes, separate from the channel timer | Not started |
| [5.7. Schedule](#substep-57-schedule) | 5.6 | The frame runs while the image stays parked | Not started |
| [5.8. Release](#substep-58-release) | 5.7 | Kill drops the rows. The pins stay free | Not started |
| [5.8a. Capture](#substep-58a-capture) | 5.6, 5.8 | `pin_capture` arms a pdm data pin and its clock | Not started |
| [5.8b. Docs](#substep-58b-docs) | 5.8a | The other pin pages quote the board page | Not started |
| [5.9. Store](#substep-59-store) | 5.8, main-plan [step 8](../implementation-plan.md#step-8-storage) | The mapping and the settings are put. A signal is not | Not started |
| [5.10. Load](#substep-510-load) | 5.9 | The next open restores the mapping and the settings. The signal is empty | Not started |
| [5.11. Holes](#substep-511-holes) | 5.10 | A missing index stays unleased. A free pin stays free | Not started |
| [5.12. Reject](#substep-512-reject) | 5.11 | A row that cannot apply is dropped | Not started |
| [5.13. Device file](#substep-513-device-file) | 5.12 | A device file attaches a virtual device to catalog pins | Not started |
| [5.14. Servo](#substep-514-servo) | 5.13 | `bereg-sim-mg996` reports the angle of a completed pulse | Not started |
| [5.15. Schedule](#substep-515-schedule) | 5.13 | A clip file names the audio files and when each starts | Not started |
| [5.16. Play](#substep-516-play) | 5.15, 5.8a | The virtual microphone drives the data pin from the clip | Not started |
| [5.17. Decode](#substep-517-decode) | 5.16 | `pin_sample` matches the file samples still in the window | Not started |

## Fixtures

The Mac gates compile [host.board.toml](host.board.toml) and link that table. The H723 crate compiles [stm32h723.board.toml](stm32h723.board.toml). The ESP32 crate compiles [esp32.board.toml](esp32.board.toml). Every substep links the host file. Substep 5.4 also reads the H723 table for `ld1` and a reserved pin. Substep 5.8a reads it for `mic.clk` and the data pins. Substeps 5.13 through 5.17 read the host table for the servo and the H723 table for the microphone. A device file names those pins. A clip file names the WAV inputs and the time each one starts. The pin ids, the periods, the idle level, and which channels share a timer are the [catalog](../architecture/board.md#catalog).

On the host file timer `tim4` allows 20000 µs and 5000 µs, and both of its channels name that timer. A 5000 µs store on one of them while the other runs at 20000 µs is therefore refused by the [Timer](../architecture/board.md#timer) rule and not by the allowlist. Timer `tim3` allows only 20000 µs, and `tim3.ch1` is the pin a gate uses for an off-list refusal. The H723 file has the same timer shape, so the same refusal can fire on that board. The ESP32 file gives each channel its own timer.

The host pool stays the step 2 pool: `ram_bytes = 16384`, `grant_cap = 8192`. A normal image asks for `grant_bytes = 4096` with a slab of 2048 and a stack of 1024. `window_bytes` stays 0. The two PCB files set `ram_bytes = 65536` and `grant_cap = 8192`. That is the grant pool, not the whole SRAM. The H723 has 564 KB. The ESP32 has 520 KB, and the radio takes its own share once it is on.

`ABI_VERSION` was 3 in [step 4](../step4/plan.md). It is 4. `MIN_ABI` is 4. The loader polls `MIN_ABI..=ABI_VERSION`. Substep 5.2 lands `pin_count`, `pins`, and the first seven pin entries, `pin_leased` through `pin_set_pulse`, and their seven `bereg-api` wrappers. Substep 5.6 appends `pin_period` and `pin_restart` and their wrappers. Substep 5.8a appends `pin_capture` and `pin_sample` and their wrappers. Neither append raises `ABI_VERSION`. An entry introduced above an image's `abi` stays null for that image. Until 5.6 is green, `pin_restart` does not exist. Until 5.8a is green those two capture entries and wrappers do not exist, and a `pdm` row cannot be armed.

| Crate | What step 5 adds, and in which substep |
|---|---|
| `bereg-services` | 5.1. The compiled table. 5.3. The remembered list. 5.4. `reassign`. 5.5. Level, listen, and remove. 5.6. The frame, the period owner, `pin_restart`, the shared timer, and one published row. 5.6b. The software timeline. 5.8. Kill drops the rows. 5.8a. Capture and the shared clock. 5.9–5.12. Put, delete, and load through the map. |
| `bereg-abi` | 5.2. `MIN_ABI`, `ABI_VERSION` 4, `PinNeed`, `pin_count`, `pins`, and the seven pin entries. 5.6. `pin_period` and `pin_restart`, at the same `ABI_VERSION`. 5.8a. `pin_capture` and `pin_sample`, at the same `ABI_VERSION`. |
| `bereg-api` | 5.2. The wrappers. A null entry returns `PinError::Unavailable` and is not called. Each ABI code maps to its `PinError`. `pin_level` maps `NotReady` to `None`. 5.6. The `pin_period` and `pin_restart` wrappers. `pin_period` maps `NotReady` to `None`. 5.8a. The capture wrappers. `pin_sample` maps `NotReady` to `None`. |
| `bereg-kernel` | 5.2. The loader checks the pin list and accepts `MIN_ABI..=ABI_VERSION`. 5.3. Install records the list before the first poll and writes no row. 5.8. Kill and `uninstall` call the service before the grant is reclaimed. `replace` stands in for the step 6 slot commit. `set_prerelease_hook` under `cfg(test)`. 5.10. Boot applies stored rows as the image is installed. |
| `bereg-port-host` | 5.5. `drive_level`, `drive_idle`, `set_input`, and `on_input`. 5.6. `arm_frame`. The handler copies the published row. 5.6b. `schedule_edge` and `apply_edges`. 5.8a. `arm_pdm` and `on_pdm`. The handler appends edges for a running pwm pin and queues an image only for a schedule deadline, a gpio sample, or a pdm sample. |
| Docs | 5.8b. The pin pages quote [board management](../architecture/board.md). |
| `bereg-sim-mg996` | 5.13. Reads the device file. 5.14. Reports the servo angle. A test depends on it. The kernel image does not. |
| `bereg-sim-mic` | 5.13. Reads the device file. 5.15. Reads the clip file. 5.16. Drives the data pin. 5.17. The span is checked against the file. A test depends on it. The kernel image does not. |

## Substep 5.1. Descriptor

[Status](#status).

**Adds.** One board table type. The host file, the H723 file, and the ESP32 file all compile into it. The executor tests link the host table. One image fixture carries `PinNeed` entries and no catalog id. Locks [Catalog](../architecture/board.md#catalog).

**How it is tested.** `cargo test` in `bereg-services`. The test compiles the three files and reads the fixture header. A compile-fail test builds a `Pin` the catalog does not allow. No cdylib, no clock.

### Gates

- `catalog_is_the_file`. The host table has the timers, the four pins, the modes, and the idle level from [host.board.toml](host.board.toml). `tim1` and `tim4` allow 20000 µs and 5000 µs. `tim3` allows 20000 µs. `tim1.ch1` names `tim1`. `tim4.ch4` and `tim4.ch3` name `tim4`. `tim3.ch1` names `tim3`. Each pin lists `pwm` and `gpio`. No pin carries `periods_us`. No pin has a binding, a role, a window, an image, or an assignment. `ram_bytes` is 16384. `grant_cap` is 8192.
- `board_files_match_the_modes`. The timer shape is each timer in declaration order, its periods, and the pwm pins that name it in catalog order. The H723 shape equals the host shape: `tim1` with 20000 µs and 5000 µs on `tim1.ch1`, `tim4` with 20000 µs and 5000 µs on `tim4.ch4` and `tim4.ch3`, and `tim3` with 20000 µs on `tim3.ch1`. The ESP32 shape is `ledc.timer0` with 20000 µs and 5000 µs on `ledc0`, and `ledc.timer1` through `ledc.timer3` with 20000 µs, each on its one channel. Every pwm pin in both PCB files idles low and has a pad. The host file has none. On the H723 file `ld1`, `ld2`, and `ld3` idle `low`. `b1`, `usb.dm`, `usb.dp`, and every `mic.*` pin idle `float`. `mic.clk` has `role = "clock"`. `mic.d1` through `mic.d5` name `clock = "mic.clk"`, `input = "window"`, and `window_us` 20000. `mic.clk` names neither a window nor a period. No file names an image.
- `layout_follows_the_erase`. The host file and the ESP32 file erase at 4096 and say `per-image`. The H723 file erases at 131072 and says `compact`. `qspi` on the H723 file is false.
- `reserved_pin_lists_only_reserved`. Each reserved pin in the H723 table and the ESP32 table lists only `reserved`. It has no timer and no idle.
- `table_refuses_a_bad_pin`. A `Pin` that lists `reserved` and `gpio` does not compile. A reserved pin with an idle does not compile. A leasable pin with no idle does not compile. A timer with no `periods_us` does not compile. A pwm pin whose timer is not declared does not compile. A pdm data pin with no `clock` does not compile. A data pin whose `clock` is not a declared clock pin does not compile. A window with no period does not compile. A window on a clock pin does not compile.
- `image_lists_modes_only`. The fixture header has `pin_count` 3. The modes are `pwm`, `pwm`, `gpio`, in that order. No field in the fixture is a catalog id.

## Substep 5.2. Vtable

[Status](#status).

**Adds.** The [signature](../architecture/board.md#signature) at `ABI_VERSION` 4, with the first seven pin entries, as in [Fixtures](#fixtures). The loader polls `MIN_ABI..=ABI_VERSION`. `bereg-api` returns `PinError::Unavailable` from a null entry and is not called.

**How it is tested.** One cdylib is built with `abi` 3. One is built at `ABI_VERSION` with `pin_count` 0, and the test reads the seven pointers and calls the wrappers. One is built with `pins` outside its range. One lists mode 0, one lists a bit outside the three modes, and one lists `PIN_PWM | PIN_GPIO`. The compile-fail test names `pad`, `catalog_id`, and `config_row` on the vtable. Fixtures built against this crate follow `ABI_VERSION`, so the earlier suites stay green.

### Gates

- `abi_3_is_not_polled`. The image's header `abi` is 3. The loader does not poll it. A second image at `ABI_VERSION` keeps its grant.
- `empty_list_fills_the_pin_entries`. `pin_count` is 0. The seven pin pointers are filled. The wrappers for `pin_leased`, `pin_set_level`, `pin_listen`, `pin_level`, `pin_remove`, `pin_set_period`, and `pin_set_pulse` on index 0 each return `Unavailable`, and no other error. The image is polled.
- `pin_codes_keep_their_meaning`. A filled entry returning `-1`, `-2`, `-3`, and `-5` is `Unavailable`, `Unleased`, `Mode`, and `Conflict`. `-4` from `pin_set_pulse` is `NotReady`. `-4` from `pin_level` is `Ok(None)`. A return of 0 from `pin_level` is `Ok(Some)`. Any other negative code is `Unavailable`.
- `older_abi_nulls_the_new_entry`. `pin_entry` for an image at `MIN_ABI` and a call introduced at `ABI_VERSION + 1` is null. The same call for an image at that higher `abi` is filled. `ABI_VERSION` stays 4.
- `pins_outside_the_image_are_refused`. `pins` does not point inside the image. The loader does not poll it.
- `bad_mode_is_not_polled`. One image's mode is 0. Another's sets a bit outside `PIN_PWM`, `PIN_GPIO`, and `PIN_PDM`. The loader polls neither. A neighbor at `ABI_VERSION` keeps its grant.
- `mode_mask_is_polled`. The entry's mode is `PIN_PWM | PIN_GPIO`. The loader polls it. The pin pointers are filled.
- `vtable_has_no_pin_id`. A program that reads `pad`, `catalog_id`, or `config_row` on the vtable does not build.
- `header_offsets_are_explicit`. `AppHeader` stores `_pad_abi` and `_pad_pins`. On a 64-bit target `pin_count` is at 24, `pins` is at 32, and the header is 40 bytes. On a 32-bit target `pin_count` is at 20, `pins` is at 24, and the header is 28 bytes. `magic` is at 0 and `entry` is at 16 on both. The crate does not build when an offset moves.

## Substep 5.3. Record

[Status](#status).

**Adds.** Install remembers the list and writes no row, as in [Entry](../architecture/board.md#entry). The image exports `pin_leased` for each index. The test reads the rows.

**How it is tested.** Cdylibs with different `pins` lists. The test reads the exported flags, the rows, and that each image was polled. One image calls the raw `pin_leased` entry with a null `out`, and with a sentinel in `out` and an index past `pin_count`. No clock. No `reassign`.

### Gates

- `install_leases_nothing`. One image lists two `pwm` entries. Both `pin_leased` results are 0. No row is written. The image is polled.
- `leased_checks_out_then_index`. That image calls `pin_leased(0)` with a null `out`. The call returns `-1`. It calls `pin_leased(2)` with `out` holding a sentinel. The call returns `-1` and the sentinel stays. The wrappers return `Unavailable` for both.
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

**How it is tested.** One cdylib lists `gpio`, `pwm`, `gpio`. The test attaches `tim1.ch1` to index 0 as `gpio` and `tim4.ch4` to index 1 as `pwm`. Index 2 has no row. A mode refusal uses index 1, because [Calls](../architecture/board.md#calls) checks the lease before the mode. An unleased refusal uses index 2. `tim4.ch3` and `tim3.ch1` have no row. The cdylib exports the level it read and its leased flags, and no catalog id. The test reads the mock log, the flags, the rows, and the queue. One run calls `on_input` while the image is parked.

### Gates

- `set_level_drives_the_mock_pin`. Index 0 is leased and its row is `tim1.ch1` as `gpio`. `pin_set_level(0, PIN_HIGH)` returns 0. The log records `tim1.ch1` high at the current time, before the call returns. The row stores output and high. The image's exports contain no catalog id. `pin_set_level` on index 1, which is `pwm`, returns `Mode`. The log gains no record for `tim4.ch4`. `pin_set_level` on index 2, which is unleased, returns `Unleased`.
- `listen_stores_one_level`. The image calls `pin_listen(0)` and parks. The log gains an `Input` record for `tim1.ch1` and no `Idle` record for that call. `on_input(tim1.ch1, PIN_LOW)` stores `PIN_LOW`. The image is appended at its level. `pin_level(0)` writes `PIN_LOW`. A second sample before that poll overwrites the level and does not append the image again. The overwritten level is lost. Before the first sample, `pin_level` returns `None`. A second `pin_listen(0)` returns 0. The held sample and the log stay. `pin_level(0)` with a null `out` returns `-1`. `pin_listen` on index 1 returns `Mode`.
- `sample_for_a_pin_not_listening_is_dropped`. Each case below changes no stored level, adds no log record, and appends nothing. The image is parked for every case. `on_input(tim4.ch3, PIN_LOW)` names a pin with no row. `on_input(tim4.ch4, PIN_LOW)` names index 1, which is leased as `pwm`. After `pin_set_level(0, PIN_HIGH)` has selected output and disarmed listen, `on_input(tim1.ch1, PIN_LOW)` names an output. `pin_level(0)` then returns `Mode`.
- `remove_idles_and_stays_free`. The level is high. `pin_remove(0)` returns 0. The log records `tim1.ch1` at idle before the call returns. `pin_leased(0)` is 0. The row is gone. A second image with an unleased `gpio` entry stays unleased. `pin_remove` of an unleased index returns `Unleased`.

## Substep 5.6. Frame

[Status](#status).

**Adds.** The pwm frame follows [PWM](../architecture/board.md#pwm). `pin_period` and `pin_restart` are appended after `pin_set_pulse`. `ABI_VERSION` stays 4. The period owner follows [Timer](../architecture/board.md#timer). The publish follows [Row](../architecture/board.md#row). The test attaches `tim1.ch1` to index 0 before the stores.

**How it is tested.** One cdylib stores the period and the width on an index and exports its poll count and its leased flags. The test advances the mock clock and reads the log. A second image is attached to `tim3.ch1`. One run stores a new pulse every 10 ms across 100 ms. One run calls `pin_restart` at 10 ms. One run stores 5 ms while the 1500 µs low edge is armed. One run gives `tim1.ch1` to a third image during that same edge. `PinService::set_prepublish_hook` is compiled only under `cfg(test)`. The service calls that hook after the next value is built and before it replaces the published row. Those two runs call the handler from the hook, and again with the hook empty after the call returns.

### Gates

- `period_and_pulse_start_the_frame`. The image stores 20 ms and a width of 1500 µs on index 0 at time 0. Advancing the mock clock by 20 ms logs `Level` high on `tim1.ch1` at 20000 µs and `Idle` at 21500 µs. The image is not polled by the frame. A second `pin_set_period` of 20 ms returns 0, and the next high stays at 40000 µs.
- `off_list_period_is_refused`. The frame from the gate above is running. `pin_set_period(0, 1000)` returns `Conflict`. The period stays 20000 µs and the next high stays where it was.
- `owner_switches_to_5ms`. The frame from the first gate is running, and this image owns `tim1`. `pin_set_period(0, 5000)` at time `t` returns 0. The next high is at `t + 5000` µs, and the one after it is 5000 µs later. The pulse stays 1500 µs.
- `allowlist_is_per_timer`. The second image holds `tim3.ch1` and stores 20 ms on it. Its `pin_set_period` of 5 ms returns `Conflict`, because 5000 is not on timer `tim3`'s list, though it is on `tim1`'s. That pin's period stays 20000 µs. `tim1.ch1`'s frame is unchanged.
- `unleased_index_refuses_the_store`. `pin_leased` for that index is 0. `pin_set_period`, `pin_set_pulse`, and `pin_restart` return `Unleased`. The log gains no edge for it.
- `pulse_width_is_inside_the_period`. The period is 20000 µs and the stored width is 1500. A pulse of 0, a pulse of 20000, and a pulse of 20001 each return `Conflict`. The stored width stays 1500. The following frame is still 1500 µs wide. A pulse before any period returns `NotReady`. `pin_restart` before the pulse returns `NotReady`. A store of 15000 µs returns 0. `pin_set_period(0, 5000)` then returns `Conflict`. The period stays 20000 and the pulse stays 15000. A store of 5000 µs returns 0 and keeps the origin. `pin_set_period(0, 5000)` returns `Conflict` because that period equals the pulse. The period stays 20000 and the pulse stays 5000.
- `pulse_update_keeps_the_cadence`. The period is 20000 µs and the first pulse is 1500 µs, both stored at time 0, so the origin is 0. The image then stores a new pulse every 10 ms through 90 ms: 2000 µs at 10000, 1000 µs at 30000, and further widths at 50000, 70000, and 90000. The log has high edges at 20000, 40000, 60000, 80000, and 100000 µs. The low edge after 20000 µs is 2000 µs wide. The low edge after 40000 µs is 1000 µs wide. Each low edge uses the pulse published before that high.
- `restart_begins_at_the_call`. The frame is running with period 20000 µs, pulse 1500 µs, and timer origin 0, so the next high is at 20000 µs. At 10000 µs, `pin_restart(0)` returns 0. The period stays 20000 and the pulse stays 1500. The high that was due at 20000 µs is absent. The next high is at 30000 µs, and its low edge is 1500 µs later. `pin_restart` on a gpio index returns `Mode`, and the timer origin stays.
- `restart_moves_the_sibling`. Image A holds `tim4.ch4` with pulse 1500 µs. Image B holds `tim4.ch3` with pulse 800 µs. The period is 20000 µs and the origin is 0. At 10000 µs, A calls `pin_restart`. The call returns 0. The high at 20000 µs is absent on both pins. Both next highs are at 30000 µs. `tim4.ch4` stays high for 1500 µs and `tim4.ch3` stays high for 800 µs. B is not polled and it is not appended.
- `shared_timer_refuses_a_retune`. `tim4.ch4` stores 20000 µs. That image owns the period. `tim4.ch3` is leased by another image. `pin_period` on `tim4.ch3` reads 20000. `pin_period` with a null `out` returns `-1`. `pin_set_period` of 20000 µs on `tim4.ch3` returns `Conflict`. `pin_set_period` of 5000 µs on `tim4.ch3` returns `Conflict`. The owner, the period, and the origin stay. A store of 5000 µs on `tim4.ch4` while `tim4.ch3` is leased and the timer has no period returns 0, and that image is the owner. A store of 5000 µs while the sibling lease is `gpio` returns 0.
- `owner_replaces_the_period`. The owner holds `tim4.ch4` at 20000 µs with pulse 1500 µs. `tim4.ch3` has pulse 800 µs. The origin is 0. At 10000 µs the owner stores 5000 µs. The call returns 0. The period is 5000. Both pulses stay. The origin is 10000. Both next highs are at 15000. `tim4.ch4` stays high for 1500 µs and `tim4.ch3` stays high for 800 µs. The other run stores pulse 6000 µs on `tim4.ch3` while the period is 20000. The owner's store of 5000 µs then returns `Conflict`. The period stays 20000 and the origin stays 0.
- `shared_timer_shares_the_phase`. `tim4.ch4` stores period 20000 µs and pulse 1500 µs at time 0. The timer origin is 0. At 7000 µs, `tim4.ch3` reads 20000 µs and stores pulse 800 µs. Both channels' highs land at 20000, 40000, and 60000. `tim4.ch4` stays high for 1500 µs. `tim4.ch3` stays high for 800 µs. The origin stays 0.
- `last_pwm_release_untunes_the_timer`. The owner holds `tim4.ch4` at 20000 µs. `tim4.ch3` has a pulse. `pin_remove` on `tim4.ch3` leaves the owner and the period. `pin_remove` on `tim4.ch4` clears the period and the owner. A store of 5000 µs on `tim4.ch3` returns 0, and that image is the owner.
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

**Adds.** The frame and gpio samples work with `schedule` and with stacked calls. 5.6 already shows that the frame does not poll the image, and 5.5 already shows that a sample appends a parked image once. This substep adds the cases where the image also has a `schedule` deadline armed, is the waiter of a stacked call, or is already in its level queue, as in [GPIO](../architecture/board.md#gpio) and [`notify`](../architecture/process.md#notify).

**How it is tested.** One cdylib, the step 2 sleep path under the name `schedule`. The test reads the queue and the log at 20 ms and at 100 ms. One run is the gimbal waiter: the camera has pushed it, it listens on `tim4.ch4`, and it awaits `schedule` at 100 ms. One run finds that image already in its level queue.

### Gates

- `schedule_does_not_move_the_pin`. The image awaits `schedule` and also holds a running pwm lease. A frame elapses while it is parked. The pin log gains edges. The image is not the next poll until its schedule deadline.
- `sample_skips_a_second_wake`. The camera has pushed the driver. `on_input(tim4.ch4, PIN_LOW)` stores `PIN_LOW`. The driver is not appended. The next poll is the stacked driver poll, and the camera resumes after it. The 100 ms deadline stays armed. When the driver is already in its level queue, the sample stores the level, that queue keeps one entry, and the deadline stays armed.

## Substep 5.8. Release

[Status](#status).

**Adds.** Kill and uninstall follow [Release](../architecture/board.md#release). A second image that was unleased stays unleased. The kernel gains `uninstall(id)` and `replace(old, image)`. `replace` installs a new image under the old image's id. It stands in for the step 6 slot commit. With no map, the slot replace in [Release](../architecture/board.md#release) keeps its rows in memory.

**How it is tested.** The frame cdylib and a second image whose `pwm` entry has no row. One run kills the holder and reads the other image's flag and the rows. One run kills after the high edge and before the low edge. One run uninstalls the holder and installs the same image again. One run replaces the holder with an image whose first `poll` fails, and one with an image whose first `poll` succeeds. The test reads the log, the idle level, the rows, the queue, and the poll count. The kill run also reads both grants.

`Loader::set_prerelease_hook` is compiled only under `cfg(test)`. Kill and uninstall call that hook after the kill has started and before the pin service releases the rows. The notify run calls `on_input` from the hook.

### Gates

- `kill_frees_the_pin`. The holder of `tim1.ch1` is killed. That row is gone. The channel is idle. The other image's `pwm` entry stays unleased. The dying image is not polled. `Drop` does not run. The other image's grant is unchanged.
- `kill_mid_pulse_drives_idle`. The high edge is in the log and the low edge is not yet due. Kill runs the service, then reclaims the grant. The log gains the idle edge. Further clock advances add no edges on that pin. The dying image is not polled.
- `uninstall_forgets_the_pin_list`. The holder of `tim1.ch1` runs a frame. `uninstall` of it returns. The log gains the idle record before that call returns, and no further edge on that pin. The row is gone and the pin is free. The image is not polled and `Drop` does not run. Installing the same cdylib again gives a new id whose every index is unleased. No row names the old id.
- `kill_does_not_notify_the_dying_image`. Image A listens on `tim3.ch1` and is parked. Image B listens on `tim4.ch4` and is parked. A is killed. In the prerelease hook, `on_input(tim3.ch1, PIN_LOW)` appends nothing, and `on_input(tim4.ch4, PIN_LOW)` appends B once. After the kill, A is not polled and B is the next poll. `pin_level` in B's poll returns `PIN_LOW`.
- `replace_keeps_the_rows_in_memory`. Image A holds `tim1.ch1` at index 0 with period 20000 µs and pulse 1500 µs, and `tim4.ch4` at index 1 as `gpio` output high. `replace(A, C)` releases both pins before C is polled. The log gains `Idle` for `tim1.ch1` and `tim4.ch4`. Both rows still name A, the period, and the output direction. C's indices are unleased. In the run where C's first `poll` fails, A is restored, both rows are leased to A, `tim4.ch4` is driven to its catalog idle, and `tim1.ch1` waits for a pulse with no frame. In the run where C's first `poll` succeeds, both rows are gone, both pins are free, and the log gains no record.

## Substep 5.8a. Capture

[Status](#status). Starts when substeps 5.6 and 5.8 are green. It needs the frame's publish from 5.6 and the kill release from 5.8. Substeps 5.9–5.12 do not wait for it, except the gates there marked as waiting for 5.8a.

**Adds.** A leased pdm data pin follows [PDM](../architecture/board.md#pdm) and [Window](../architecture/board.md#window). `pin_capture` and `pin_sample` are appended after `pin_restart`. `ABI_VERSION` stays 4. `pin_sample` writes a `PinSpan`. `arm_pdm` starts the clock. `on_pdm` appends one sample to that pin's window. Substep 5.16 waits for this substep.

**How it is tested.** One cdylib lists two `pdm` entries. One is built at `ABI_VERSION` with `pin_count` 0. The test links the H723 table, attaches `mic.d1` and `mic.d2`, and reads the log, the samples, and the rows. One run calls `on_pdm` while the image is parked. One run kills the holder. Fixtures built against this crate follow `ABI_VERSION`, so the earlier suites stay green.

### Gates

- `empty_list_fills_the_capture_entries`. `pin_count` is 0. All eleven pin pointers are filled, including `pin_period`, `pin_restart`, `pin_capture`, and `pin_sample`. Their wrappers return `Unavailable`. The image is polled.
- `capture_starts_the_clock`. `reassign(mic.d1, A, 0, PIN_PDM)` returns 0. `pin_capture(0)` returns 0. The log gains a `PdmRun` for `mic.clk` and `mic.d1` before the call returns. The row stores armed. A second `pin_capture(0)` returns 0. The row stays armed and the log gains no record. `pin_capture` on a `pwm` index returns `Mode`. The log gains no record for that pin. `on_pdm` for a pin that is not armed is dropped. `pin_set_level`, `pin_listen`, `pin_set_period`, `pin_set_pulse`, and `pin_restart` on the pdm index each return `Mode`.
- `sample_stores_the_pair`. The image calls `pin_capture(0)` and parks. `on_pdm(mic.d1, 1, 1000)` and `on_pdm(mic.d1, 1, 1001)` both stay in slot 0. `on_pdm(mic.d1, 2, 2000)` stays in slot 1. `pin_sample(0, 0)` returns a span of 1000 then 1001 with `seq` 0. `pin_sample(0, 1)` returns 2000. A slot past `mics` returns `Unavailable`. `pin_sample` with a null `out` returns `-1`, and the reader's cursor stays. Before the first sample for a slot, `pin_sample` returns `None`. The image is appended once. A second sample before that poll does not append the image again.
- `unread_sample_leaves_the_window`. `mic.d1` has `window_us` 20000. `on_pdm(mic.d1, 1, 1000)` at time 0 and `on_pdm(mic.d1, 1, 1001)` at time 10000. The reader does not call `pin_sample` until time 20000. The span is 1001 and `seq` is 1. 1000 is absent. A later `pin_sample` does not return 1000.
- `second_reader_keeps_its_cursor`. A is capturing. `reassign(mic.d1, B, 0, PIN_PDM)` returns 0. A stays leased. `on_pdm` stores 1000. A's `pin_sample` returns it, and B's `pin_sample` returns it. A's second call returns `None`. B's cursor is unchanged by A's read. B's `pin_capture` returns 0 and the log gains no record. `pin_remove` on A leaves `mic.clk` running. `pin_remove` on B records `mic.clk` idle.
- `clock_pin_is_not_attached`. Index 0 is a `pdm` entry. `reassign(mic.clk, A, 0, PIN_PDM)` returns `Mode`. No row is written. The clock stays idle.
- `sai4_and_dfsdm_are_not_armed_from_sai1`. `reassign(mic.d4, A, 0, PIN_PDM)` returns 0. `pin_capture(0)` returns `Unavailable`. The row stays unarmed and the log gains no `PdmRun`. The same call on `mic.d5` returns `Unavailable`. `pin_capture` on `mic.d1` still returns 0 and the log gains a `PdmRun` for `mic.clk` and `mic.d1`.
- `last_release_stops_the_clock`. `mic.d1` and `mic.d2` are both capturing, so `mic.clk` is running. `pin_remove` on one index stops that data pin and leaves the clock running. `pin_remove` on the other stops the clock. The log records `mic.clk` idle before that call returns. A second image with an unleased `pdm` entry stays unleased.
- `kill_stops_the_clock`. The holder of `mic.d1` is killed while capture is armed and it is the only armed data pin. The row is gone. The log records `mic.clk` idle. The dying image is not polled.

## Substep 5.8b. Docs

[Status](#status). Starts when substep 5.8a is green, which means 5.1–5.8 are green too. It does not wait for main-plan [step 8](../implementation-plan.md#step-8-storage). Substeps 5.9–5.12 do not wait for this substep.

**Adds.** A check that the other pin pages quote [board management](../architecture/board.md) and do not describe a second attach rule. The finished signature is eleven pin entries. A call the vtable has is named with the arguments in the [signature](../architecture/board.md#signature). A call the vtable does not have yet is absent from those pages, and they point at the signature for the finished list. A rule a test contradicted is rewritten on the board page, and those pages follow it.

The pages are [architecture](../architecture.md#board-descriptor-and-the-pin-service), [pin assignment](../app-lifecycle.md#pin-assignment), the pin calls in [gimbal and zoom](../app-design-example.md), the step 5 section of the [main plan](../implementation-plan.md#step-5-board), [platform API](../architecture/platform-api.md), and the pin paragraph of [storage](../architecture/storage.md).

**How it is tested.** `cargo test` in `bereg-abi`. `docs_name_the_landed_calls` parses the `rust` code blocks of the board page with `syn` and compares entry names and argument types with the `Vtable` struct. `docs_omit_a_call_the_code_lacks` fails on `pin_alloc`, a role argument, or an image read of the config row in the listed pages. `docs_quote_the_board_page` checks the links under `docs/`. No new cdylib. The tests for 5.1–5.8 and 5.8a stay green.

### Gates

- `docs_quote_the_board_page`. Those pages point at the board page for the calls, the row, and attach. They do not say that install binds a free pin, and they do not say that a release fills a waiter. Every relative link under `docs/` resolves.
- `docs_name_the_landed_calls`. The board page's `rust` blocks list the pin entries in `Vtable` order, with the same argument types. The page lists eleven. An entry the struct does not have yet is a suffix of that list. When the struct has eleven pin entries the lists are the same length. An example there passes an index. It does not pass a catalog id.
- `docs_omit_a_call_the_code_lacks`. Those pages do not name `pin_alloc`, a role as a vtable argument, or an image read of the config row, unless that call is present in `bereg-abi`.

## Substep 5.9. Store

[Status](#status). Starts when substep 5.8 and main-plan [step 8](../implementation-plan.md#step-8-storage) are green.

**Adds.** `reassign`, a changed setting, and kill put and delete the [row](../architecture/board.md#row). The map holds the mapping and the settings. A signal stays in memory. The owner is the kernel. A slot replace idles the pins and leaves the rows, as in [Release](../architecture/board.md#release).

**How it is tested.** The byte array and the map from main-plan step 8. The test reads the map after an attach, after a period store, after a pulse store, after a level store, after a `reassign` move, and after a kill. One run fails the put before the new record is durable. One run fails the delete inside a kill. One run deletes the occupant and then fails the put. One image calls get on the pin key.

### Gates

- `attach_puts_the_row`. `reassign` binds `tim1.ch1` at index 0. The map value names that image, that index, and `pwm`, with empty IO. The image's get of the key returns missing. The image still holds fewer than 4 of its own keys, and a fifth image key is still the one the cap refuses.
- `io_put_follows_the_store`. The image stores 20000 µs and 1500 µs on that index. The map value holds the period and does not hold the pulse. A refused period leaves the previous period. A second store of 20000 µs puts nothing.
- `pulse_store_puts_nothing`. The period is already in the map. 100 pulse stores change the map's write count by 0. The memory row holds the latest pulse.
- `level_store_puts_nothing`. The first `pin_set_level` puts the output direction and does not put the level. 100 later level stores change the map's write count by 0. The memory row holds the latest level.
- `move_puts_the_new_row`. `reassign` moves `tim1.ch1` to another image and index. The map value names the new image and the new index, with empty IO. The donor's index is absent.
- `kill_deletes_the_row`. Kill idles that image's pins, then removes its pin keys. A get by the kernel owner returns missing. A neighbor's pin key stays.
- `failed_delete_still_idles`. The delete inside a kill fails. The log has the idle record. The pin has no further edges. After reopen the row is gone.
- `failed_put_keeps_the_row`. The put of a new binding fails before the record is durable. No other pin holds that index. The in-memory row is the previous binding. The log gains no idle edge, and no other image gains a row.
- `reassign_fails_between_keys`. Index 0 is `tim4.ch4`. `reassign(tim1.ch1, A, 0, PIN_PWM)` deletes that occupant, then the put fails. The call returns `Unavailable`. Index 0 is unleased. `tim4.ch4` and `tim1.ch1` are idle. Neither pin has a row.
- `pdm_put_stores_armed`. This gate also waits for substep 5.8a. `pin_capture` on `mic.d1` puts armed and the reader. 100 samples change the map's write count by 0. `pin_remove` of the last reader deletes that key.

## Substep 5.10. Load

[Status](#status). Starts when substep 5.9 is green.

**Adds.** Opening the map applies rows as the image is installed, as in [Row](../architecture/board.md#row). A stored period does not arm a frame. The pulse is empty until a new store.

**How it is tested.** The array from main-plan step 8, closed and reopened in a new process. The same image id is installed. The test reads `pin_leased`, the rows, and the edge log before any new pulse store.

### Gates

- `load_restores_the_binding_and_the_io`. The map has `tim1.ch1` at index 0 with period 20000 µs and no pulse, and `tim4.ch4` at index 1 with the same settings. After that image is installed, both `pin_leased` results are 1. The rows name the same pins. Advancing the clock by 20 ms, with no new store, logs no frame. A pulse store of 1500 µs then logs one frame, one period after that store.
- `load_restores_gpio_direction`. The map has gpio output on the bound pin and no level. After install, and before the image is polled, the log has driven that pin to its catalog idle. `pin_set_level` of `PIN_HIGH` then drives it high and puts nothing.
- `load_restarts_the_pdm_clock`. This gate also waits for substep 5.8a. The map has `mic.d1` at index 0 armed. After install, and before the image is polled, the log records `mic.clk` running. `pin_sample` returns `None`.
- `replace_keeps_the_rows`. The map has `tim1.ch1` for image A at index 0 with period 20000 µs and no pulse. A slot replace idles the pin. The map value still names A and that period. The new image's index is unleased. Closing and reopening before that image's first `poll` succeeds installs A, and the row is leased with that period. A failed first `poll` drives that setting again and logs no frame. A successful first `poll` deletes the row.

## Substep 5.11. Holes

[Status](#status). Starts when substep 5.10 is green.

**Adds.** Load keeps stored indexes and leaves the rest unleased. A pin with no row stays free. Locks the hole rule in [Row](../architecture/board.md#row).

**How it is tested.** The map is prepared with one row. The image lists two `pwm` entries. The test reads both flags and the rows after install. A second free pin is never named.

### Gates

- `load_leaves_holes_empty`. The map has `tim4.ch4` at index 1. The image lists two `pwm` entries. After install, index 1 stays `tim4.ch4`. Index 0 stays unleased. `tim1.ch1` has no row.

## Substep 5.12. Reject

[Status](#status). Starts when substep 5.11 is green.

**Adds.** Load drops a row it cannot apply, as in [Row](../architecture/board.md#row). The pin is then free. A row that applies is kept.

**How it is tested.** The map is prepared with bad rows and one good row. The test reads the keys after the open and before any install, installs the image the good row names, reads the rows after that install, and reads them again after the slot scan.

### Gates

- `open_drops_a_bad_key`. The map has a value on `tim3.ch1` that does not decode. It has `tim1.ch1` and `tim4.ch4`, both naming image A at index 0. After the open and before any install, the `tim3.ch1` key is gone. `tim4.ch4` comes later in catalog order, so its key is gone and `tim1.ch1` stays. After A is installed, index 0 is `tim1.ch1`, and `tim3.ch1` and `tim4.ch4` have no row.
- `load_drops_a_row_that_cannot_apply`. One row names a pin that is not in the catalog. One names a reserved pin. One names an image id that is not installed. One names an index past `pin_count`. One names a mode that is clear in that index's mask. One names a 5000 µs period on `tim4.ch3` after `tim4.ch4` was restored at 20000 µs, so it would retune a timer already restored from an earlier pin. Each of those is absent after the apply point for that check, and the pin is free when it exists. A row that also carries a pulse keeps the period and discards the pulse, and no frame is armed. A good row for `tim4.ch4` at index 0 stays, and `pin_leased` for that index is 1.

## Substep 5.13. Device file

[Status](#status). Starts when substep 5.12 is green. It does not wait for 5.8a.

**Adds.** `bereg-sim-mg996` and `bereg-sim-mic` read a device file, as in [peripheral simulations](../architecture/peripheral-simulations.md). A row names the device and the catalog pins. An unknown pin, a second device on the same pin, and a row that names `mic.d4` or `mic.d5` are refused. No pulse is read and no clip is played. The kernel image does not link either crate.

**How it is tested.** The host table and the H723 table. One file names an MG996 on `tim1.ch1` and a microphone on `mic.clk` and `mic.d1`. One file names a pin that is not in the table. One file names two devices on `tim1.ch1`. One file names `mic.d4`.

### Gates

- `device_file_attaches_the_named_pins`. The file names `mg996` on `tim1.ch1` and `pdm-mic` on `mic.clk` and `mic.d1`. Both rows attach. The servo crate sees `tim1.ch1`. The mic crate sees `mic.d1` and `mic.clk`.
- `unknown_pin_is_refused`. A row names `tim9.ch1`. That row is not attached. A valid row in the same file stays attached.
- `second_device_on_a_pin_is_refused`. Two rows name `tim1.ch1`. The second is not attached. The first stays.
- `sai4_device_is_refused`. A row names `mic.d4` or `mic.d5`. That row is not attached.

## Substep 5.14. Servo

[Status](#status). Starts when substep 5.13 is green. Substeps 5.15–5.17 do not wait for it.

**Adds.** `bereg-sim-mg996` reads `Level` and `Idle` on its pin. A high and the idle one pulse later are one completed pulse. The angle is that width, mapped from 1000 µs at 0° to 2000 µs at 180°. A width of 1500 µs is 90°. A width outside that range stays at the nearer end. An idle pin reports that the servo is not holding.

**How it is tested.** The host table and the device file from 5.13. The image stores a period and a pulse on `tim1.ch1`. The test reads the angle after the frame and after `pin_remove`.

### Gates

- `servo_angle_follows_the_pulse`. The image stores period 20000 µs and pulse 1500 µs. After the high and the idle 1500 µs later, the crate reports 90°. A later pulse of 2000 µs reports 180°. A pulse of 500 µs reports 0°. After `pin_remove` the crate reports that the servo is not holding.

## Substep 5.15. Schedule

[Status](#status). Starts when substep 5.13 is green. It does not wait for 5.14.

**Adds.** `bereg-sim-mic` reads a clip file. Each clip names a WAV, the catalog microphone, and `start_us`. The clips are ordered by `start_us`. An unknown microphone, a missing file, and a file that is not 16-bit one-channel PCM are refused. The data pin is not driven.

**How it is tested.** One schedule names `tone.wav` at time 0 and `quiet.wav` at time 20000, both on microphone 1. One schedule names microphone 11. One names a file that is not in the test. One names a file that is not 16-bit PCM.

### Gates

- `schedule_orders_the_clips`. `tone.wav` at time 0 and `quiet.wav` at time 20000 are both on microphone 1. The crate lists `tone.wav` first and `quiet.wav` second.
- `bad_clip_is_refused`. Microphone 11, a missing file, and a file that is not 16-bit PCM each refuse that clip. A valid clip in the same file stays.

## Substep 5.16. Play

[Status](#status). Starts when substeps 5.15 and 5.8a are green.

**Adds.** The virtual microphone drives the data pin from the clip, one level per file sample, on that microphone's edge of the clock. The host port delivers `on_pdm` from those levels. The window stores them for `window_us`.

**How it is tested.** The H723 table, the device file, and the schedule from 5.15. The image calls `pin_capture` on `mic.d1`. The test advances the host clock and reads the delivered samples.

### Gates

- `clip_drives_the_data_pin`. `pin_capture` returns 0. The log gains a `PdmRun` for `mic.clk` and `mic.d1`. The first `on_pdm` for microphone 1 delivers the first sample of `tone.wav`. A time before `start_us` delivers no sample from that clip.
- `quiet_starts_at_its_time`. Before 20000 µs the delivered samples are from `tone.wav`. The sample at 20000 µs is the first sample of `quiet.wav`.

## Substep 5.17. Decode

[Status](#status). Starts when substep 5.16 is green.

**Adds.** `pin_sample` is the decode of the pin signals. The span matches the file samples still inside the pin's `window_us`. A sample that aged out is absent. A second image attached to the same data pin decodes its own cursor.

**How it is tested.** The same schedule as 5.16. One image reads the span before 20000 µs and after 20000 µs. A second image is attached to `mic.d1` and reads its own span.

### Gates

- `mic_schedule_decodes_the_file`. The span read before 20000 µs matches the samples of `tone.wav` still inside the window. The span read after 20000 µs starts at `quiet.wav`. A sample that aged out is absent from the span.
- `second_reader_decodes_its_own_cursor`. Image B is attached to `mic.d1`. A's `pin_sample` does not move B's cursor. B's span still contains the samples A already took, while those samples remain inside the window.
