# Board management

This page is the pin contract. It describes the finished contract. The [step 5 plan](../step5/plan.md) is the order, the fixtures, the gates, and which substep turns on which part of this page. A gate names a section below. Other pages link here.

`board.toml` is the descriptor for one PCB. The board crate compiles it into a static table linked into the kernel. The device does not parse the file at boot. Changing it is a new kernel image.

The host file is [host.board.toml](../step5/host.board.toml). The PCB files are [NUCLEO-H723ZG](../step5/stm32h723.board.toml) and [ESP32-DevKitC](../step5/esp32.board.toml).

## Catalog

The table lists each pin and the modes that pad can take. It does not name an image, a product role, or a binding.

| Mode | What the catalog says | Who may receive it |
|---|---|---|
| `pwm` | `timer` and `idle`. The periods live on that [timer](#timer). A PCB pin also has `pad`. An H723 pin has `af`. An ESP32 pin has `channel` and `speed`. `header` is present when the pin is on a header. | An image entry whose mode is `pwm`, after `reassign` names that entry |
| `gpio` | `idle`, on the same pad, when the pin lists `gpio` | An image entry whose mode is `gpio`, after `reassign` names that entry |
| `pdm` | `idle`, `function`, and `mics`. A clock pin has `role = "clock"`. A data pin names `clock`. | An image entry whose mode is `pdm`, after `reassign` names a data pin. The clock pin is started by [PDM](#pdm) and cannot be leased |
| `reserved` | The only mode on that pin. No timer and no idle | Nobody. The kernel keeps it |

A pin may list more than one leasable mode. A row binds it in one of those modes. `idle` is `low`, `high`, or `float` on every leasable pin. `float` is a high-impedance input. `reserved` is never combined with another mode, and that pin has no timer and no idle. The table type refuses that combination. It refuses a leasable pin that omits `idle`, a `pwm` pin that omits `timer`, a timer with no `periods_us`, a repeated timer id, and a pin whose `timer` is not declared. A `pdm` data pin names one `clock`. The table refuses a data pin that omits `clock` or names a pin that is not `role = "clock"`. A clock pin names no `clock`.

At boot, before any install, the port calls `drive_idle` for every catalog pin and every timer channel is disabled. Nothing is bound. The host log may already show that idle drive. A later check that the log is unchanged means no record after that baseline.

The table also lists the grant RAM pool and the cap on one grant.

On the host file the timers are `tim1`, `tim4`, and `tim3`. `tim1` and `tim4` allow 20000 µs and 5000 µs. `tim3` allows 20000 µs. The four pins are `tim1.ch1`, `tim4.ch4`, `tim4.ch3`, `tim3.ch1`, in that catalog order. Each lists `pwm` and `gpio` and names its timer. Idle is `low`. `tim4.ch4` and `tim4.ch3` name `tim4`, so a 5000 µs store on one of them while the other runs at 20000 µs is the case [Timer](#timer) refuses. The ESP32 file gives `ledc0` through `ledc3` each its own timer. `ledc.timer0` allows 20000 µs and 5000 µs. The other three allow 20000 µs. On the H723 file `ld1`, `ld2`, and `ld3` idle `low`. `b1`, `usb.dm`, `usb.dp`, and every `mic.*` pin idle `float`.

## Signature

`MIN_ABI` is 4 and `ABI_VERSION` is 4. The step 4 header stays in front. `pin_count` and `pins` follow `entry`. Appending a pin call does not raise `ABI_VERSION`. The number rises for a test that needs an older image to see a null new entry, or for a change that is not an appended entry.

```rust
pub const MIN_ABI: u16 = 4;
pub const ABI_VERSION: u16 = 4;
pub const PIN_PWM: u32 = 1;
pub const PIN_GPIO: u32 = 2;
pub const PIN_PDM: u32 = 4;
pub const PIN_LOW: u32 = 0;
pub const PIN_HIGH: u32 = 1;

#[repr(C)]
pub struct PinNeed {
    pub mode: u32, // mask of PIN_PWM, PIN_GPIO, PIN_PDM
}

#[repr(C)]
pub struct AppHeader {
    pub magic: u32,
    pub abi: u16,
    pub grant_bytes: u32,
    pub window_bytes: u32,
    pub entry: extern "C" fn(*mut AppCtx) -> PollStatus,
    pub pin_count: u16,
    pub pins: *const PinNeed, // inside this image
}
```

The vtable entries through `lend` stay in front, in this order: `alloc`, `free`, `sleep`, `abi_version`, `open`, `send`, `recv`, `close`, `lend`. The pin entries follow `lend`. Each one is `Option<extern "C" fn ...>`. The kernel fills every pin entry the image's `abi` includes, including when `pin_count` is 0. An entry introduced above that `abi` stays null. The image does not supply the pointers. A null pointer and `Unavailable` are the same result, so a null list would tell the image nothing. The range check refuses an index outside `0..pin_count`, which is every index when the count is 0.

```rust
pub pin_leased: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
pub pin_set_level: Option<extern "C" fn(*mut AppCtx, index: u32, level: u32) -> i32>,
pub pin_listen: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_level: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
pub pin_remove: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_set_period: Option<extern "C" fn(*mut AppCtx, index: u32, period_us: u32) -> i32>,
pub pin_set_pulse: Option<extern "C" fn(*mut AppCtx, index: u32, pulse_us: u32) -> i32>,
pub pin_restart: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_capture: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_sample: Option<extern "C" fn(*mut AppCtx, index: u32, slot: u32, out: *mut u32) -> i32>,
```

The index is `u32`, the same width as the other vtable scalars. `pin_count` is `u16`. An index greater than or equal to `pin_count` does not name an entry. `period_us` and `pulse_us` are both `u32`. An ABI call returns `0` or one of the codes below. `level` is `PIN_LOW` or `PIN_HIGH`.

| Code | `PinError` | Meaning |
|---|---|---|
| `-1` | `Unavailable` | Null entry, null `out`, or index outside the list |
| `-2` | `Unleased` | No row for that index |
| `-3` | `Mode` | The call does not apply to that entry's mode, or the level word is not a level |
| `-4` | `NotReady` | No sample yet, or no period stored before a pulse |
| `-5` | `Conflict` | Off the allowlist, a timer retune, or a pulse outside the period |

`bereg-api` wraps those pointers. A missing pointer is `PinError::Unavailable` and is not called. Any other negative code is the same error. `pin_level` and `pin_sample` return `Result<Option<u32>, PinError>`. ABI `NotReady` on those two calls is `Ok(None)`. A stored sample is `Some`. `pin_set_pulse` maps `NotReady` to the error.

```rust
fn pin_leased(index: u32) -> Result<bool, PinError>;
fn pin_set_level(index: u32, level: u32) -> Result<(), PinError>;
fn pin_listen(index: u32) -> Result<(), PinError>;
fn pin_level(index: u32) -> Result<Option<u32>, PinError>;
fn pin_remove(index: u32) -> Result<(), PinError>;
fn pin_set_period(index: u32, period_us: u32) -> Result<(), PinError>;
fn pin_set_pulse(index: u32, pulse_us: u32) -> Result<(), PinError>;
fn pin_restart(index: u32) -> Result<(), PinError>;
fn pin_capture(index: u32) -> Result<(), PinError>;
fn pin_sample(index: u32, slot: u32) -> Result<Option<u32>, PinError>;
```

The loader polls an image whose `abi` is in `MIN_ABI..=ABI_VERSION` and whose pin list is inside the image.

- An `abi` below `MIN_ABI` or above `ABI_VERSION` is not polled. A neighbor keeps the grant it had.
- The bytes of `pins[0..pin_count]` lie inside the image. A size calculation that overflows is not polled. `pin_count` 0 with a null `pins` is accepted.
- `pin_count` 0 still receives the pin pointers its `abi` includes. The image is polled. Every index call returns `Unavailable`.
- A mode word is a mask. A set bit means the entry accepts that mode. The bits are `PIN_PWM`, `PIN_GPIO`, and `PIN_PDM`. A word of 0, or a bit outside those three, is refused the same way as a `pins` pointer outside the image. The loader does not poll it, and it reserves no grant. A bitwise or of the known bits is accepted. The row binds one of those modes.

`pin_leased`, `pin_level`, and `pin_sample` write through `out`. A null `out`, or an index outside `0..pin_count`, returns `Unavailable` and writes nothing. The first failure of an index call is that check, then the lease, then the mode, then the call's own check. It returns its code and changes no row and no log record.

The vtable and `bereg-api` have no catalog id, no pad, no register, and no read of the config row. The test reads rows through a function on the pin service. That function is not a vtable entry.

## Entry

Install remembers the image's pin list and writes no row. Every index starts unleased. The image is polled anyway. Kill and uninstall forget the list.

An entry is one index. Its states:

| State | What is stored | What the pin does |
|---|---|---|
| Unleased | No row | Idle. Timer channel disabled |
| Leased, IO empty | The row, with no direction, level, period, or pulse | Idle, until the image programs it |
| GPIO output | Direction output, and `Low` or `High` | Driven to that level |
| GPIO input | Direction input | High-impedance input. One captured level may be held in memory |
| PWM, incomplete | A period, or a pulse, or neither | Idle. No frame |
| PWM, running | A period and a pulse | The frame in [PWM](#pwm) |
| PDM, idle | The row, capture not armed | The data pin is idle. Its clock runs only while another armed data pin uses it |
| PDM, capturing | Armed | The clock is running. Samples may be held in memory |

The image sees the lease through `pin_leased`. It does not see which catalog pin is bound.

## Attach

`reassign(pin, image, index, mode) -> Result<(), PinError>` is a function on the pin service. It is the only way a row is created. It is not a vtable entry. The step 5 tests call it. The step 6 management client calls the same function.

`pin` is a catalog id. `image` is the installed image id. From step 6 that id is the slot. `index` is the `u32` into that image's pin list. `mode` is one of `PIN_PWM`, `PIN_GPIO`, or `PIN_PDM`. The row stores that mode. An index outside `0..pin_count` is `Unavailable`.

| Condition | Result |
|---|---|
| The pin is not in the catalog, the image is not installed, or the index is outside its list | `Unavailable`. Rows stay |
| The pin is `reserved`, it is a clock, `mode` is not one bit, that bit is clear in the entry's mask, or the pin does not list `mode` | `Mode`. Rows stay |
| This pin is already bound to this image, this index, and this mode | `Ok`. The row, the IO, and the log stay |
| Otherwise | `Ok`. The pin is bound to that index in `mode` |

The successful bind idles the pin that already occupied this index, when that pin is a different one, and deletes its key. A failed delete leaves that key. That pin stays idle, the new row is not put, and the call returns `Unavailable`. A delete that succeeds is followed by the put of the new row. A put that then fails returns `Unavailable`. The index is unleased. Both pins are idle. Neither pin has a row. A put that succeeds binds the new row with empty IO and releases the previous holder of this pin, when it had one. The pin is idle until the image programs it. Neither freed pin is attached to any other entry. Binding a pin that was already idle adds no log record.

Install of a second image does not take a pin, including a pin nobody holds.

## GPIO

`pin_set_level` takes a leased `gpio` index and `PIN_LOW` or `PIN_HIGH`. It selects output, disarms listen, discards a captured level, stores the level in the row, and calls `drive_level(pin, level, time)` before it returns.

`pin_listen` takes a leased `gpio` index. It selects input, stores that direction, calls `set_input(pin, time)`, and discards a driven level. `drive_idle` is not an input. The port delivers a later sample with `on_input(pin, level)`. The service stores that one level for the index, overwriting any previous sample. The captured sample is memory. It is not part of the stored IO.

`drive_level(pin, level, time)`, `drive_idle(pin, time)`, `set_input(pin, time)`, and `arm_frame(pin, period, pulse, origin)` are the service-to-port calls, next to `on_input(pin, level)`. `drive_level` takes the catalog pin, the level, and the time. `drive_idle` takes the pin and the time and drives that pin's catalog idle. `set_input` takes the pin and the time and releases it to an input. `arm_frame` takes the pin, the period, the pulse, and the timer origin. These are port operations. They are not vtable entries.

A sample stores the level. The handler appends the image at its level when that image is parked, absent from the level queue, and not the waiter of a stacked call. A sample that arrives while the image is in the level queue, is that waiter, is on the CPU, or is already appended stores the level and leaves the existing wake. The stacked poll stays next, and the caller resumes on the time left. The `schedule` deadline stays armed. After the image has been polled, a later sample may append it again. The append does not finish `schedule` or `sleep`. The handler does not poll the image.

`pin_level` writes the captured level. It returns `Unavailable` when the index is outside the list or `out` is null, `Unleased` when the index has no row, and `Mode` when the entry is not `gpio` or the direction is output. No sample since listen is ABI `NotReady`, and the wrapper returns `Ok(None)`. Each of those leaves `out` unchanged.

`pin_set_level` leaves the log unchanged for `Unavailable`, `Unleased`, and `Mode`. `Mode` covers a mode other than `gpio` and any level that is not a level.

## PWM

`pin_set_period`, `pin_set_pulse`, and `pin_restart` take a leased `pwm` index. A gpio entry and a pdm entry return `Mode`. An unleased index returns `Unleased`. An index outside the list returns `Unavailable`. The stored period and pulse stay. The log gains no edge.

A period off that timer's `periods_us` returns `Conflict`. `pin_set_period` returns `Conflict` when a pulse is stored and `period_us <= pulse_us`. The stored period, the stored pulse, and the origin stay. The image lowers the pulse first. `pin_set_pulse` returns `NotReady` until a period is stored, and `Conflict` when `pulse_us` is 0 or `pulse_us >= period_us`. The two edges stay distinct. `pin_restart` returns `NotReady` until both a period and a pulse are stored.

The origin belongs to the timer. The row keeps the pulse, and the period it shares with the other channels on that timer. The first store that completes both numbers on a timer with no origin sets the timer origin to the time of that call. A high is at `origin + n * period` for `n >= 1`. A channel's first high is the earliest of those times after its completing call. The low edge is at `high + pulse` for that channel's own pulse. The next high is one period after the previous high. The low edge is `drive_idle`. On the host pins idle is `low`, so the pulse is active-high.

A channel that completes both numbers while the timer already has an origin uses that origin. Its first high is the timer's next high. It is not one period after its own call. [Timer](#timer) is the shared case.

A later `pin_set_pulse` keeps the timer origin and the time of the next high. The new width is the one the next high uses. A low edge that a handler has already copied keeps the pulse published before that high. A `pin_set_period` of the value already stored returns `0`. The timer origin, the pulse, and the armed edge stay. A `pin_set_period` of a different allowed period, with the stored pulse still below that period, sets the timer origin to the time of that call when this channel is the one running on that timer. The next high is one new period after the call. The stored pulse stays.

`pin_restart` sets the timer origin to the time of the call when this channel is the one running on that timer. The stored period and the stored pulse stay. The next high is one period after the call. The edge armed before the call is dropped as part of that publish. A changed period or a `pin_restart` while another channel on that timer has a pulse is not specified.

A refused call leaves the timer origin and the published edge. A cadence start, a changed period, and `pin_restart` each publish the new cadence and call `arm_frame(pin, period, pulse, origin)`. A pulse-only store publishes the new width and leaves the armed high time.

The handler copies the published row at entry and emits from that copy. The high edge is `drive_level`. The low edge is `drive_idle`. It does not call `app_poll` and it does not append the image. On a publish that moves the armed edge, a copy taken before it logs the previous pulse, and a copy taken after it logs no edge at that time. `schedule` is a different deadline and belongs to [process management](process.md).

```mermaid
sequenceDiagram
  participant I as Image
  participant S as Pin service
  participant H as Timer handler
  participant L as Edge log

  I->>S: pin_set_period index 0, 20000
  I->>S: pin_set_pulse index 0, 1500
  Note over S: origin 0, next high 20000
  I->>S: pin_set_pulse index 0, 2000, at 10000
  Note over S: origin stays 0, next high stays 20000
  H->>L: drive_level high at 20000, drive_idle 2000 µs later
  Note over I: poll count stays 0
  I->>S: pin_restart index 0, at 30000
  Note over S: origin 30000, period 20000, pulse 2000
  H->>L: drive_level high at 50000
```

Both stores are required before any edge. The origin is not in the row. After a reboot it is not restored. [Row](#row) says how a restored period and pulse pick a new timer origin.

## Timer

Two bound pwm pins that share a `timer` share one counter, one period, and one origin. Each row keeps its own pulse. The timer is tuned when at least one pwm lease on it has a stored period. A period store is refused when another such lease exists and its stored period differs. The refused call leaves both stored periods. A gpio lease on a pin of that timer does not tune it and does not block a store. When the last stored pwm period on that timer is released, the next store may tune it.

The first channel to complete a period and a pulse sets the timer origin. A channel that starts later uses that origin. `arm_frame` programs that channel from the timer origin. The value the handler copies carries that timer origin.

`tim4.ch4` stores 20000 µs and a pulse of 1500 µs at time 0, so the origin is 0. At 7000 µs, `tim4.ch3` stores 20000 µs and a pulse of 800 µs. Both highs land at 20000, 40000, and 60000. `tim4.ch4` stays high for 1500 µs. `tim4.ch3` stays high for 800 µs.

`pin_restart` and a changed period set the timer origin when that channel is the one running. Either call, while a sibling channel has a pulse, is not specified. That is open before substep 5.6 writes the frame.

The host log records edges on the catalog pin. The frame uses the timer's one period. `tim4.ch3` and `tim4.ch4` share `tim4` on the host file. The ESP32 file's four channels do not share a timer, so this refusal does not fire there.

```toml
[[timer]]
id = "tim4"
periods_us = [20000, 5000]
```

A channel pin names that id. It does not carry `periods_us`.

## Software timer

The software timer is a timeline of pin changes. It is a different API from the channel timer above. A pwm frame uses the channel timer. `schedule_edge` on a pin resets that pin's hardware pulse.

`schedule_edge(pin, level, time)` records one change: the catalog pin, `PIN_LOW` or `PIN_HIGH`, and the time. The service clears that pin's stored pulse and disarms its channel, then arms one interrupt at the earliest time still on the timeline. The period stays. A sibling channel keeps its pulse, and the timer origin stays while a channel on that timer still has a pulse. When no channel on that timer still has a pulse, the origin is clear. A level that is not a level returns `-1` and changes nothing.

The interrupt calls `apply_edges(now)`. That program drives every change whose time has arrived, in time order, with `drive_level(pin, level, time)`. It then arms the interrupt at the next remaining time. It does not call `app_poll` and it does not append an image. A change that was due is removed.

Release of a pin drops that pin's changes and rearms the next time. `arm_frame` on a pin drops that pin's changes before it programs the channel. A later pulse store on the pin takes that path. The channel joins the timer origin when one is set, and that store sets the origin when it is clear. `schedule_edge` and `apply_edges` are port operations. They are not vtable entries.

## PDM

A data pin is a `pdm` pin that names `clock`. On the H723 table that clock is `mic.clk`, which has `role = "clock"`, and the data pins are `mic.d1` through `mic.d5`. Each data pin lists one pair in `mics`. `reassign` of a clock pin returns `Mode` and writes no row. A clock pin has no index, so `pin_capture` has no clock case.

`pin_capture` takes a leased data index. It stores armed. The port runs `arm_pdm` on that data pin, which starts the clock when it is stopped and arms the data pin. The host log records the clock running and the data pin armed, with the time, before the call returns. A clock that is already running stays running, and that call's log record names the data pin.

`pin_capture` returns `Unleased` for an unleased index, `Unavailable` for an index outside the list, and `Mode` for a mode other than `pdm`. The log stays.

`on_pdm(pin, mic, sample)` delivers one sample for a catalog mic on an armed data pin. The service stores it at the slot whose entry in that pin's `mics` is that mic. Slot 0 is the first entry. The sample is memory. It is not part of the stored IO.

A pdm sample follows the append rule in [GPIO](#gpio). The stored value is the sample.

`pin_sample` writes the stored sample for that slot. A slot past `mics`, an index outside the list, and a null `out` are `Unavailable`. An unleased index is `Unleased`. A mode other than `pdm`, and capture that is not armed, are `Mode`. No sample for that slot since capture was armed is ABI `NotReady`, and the wrapper returns `Ok(None)`. Each of those leaves `out` unchanged.

`pin_set_level`, `pin_listen`, `pin_level`, `pin_set_period`, `pin_set_pulse`, and `pin_restart` return `Mode` on a pdm index.

`pin_remove` and the rest of [Release](#release) stop that data pin. The clock stops when no armed data pin still uses it. The log records the clock idle before the call returns when the clock stops.

## Release

`pin_remove`, the detach inside `reassign`, kill, and uninstall idle the pin first, then delete the key. The pin is idle, and the published value has no armed edge, before the delete. A handler that already copied the holder's row logs that pulse, and `drive_idle` follows it. A handler that copies the new value logs no further edge. No other image receives the pin.

`pin_remove` does this for one index. A successful delete returns `Ok`. The index is unleased and the pin stays free. A failed delete returns `Unavailable`. The pin stays idle and gains no further edges, and the key remains. The descriptor stays. An unleased index returns `Unleased`. An index outside the list returns `Unavailable`. Either of those two changes nothing.

Kill and uninstall idle every pin of that image first, then delete the keys one by one. A failed delete leaves that key. The image is not installed, so the next open deletes the key and the pin is free. They then forget the descriptor, and the grant is reclaimed. The image is not polled to do this. `Drop` does not run. A neighbor's rows and grant stay. The handler does not append an image whose kill has started.

A slot replace idles that slot's pins before the new image is polled and leaves the rows in place. The rows still name the previous image and its IO. The new image starts unleased. A reset before the new image's first `poll` succeeds loads those rows with the previous image and drives that IO. If the first `poll` fails, the previous image is restored and that stored IO is driven again. If the first `poll` succeeds, the rows are deleted. Management attaches the new image's pins with `reassign`.

## Row

A row is one catalog pin. The key is that pin id. The value is the image id, the index, the mode, and the IO:

| Mode | IO in the value |
|---|---|
| `gpio` output | The direction and the level |
| `gpio` input | The direction. The captured sample stays in memory and is absent after load |
| `pwm` | The period and the pulse, each present only after a successful store |
| `pdm` | Armed, or empty. The samples stay in memory and are absent after load |

Empty IO is a leased pin at idle.

The owner is the kernel. An image's get of the key returns missing. The image's 4-key cap is not charged. Deleting an image's own keys does not delete these rows. The pin service deletes them on release. The value is put and deleted in the [storage map](storage.md).

A successful `pin_set_level`, `pin_listen`, `pin_set_period`, `pin_set_pulse`, or `pin_capture` updates the IO in that value. `pin_restart` publishes the new timer origin and leaves the stored period and pulse. `schedule_edge` clears that pin's pulse. A refused call leaves the value.

The published value is the image id, the index, the mode, the IO, the timer origin, and the armed edge with its time. The origin is the timer's. It is not stored in the row. The service builds the next value in private.

A bind and an IO store put the key first. After that put is durable, the service replaces the published value in one step, with the timer interrupt held off across that replacement, and applies the electrical change from that value in the same step. A failed put leaves the published row, the map, and the log as they were.

A release idles the pin first, then deletes the key. A failed delete leaves the key. The pin is already idle and gains no further edges.

The handler copies the published value at entry and emits from the copy. A copy taken before the replacement finishes the previous edge. A copy taken after it follows the new value.

Opening the map checks keys before any install. A pin that is not in the catalog, a `reserved` pin, a value that does not decode, and a second value that names an image id and index already named by an earlier catalog pin are deleted. The pin is free when it exists.

When an image is installed, each remaining row for that image id is applied before any poll. The index is in range and the stored mode is one bit set in that `PinNeed`. A pwm period is on that timer's list, a stored pulse is below that period, and the period does not retune a timer already tuned by a row applied earlier in catalog order. A row that fails those checks is deleted and the pin is free. A row that applies is leased, and its IO is driven before the first poll:

- GPIO output calls `drive_level` with the stored level.
- GPIO input calls `set_input` and arms listen. `pin_level` returns `None` until a new sample.
- PWM with both a period and a pulse calls `arm_frame`. The first such row on a timer sets the timer origin to the load time. A later row on that timer uses it. The first high edge is one period after that origin.
- PDM armed runs `arm_pdm` before the first poll. `pin_sample` returns `None` until a new sample.
- Any other IO calls `drive_idle`.

An index with no applied row stays unleased. A free pin stays free. Install does not fill holes.

After the slot scan, a row whose image id was not installed is deleted and that pin is free.

## Calls

| Call | `0` | Refusal |
|---|---|---|
| `pin_leased(index)` | Writes 1 or 0 for that index | `Unavailable` when the index is outside the list or `out` is null |
| `pin_set_level(index, high \| low)` | Leased gpio. The bound pin is already at that voltage. The row stores output and that level | `Unleased` when there is no row. `Mode` when the entry is not gpio or the level is not a level. The log and the row stay |
| `pin_listen(index)` | Leased gpio. The row stores input. A later sample is kept for this index | `Unleased` when there is no row. `Mode` when the entry is not gpio |
| `pin_level(index)` | Writes the captured level. The wrapper returns `Some` | `Unleased` when there is no row. `Mode` when the entry is not gpio or the direction is output. ABI `NotReady` when no sample has arrived, and the wrapper returns `Ok(None)`. `out` stays |
| `pin_remove(index)` | The pin is already idle, the delete succeeded, the row is gone, and `pin_leased` is 0. The pin stays free | `Unleased` when the index is not leased. The row stays. `Unavailable` when the delete fails. The pin is idle, and the key remains |
| `pin_set_period(index, period_us)` | Leased pwm, and the period is on that timer's list, and [Timer](#timer) allows it, and any stored pulse is below that period. The stored value leaves the timer origin. A new value sets the timer origin to the call when this channel is the one running | `Unleased` when there is no row. `Mode` when the entry is not pwm. `Conflict` when the period is off the list, retunes the timer, or `period_us <=` a stored pulse. The period, the pulse, and the timer origin stay |
| `pin_set_pulse(index, pulse_us)` | Leased pwm, a period is stored, and `0 < pulse_us < period_us`. The first pulse on a timer with no origin starts the cadence. A later pulse keeps the timer origin | `Unleased` when there is no row. `Mode` when the entry is not pwm. `NotReady` when no period is stored. `Conflict` when the pulse is 0 or `pulse_us >= period_us` |
| `pin_restart(index)` | Leased pwm with a period and a pulse stored, and this channel is the one running on that timer. The timer origin is the time of the call. The period and the pulse stay | `Unleased` when there is no row. `Mode` when the entry is not pwm. `NotReady` when either number is missing. The timer origin stays |
| `pin_capture(index)` | Leased pdm data pin. `arm_pdm` has started the clock, and the row stores armed | `Unleased` when there is no row. `Mode` when the entry is not pdm. The log stays |
| `pin_sample(index, slot)` | Writes the stored sample for that slot. The wrapper returns `Some` | `Unavailable` when the slot is past `mics`. `Unleased` when there is no row. `Mode` when the entry is not pdm or capture is not armed. ABI `NotReady` when no sample has arrived, and the wrapper returns `Ok(None)`. `out` stays |

## Examples

Management has called `reassign("tim4.ch3", this_image, 2, PIN_GPIO)`. The entry at index 2 accepts gpio. The row binds gpio. The image never sees that name.

```rust
if pin_leased(2)? {
    pin_set_level(2, PIN_HIGH)?; // drive_level(tim4.ch3, PIN_HIGH, now)
    pin_listen(2)?;              // set_input(tim4.ch3, now)
    // parked. on_input(tim4.ch3, PIN_LOW). This image is appended at its level.
    let level = pin_level(2)?;   // Some(PIN_LOW). None before the sample.
    pin_remove(2)?;              // drive_idle(tim4.ch3, now)
}
```

After `pin_remove`, `pin_leased(2)` is false. The pin stays free until a later `reassign` names it.

Management has called `reassign("tim1.ch1", this_image, 0, PIN_PWM)`. Index 1 accepts `pwm` and has no row.

```rust
if pin_leased(0)? {
    pin_set_period(0, 20_000)?;
    pin_set_pulse(0, 1_500)?;
    // arm_frame(tim1.ch1, 20000, 1500, origin). Origin is this call. 20 ms later drive_level high, then drive_idle.
    pin_set_pulse(0, 2_000)?;
    // The next high stays where it was and uses 2000 µs.
    pin_restart(0)?;
    // Origin is this call. The next high is 20 ms later, still 2000 µs wide.
}
assert!(matches!(pin_set_period(1, 20_000), Err(PinError::Unleased))); // No edge.
assert!(matches!(pin_set_level(0, PIN_HIGH), Err(PinError::Mode)));
```

Management has called `reassign("mic.d1", this_image, 0, PIN_PDM)`. The entry at index 0 accepts pdm. The row binds pdm. The image never sees that name. Slot 0 is mic 1 and slot 1 is mic 2.

```rust
if pin_leased(0)? {
    pin_capture(0)?;             // log: mic.clk running, mic.d1 armed, now
    // parked. on_pdm(mic.d1, 1, sample). This image is appended at its level.
    let sample = pin_sample(0, 0)?; // Some(sample). None before it.
    pin_remove(0)?;              // mic.d1 stops. mic.clk idles when it was the last
}
```

## Related

- [Board descriptor and the pin service](../architecture.md#board-descriptor-and-the-pin-service)
- [Pin assignment](../app-lifecycle.md#pin-assignment)
- [Gimbal and zoom](../app-design-example.md)
- [Schedule](process.md#schedule)
- [Services](services.md)
- [Storage](storage.md), the config row
- [Observability](observability.md), the inventory
- [Step 5 plan](../step5/plan.md)
- [Remaining issues](../step5/remaining.md)
- [Host descriptor](../step5/host.board.toml)
- [NUCLEO-H723ZG](../step5/stm32h723.board.toml)
- [ESP32-DevKitC](../step5/esp32.board.toml)
- [Step 5. Board](../implementation-plan.md#step-5-board)
