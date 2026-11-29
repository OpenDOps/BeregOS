# Board management

This page is the pin contract. It describes the finished contract. The [step 5 plan](../step5/plan.md) is the order, the fixtures, the gates, and which substep turns on which part of this page. A gate names a section below. Other pages link here.

`board.toml` is the catalog for one PCB. The board crate compiles it into a static table linked into the kernel. The device does not parse the file at boot. Changing it is a new kernel image.

## Terms

| Term | Meaning |
|---|---|
| Catalog | The compiled `board.toml`. It names pins, modes, timers, idle, and windows. It names no image |
| Pin list | `pins[0..pin_count]` in the image header. One `PinNeed` per index |
| Entry | One index in the pin list |
| Index | The `u32` an image passes. It names an entry. It is not a catalog id |
| Row | One catalog pin. The map key is that pin id |
| Leased | A row names this image and this index. `pin_leased` writes 1 |
| Published value | The row the handler copies: the readers, the mode, the settings, the signal in memory, the timer origin, and the armed edge |
| Attach | `reassign`. It is the only way a row is created |

The host file is [host.board.toml](../step5/host.board.toml). The PCB files are [NUCLEO-H723ZG](../step5/stm32h723.board.toml) and [ESP32-DevKitC](../step5/esp32.board.toml).

## Catalog

The table lists each pin and the modes that pad can take. It does not name an image, a product role, or a binding.

| Mode | What the catalog says | Who may receive it |
|---|---|---|
| `pwm` | `timer` and `idle`. The periods live on that [timer](#timer). A PCB pin also has `pad`. An H723 pin has `af`. An ESP32 pin has `channel` and `speed`. `header` is present when the pin is on a header. | An image entry whose mode is `pwm`, after `reassign` names that entry |
| `gpio` | `idle`, on the same pad, when the pin lists `gpio`. `input = "window"` and `window_us` when the pin keeps a [window](#window) | An image entry whose mode is `gpio`, after `reassign` names that entry |
| `pdm` | `idle`, `function`, and `mics`. A clock pin has `role = "clock"`. A data pin names `clock`. A data pin may name `input = "window"` and `window_us` | An image entry whose mode is `pdm`, after `reassign` names a data pin. The clock pin is started by [PDM](#pdm) and cannot be leased |
| `reserved` | The only mode on that pin. No timer and no idle | Nobody. The kernel keeps it |

A pin may list more than one leasable mode. A row names one of those modes. `idle` is `low`, `high`, or `float` on every leasable pin. `float` is a high-impedance input. `reserved` is never combined with another mode, and that pin has no timer and no idle. The table type refuses that combination. It refuses a leasable pin that omits `idle`, a `pwm` pin that omits `timer`, a timer with no `periods_us`, a repeated timer id, and a pin whose `timer` is not declared. A `pdm` data pin names one `clock`. The table refuses a data pin that omits `clock` or names a pin that is not `role = "clock"`. A clock pin names no `clock`. A pin may name `input = "window"` and `window_us`. `window_us` is that pin's sliding period, in microseconds. The table refuses an input type other than `window`, a window with no period or a period of 0, a `window_us` on a pin that has no window, and a window on a reserved pin, a clock pin, or a pin that lists neither `gpio` nor `pdm`. On the H723 file `mic.d1` through `mic.d5` name `window` and `window_us` 20000. `mic.clk` names neither. A pin that omits the input type keeps one sample.

At boot, before any install, the port calls `drive_idle` for every catalog pin and every timer channel is disabled. No index is leased. The host log may already show that idle drive. A later check that the log is unchanged means no record after that baseline.

The table also lists the grant RAM pool and the cap on one grant.

On the host file the timers are `tim1`, `tim4`, and `tim3`. `tim1` and `tim4` allow 20000 µs and 5000 µs. `tim3` allows 20000 µs. The four pins are `tim1.ch1`, `tim4.ch4`, `tim4.ch3`, `tim3.ch1`, in that catalog order. Each lists `pwm` and `gpio` and names its timer. Idle is `low`. `tim4.ch4` and `tim4.ch3` name `tim4`, so a 5000 µs store on one of them while the other runs at 20000 µs is the case [Timer](#timer) refuses. The H723 file has the same timers, periods, and channels as the host file. The ESP32 file gives `ledc0` through `ledc3` each its own timer. `ledc.timer0` allows 20000 µs and 5000 µs. The other three allow 20000 µs. On the H723 file `ld1`, `ld2`, and `ld3` idle `low`. `b1`, `usb.dm`, `usb.dp`, and every `mic.*` pin idle `float`.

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
    pub magic: u32,      // 0
    pub abi: u16,        // 4
    pub _pad_abi: u16,   // 6
    pub grant_bytes: u32, // 8
    pub window_bytes: u32, // 12
    pub entry: extern "C" fn(*mut AppCtx) -> PollStatus, // 16
    pub pin_count: u16,
    #[cfg(target_pointer_width = "32")]
    pub _pad_pins: u16, // pin_count at 20, pins at 24, size 28
    #[cfg(target_pointer_width = "64")]
    pub _pad_pins: [u16; 3], // pin_count at 24, pins at 32, size 40
    pub pins: *const PinNeed, // inside this image
}
```

`_pad_abi` is the two bytes after `abi`. `_pad_pins` is the bytes after `pin_count`, two on a 32-bit target and six on a 64-bit target. Both are zero. `bereg-abi` asserts these offsets.

The vtable entries through `lend` stay in front, in this order: `alloc`, `free`, `sleep`, `abi_version`, `open`, `send`, `recv`, `close`, `lend`. The pin entries follow `lend`. Each one is `Option<extern "C" fn ...>`. The kernel fills every pin entry the image's `abi` includes, including when `pin_count` is 0. An entry introduced above that `abi` stays null. The image does not supply the pointers. A null pointer and `Unavailable` are the same result, so a null list would tell the image nothing. The range check refuses an index outside `0..pin_count`, which is every index when the count is 0.

```rust
pub pin_leased: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
pub pin_set_level: Option<extern "C" fn(*mut AppCtx, index: u32, level: u32) -> i32>,
pub pin_listen: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_level: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
pub pin_remove: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_set_period: Option<extern "C" fn(*mut AppCtx, index: u32, period_us: u32) -> i32>,
pub pin_set_pulse: Option<extern "C" fn(*mut AppCtx, index: u32, pulse_us: u32) -> i32>,
pub pin_period: Option<extern "C" fn(*mut AppCtx, index: u32, out: *mut u32) -> i32>,
pub pin_restart: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_capture: Option<extern "C" fn(*mut AppCtx, index: u32) -> i32>,
pub pin_sample: Option<extern "C" fn(*mut AppCtx, index: u32, slot: u32, out: *mut PinSpan) -> i32>,
```

The index is `u32`, the same width as the other vtable scalars. `pin_count` is `u16`. An index greater than or equal to `pin_count` does not name an entry. `period_us` and `pulse_us` are both `u32`. An ABI call returns `0` or one of the codes below. `level` is `PIN_LOW` or `PIN_HIGH`.

| Code | `PinError` | Meaning |
|---|---|---|
| `-1` | `Unavailable` | Null entry, null `out`, or index outside the list |
| `-2` | `Unleased` | No row for that index |
| `-3` | `Mode` | The call does not apply to that entry's mode, or the level word is not a level |
| `-4` | `NotReady` | No sample yet, or no period stored before a pulse |
| `-5` | `Conflict` | Off the allowlist, a period set by an image that is not the owner, or a pulse outside the period |

`bereg-api` wraps those pointers. A missing pointer is `PinError::Unavailable` and is not called. Any other negative code is the same error. `pin_level` and `pin_period` return `Result<Option<u32>, PinError>`. `pin_sample` returns `Result<Option<PinSpan>, PinError>`. ABI `NotReady` on those calls is `Ok(None)`. A stored span, and a stored period, are `Some`. `pin_set_pulse` maps `NotReady` to the error.

```rust
pub struct PinSpan {
    pub ptr: *const u32,
    pub len: u32,
    pub seq: u32,
}
```

`pin_sample` writes a `PinSpan`. `ptr` addresses `len` samples kept by the pin service. `seq` is the place of the first of those samples. The words stay valid until this image returns from poll.

```rust
fn pin_leased(index: u32) -> Result<bool, PinError>;
fn pin_set_level(index: u32, level: u32) -> Result<(), PinError>;
fn pin_listen(index: u32) -> Result<(), PinError>;
fn pin_level(index: u32) -> Result<Option<u32>, PinError>;
fn pin_remove(index: u32) -> Result<(), PinError>;
fn pin_set_period(index: u32, period_us: u32) -> Result<(), PinError>;
fn pin_set_pulse(index: u32, pulse_us: u32) -> Result<(), PinError>;
fn pin_period(index: u32) -> Result<Option<u32>, PinError>;
fn pin_restart(index: u32) -> Result<(), PinError>;
fn pin_capture(index: u32) -> Result<(), PinError>;
fn pin_sample(index: u32, slot: u32) -> Result<Option<PinSpan>, PinError>;
```

The loader polls an image whose `abi` is in `MIN_ABI..=ABI_VERSION` and whose pin list is inside the image.

- An `abi` below `MIN_ABI` or above `ABI_VERSION` is not polled. A neighbor keeps the grant it had.
- The bytes of `pins[0..pin_count]` lie inside the image. A size calculation that overflows is not polled. `pin_count` 0 with a null `pins` is accepted.
- `pin_count` 0 still receives the pin pointers its `abi` includes. The image is polled. Every index call returns `Unavailable`.
- A mode word is a mask. A set bit means the entry accepts that mode. The bits are `PIN_PWM`, `PIN_GPIO`, and `PIN_PDM`. A word of 0, or a bit outside those three, is refused the same way as a `pins` pointer outside the image. The loader does not poll it, and it reserves no grant. A bitwise or of the known bits is accepted. The row names one of those modes.

`pin_leased`, `pin_level`, `pin_period`, and `pin_sample` write through `out`. The check order for every index call is [Calls](#calls).

The vtable and `bereg-api` have no catalog id, no pad, no register, and no read of the config row. The test reads rows through a function on the pin service. That function is not a vtable entry.

## Entry

Install remembers the image's pin list and writes no row. Every index starts unleased. The image is polled anyway. Kill and uninstall forget the pin list.

An entry is one index. Its states are the table in [Row](#row). The image sees the lease through `pin_leased`. It does not see which catalog pin the row names.

## Attach

`reassign(pin, image, index, mode) -> Result<(), PinError>` is a function on the pin service. It is the only way a row is created. It is not a vtable entry. The step 5 tests call it. The step 6 management client calls the same function.

`pin` is a catalog id. `image` is the installed image id. In step 5 that id is the kernel's install handle. From step 6 it is the slot. `index` is the `u32` into that image's pin list. `mode` is one of `PIN_PWM`, `PIN_GPIO`, or `PIN_PDM`. The row stores that mode. An index outside `0..pin_count` is `Unavailable`.

| Condition | Result |
|---|---|
| The pin is not in the catalog, the image is not installed, or the index is outside its list | `Unavailable`. Rows stay |
| The pin is `reserved`, it is a clock, `mode` is not one bit, that bit is clear in the entry's mask, or the pin does not list `mode` | `Mode`. Rows stay |
| This pin's row already names this image, this index, and this mode | `Ok`. The row, the settings, the signal, and the log stay |
| Otherwise, and the pin has no window | `Ok`. The row names that index in `mode` |
| Otherwise, and the pin has a window | `Ok`. This image and index become a reader. Every other reader stays |

A `reassign` of a pin that has no window idles the pin that already occupied this index, when that pin is a different one, and deletes its key. A failed delete leaves that key. That pin stays idle, the new row is not put, and the call returns `Unavailable`. A delete that succeeds is followed by the put of the new row. A put that then fails returns `Unavailable`. The index is unleased. Both pins are idle. Neither pin has a row. A put that succeeds stores the new row with empty settings and releases the previous holder of this pin, when it had one. The pin is idle until the image programs it. Neither freed pin is leased. A `reassign` of a pin that was already idle adds no log record.

A `reassign` of a pin that has a window adds that reader. [Window](#window) is the history. An index this image already holds on a different pin is released first, by the rule above, and then this reader is added. Releasing a window reader drops that reader only. The pin idles when that was its last reader.

Install of a second image does not take a pin, including a pin nobody holds.

## Port

The service calls the port. These operations are not vtable entries. `schedule_edge` and `apply_edges` are named in [Software timer](#software-timer).

| Call | What it does |
|---|---|
| `drive_level(pin, level, t)` | Drives the catalog pin to `PIN_LOW` or `PIN_HIGH` at `t` |
| `drive_idle(pin, t)` | Drives the pin's catalog idle at `t` |
| `set_input(pin, t)` | Releases the pin to an input at `t` |
| `arm_frame(pin, period, pulse, origin)` | Programs the channel from the timer origin |
| `disarm_frame(pin, t)` | Stops that channel at `t`. The published value has no armed edge |
| `arm_pdm(pin, t)` | Starts the clock when it is stopped, and arms the data pin |
| `disarm_pdm(pin, t)` | Stops that data pin. The clock stops when no armed data pin still uses it |
| `on_input(pin, level)` | The port delivers one gpio sample |
| `on_pdm(pin, mic, sample)` | The port delivers one pdm sample |

Release of a pwm pin calls `disarm_frame` and then `drive_idle`. Release of a pdm data pin calls `disarm_pdm`. `schedule_edge` calls `disarm_frame` when it clears that pin's pulse.

The host log is a sequence of these records. A gate compares the sequence.

```rust
enum LogRecord {
    Level { pin: &'static str, level: u32, t: u64 },
    Idle { pin: &'static str, t: u64 },
    Input { pin: &'static str, t: u64 },
    PdmRun { clock: &'static str, data: &'static str, t: u64 },
    PdmStop { pin: &'static str, t: u64 },
}
```

`Level` is `drive_level`. `Idle` is `drive_idle`. `Input` is `set_input`. `PdmRun` names the clock and the data pin `arm_pdm` armed. `PdmStop` names the data pin that stopped, and a second `PdmStop` names the clock when the clock stops. `pin` is the catalog id. `level` is `PIN_LOW` or `PIN_HIGH`. `t` is the time in microseconds.

## GPIO

`pin_set_level` takes a leased `gpio` index and `PIN_LOW` or `PIN_HIGH`. It selects output, disarms listen, discards a captured level, stores the level in the row, and calls `drive_level(pin, level, time)` before it returns.

`pin_listen` takes a leased `gpio` index. It selects input, stores that direction, calls `set_input(pin, time)`, and discards a driven level. `drive_idle` is not an input. A `pin_listen` on an index that is already listening returns 0. The direction, the held sample, and the log stay. The port delivers a later sample with `on_input(pin, level)`. A pin with no window stores that one level, overwriting any previous sample. The captured sample is memory. It is not in the map. A level overwritten before the image reads it is lost. A button uses that. A pin with `input = "window"` keeps each level for `window_us`, as in [Window](#window). `pin_level` writes the latest level. `pin_sample` reads the levels this reader has not taken.

`on_input` for a pin that is unleased, whose direction is output, or that is not listening is dropped. A dropped sample does not store, does not call [`notify`](process.md#notify), and adds no log record.

A sample stores the level and calls [`notify`](process.md#notify) for that reader. A window notifies each reader the sample is for. The handler does not poll the image.

`pin_level` writes the captured level. `pin_set_level` of the level already stored returns 0 and adds no log record.

## PWM

`pin_set_period`, `pin_set_pulse`, and `pin_restart` take a leased `pwm` index. A refusal leaves the stored period and pulse. The log gains no edge.

A period off that timer's `periods_us` returns `Conflict`. `pin_set_period` returns `Conflict` when a pulse is stored and `period_us <= pulse_us`. The stored period, the stored pulse, and the origin stay. The image lowers the pulse first. `pin_set_pulse` returns `NotReady` until the timer has a period, and `Conflict` when `pulse_us` is 0 or `pulse_us >= period_us`. The two edges stay distinct. `pin_restart` returns `NotReady` until both a period and a pulse are stored.

The origin belongs to the timer. The row keeps the pulse, and the period it shares with the other channels on that timer. The first store that completes both numbers on a timer with no origin sets the timer origin to the time of that call. A high is at `origin + n * period` for `n >= 1`. A channel's first high is the earliest of those times after its completing call. The low edge is at `high + pulse` for that channel's own pulse. The next high is one period after the previous high. The low edge is `drive_idle`. On the host pins idle is `low`, so the pulse is active-high.

A channel that completes both numbers while the timer already has an origin uses that origin. Its first high is the timer's next high. It is not one period after its own call. [Timer](#timer) is the shared case.

A later `pin_set_pulse` of a new width keeps the timer origin and the time of the next high. The new width is the one the next high uses. `pin_set_pulse` of the stored pulse returns 0. The origin, the width, and the armed edge stay. A low edge that a handler has already copied keeps the pulse published before that high. A `pin_set_period` of the value already stored returns `0`. The timer origin, the pulse, and the armed edge stay. The image that first stores a period on a timer owns that period. [Timer](#timer) says who may replace it. The owner's `pin_set_period` of a different allowed period sets the timer origin to the time of the call. Every channel that has a pulse uses the new period. The next high of each of them is one new period after the call. The pulses stay. A pulse that is not below the new period makes the call `Conflict`, and the period, the pulses, and the origin stay.

`pin_restart` sets the timer origin to the time of the call. The stored period and every stored pulse stay. The next high of every channel on that timer that has a pulse is one period after the call, including a channel another image holds. Each channel stays high for its own pulse. The edge armed before the call is dropped for each of those channels. The other image is not polled and it is not notified.

A refused call leaves the timer origin and the published edge. A cadence start, a changed period, and `pin_restart` each publish the new cadence and call `arm_frame(pin, period, pulse, origin)` for every channel on that timer that has a pulse. A pulse-only store publishes the new width and leaves the armed high time.

The handler copies the published value at entry and emits from that copy. The high edge is `drive_level`. The low edge is `drive_idle`. It does not call `app_poll` and it does not call [`notify`](process.md#notify). On a publish that moves the armed edge, a copy taken before it logs the previous pulse, and a copy taken after it logs no edge at that time. `schedule` is a different deadline and belongs to [process management](process.md).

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

Both stores are required before any edge. The origin is not in the map. After a reboot it is clear. [Row](#row) says a restored period waits for a new pulse.

## Timer

Two leased pwm pins that share a `timer` share one counter, one period, and one origin. Each row keeps its own pulse. The image that first stores a period on that timer owns the period. Another image may lease a channel on it, read the period with `pin_period`, and store a pulse. Its `pin_set_period` returns `Conflict`. The period, the owner, the pulses, and the origin stay. The owner may replace the period, as in [PWM](#pwm). A gpio lease does not own the period and does not block a store. Release of the owner's last pwm lease on that timer clears the period and the owner. A later store on a remaining channel makes that image the owner.

The first channel to complete a period and a pulse sets the timer origin. A channel that starts later uses that origin. `arm_frame` programs that channel from the timer origin. The value the handler copies carries that timer origin.

`tim4.ch4` stores 20000 µs and a pulse of 1500 µs at time 0, so that image owns the period and the origin is 0. At 7000 µs, `tim4.ch3` reads 20000 µs and stores a pulse of 800 µs. Both highs land at 20000, 40000, and 60000. `tim4.ch4` stays high for 1500 µs. `tim4.ch3` stays high for 800 µs. A `pin_set_period` on `tim4.ch3` returns `Conflict`.

`pin_restart` on `tim4.ch4` at 10000 µs sets the origin to 10000. The high that was due at 20000 is absent on both pins. The next high of both is 30000. `tim4.ch4` stays high for 1500 µs and `tim4.ch3` stays high for 800 µs. The image that holds `tim4.ch3` is not notified.

The host log records edges on the catalog pin. The frame uses the timer's one period. `tim4.ch3` and `tim4.ch4` share `tim4` on the host file and on the H723 file. The ESP32 file's four channels do not share a timer, so this refusal does not fire there.

```toml
[[timer]]
id = "tim4"
periods_us = [20000, 5000]
```

A channel pin names that id. It does not carry `periods_us`.

## Software timer

The software timer is a timeline of pin changes. It is a different API from the channel timer above. A pwm frame uses the channel timer. `schedule_edge` on a pin resets that pin's hardware pulse.

`schedule_edge(pin, level, time)` records one change: the catalog pin, `PIN_LOW` or `PIN_HIGH`, and the time. The service clears that pin's stored pulse, calls `disarm_frame` on it, and arms one interrupt at the earliest time still on the timeline. The period stays. A sibling channel keeps its pulse, and the timer origin stays while a channel on that timer still has a pulse. When no channel on that timer still has a pulse, the origin is clear. A level that is not a level returns `-1` and changes nothing.

The interrupt calls `apply_edges(now)`. That program drives every change whose time has arrived, in time order, with `drive_level(pin, level, time)`. It then arms the interrupt at the next remaining time. It does not call `app_poll` and it does not call [`notify`](process.md#notify). A change that was due is removed.

Release of a pin drops that pin's changes and rearms the next time. `arm_frame` on a pin drops that pin's changes before it programs the channel. A later pulse store on the pin takes that path. The channel joins the timer origin when one is set, and that store sets the origin when it is clear. `schedule_edge` and `apply_edges` are port operations. They are not vtable entries.

## Window

A pin with `input = "window"` keeps a sliding history for its `window_us`. The history is memory on the pin, one series per slot. A sample is not a map put. The samples and every cursor are absent after load.

`reassign` adds the image and index as a reader. Another reader stays, and the pin is not idled. Each reader has a cursor. A new reader starts at the oldest sample the window still holds. The image never sees the catalog id.

`pin_listen` on a gpio window and `pin_capture` on a pdm window arm the pin. A later arm from any reader returns 0. The pin stays armed and the log gains no record.

`on_input` and `on_pdm` append one sample. A gpio window has slot 0. A pdm window has one slot per entry in `mics`. A sample whose age reaches `window_us` leaves the window. A reader that has not read it has lost it. A later read does not return it. The service keeps no copy for that reader, and the clock keeps running. The next span's `seq` is the place of the first sample still held. The missing samples are visible and unrecoverable.

`pin_sample` writes a `PinSpan` of the samples after this reader's cursor that the window still holds, and moves that cursor past them. `ptr` addresses those words until this image returns from poll. A call with nothing new is ABI `NotReady`, and the wrapper returns `Ok(None)`. A gpio pin with no window returns `Mode`. A pdm pin with no window writes the latest sample as a span of one, and a newer sample replaces it.

A parked reader is notified once when a sample arrives for it. A later sample before that poll does not notify it again. [`notify`](process.md#notify) is that wake. One reader's read leaves every other cursor where it was.

`pin_remove` drops that reader. The window and the clock stay while another reader remains. The last reader idles the pin, then the key is deleted. Kill and uninstall drop that image's readers and idle the pin when it was the last.

## PDM

A data pin is a `pdm` pin that names `clock`. On the H723 table that clock is `mic.clk`, which has `role = "clock"`, and the data pins are `mic.d1` through `mic.d5`. Each data pin lists one pair in `mics`. `reassign` of a clock pin returns `Mode` and writes no row. A clock pin has no index, so `pin_capture` has no clock case.

`pin_capture` takes a leased data index. It stores armed. The port runs `arm_pdm` on that data pin, which starts the clock when it is stopped and arms the data pin. The host log records the clock running and the data pin armed, with the time, before the call returns. A clock that is already running stays running, and that call's log record names the data pin.

`pin_capture` on an index that is already armed returns 0. The row stays armed and the log gains no record. A refusal leaves the log.

`mic.d1`, `mic.d2`, and `mic.d3` are SAI1 data lines. SAI1 generates `SAI1_CK2` and samples them. `mic.d4` is SAI4 and `mic.d5` is DFSDM. RM0468 does not clock either block from `SAI1_CK2`, so `pin_capture` on those two pins returns `Unavailable`, arms nothing, and adds no log record. [Microphones](../mics-use-example.md) is the worked example.

`on_pdm` for a pin that is unleased, not armed, or not a data pin is dropped. A dropped sample does not store, does not call [`notify`](process.md#notify), and adds no log record.

`on_pdm(pin, mic, sample)` delivers one sample for a catalog mic on an armed data pin. The service stores it at the slot whose entry in that pin's `mics` is that mic. Slot 0 is the first entry. On the H723 table each data pin has a window, so the sample is appended there for `window_us`. A data pin with no window keeps the latest sample for that slot. The sample is memory. It is not in the map.

A pdm sample follows [Window](#window) when the pin has one, and calls [`notify`](process.md#notify) for each reader either way.

`pin_sample` writes the span for that slot. A slot past `mics`, and a slot past 0 on a gpio window, are `Unavailable`. Capture or listen that is not armed is `Mode`. A gpio pin with no window is `Mode`. No sample for that slot that this reader can still take is ABI `NotReady`, and the wrapper returns `Ok(None)`. Each of those leaves `out` unchanged.

`pin_set_level`, `pin_listen`, `pin_level`, `pin_set_period`, `pin_set_pulse`, and `pin_restart` return `Mode` on a pdm index.

`pin_remove` and the rest of [Release](#release) drop that reader. The data pin and the clock stop when no armed data pin still has a reader. The log records the clock idle before the call returns when the clock stops.

## Release

`pin_remove`, the detach inside `reassign`, kill, and uninstall release the pin first, then delete the key when no reader remains. A pin with no window is idled, and its key is deleted. A window pin drops this image's reader and idles when that was the last reader. A pwm pin is stopped with `disarm_frame` and then `drive_idle`. A pdm data pin that is idled is stopped with `disarm_pdm`. The pin is idle, and the published value has no armed edge, before the delete of its last reader. A handler that already copied the holder's row logs that pulse, and `drive_idle` follows it. A handler that copies the new value logs no further edge. A pin with no window is leased by no other image. A window pin stays with its remaining readers.

`pin_remove` does this for one index. A successful release returns `Ok` and `pin_leased` is 0. The pin stays free when no reader remains. A window with another reader stays armed. A failed delete returns `Unavailable`. The pin stays idle and gains no further edges, and the key remains. The pin list stays.

Kill and uninstall release every pin of that image first, then delete the keys one by one. A window pin drops that image's readers and keeps the key while another reader remains. A failed delete leaves that key. The image is not installed, so the next open drops a reader whose image id was not installed, and deletes the key when no reader remains. They then forget the pin list, and the grant is reclaimed. The image is not polled to do this. `Drop` does not run. A neighbor's rows and grant stay. The handler does not call [`notify`](process.md#notify) for an image whose kill has started.

A slot replace releases that slot's pins before the new image is polled and leaves the rows in place. A window pin drops the replaced image's readers and idles when that was the last. A pin with no window still names the previous image and its settings. The new image starts unleased. A reset before the new image's first `poll` succeeds loads those rows with the previous image and drives those settings. The pulse and the level are empty. If the first `poll` fails, the previous image is restored and those settings are driven again. If the first `poll` succeeds, the rows are deleted. Management attaches the new image's pins with `reassign`.

## Row

A row is one catalog pin. The key is that pin id. The map value is the mapping and the settings. The mapping is the image id, the index, the mode, and every reader of a window pin. The settings are the gpio direction, the pwm period and its owner, and pdm armed.

The signal stays in memory. It is the output level, the pulse, a captured level, the window, a reader's cursor, the timer origin, and the armed edge. A signal is not written to the map. It is absent after load. This table is the state of an entry. [Calls](#calls) is the check order.

| State | Stored IO | Electrical output | Kept after reboot |
|---|---|---|---|
| Unleased | No row | Idle. The timer channel is disabled | Nothing |
| Leased, settings empty | The mapping. No direction, no period, and not armed | Idle | The mapping |
| GPIO output | Direction output. The level is memory | Driven to that level | The direction. The pin returns at catalog idle |
| GPIO input | Direction input. One captured level, or a window, is memory | High-impedance input | The direction, and listen stays armed. No sample |
| PWM, period only | The period, on the timer's owner. No pulse | Idle. No frame | The period. No frame until a new pulse |
| PWM, running | The period, and a pulse in memory | The frame in [PWM](#pwm) | The period. The pulse and the origin are empty |
| PDM, idle | The mapping. Capture is not armed | The data pin is idle. Its clock runs only while another armed data pin uses it | The mapping |
| PDM, capturing | Armed. The samples and the cursors are memory | The clock is running | Armed. No sample |

The owner is the kernel. An image's get of the key returns missing. The image's 4-key cap is not charged. Deleting an image's own keys does not delete these rows. The pin service deletes them on release. The value is put and deleted in the [storage map](storage.md).

A successful `pin_set_level`, `pin_listen`, `pin_set_period`, `pin_set_pulse`, or `pin_capture` updates the memory row. `pin_set_level` selects output. `pin_listen` selects input. `pin_restart` publishes the new timer origin and leaves the period and the pulse. `schedule_edge` clears that pin's pulse. A refused call leaves the row.

A put is made when the mapping or a setting changes. `pin_listen` puts the input direction. The first `pin_set_level` puts the output direction, and the level is not in the value. A later level does not put. `pin_set_period` puts when the period changes. `pin_capture` puts when armed changes. `pin_set_pulse`, a sample, `pin_restart`, and `schedule_edge` do not put. A store of a setting already in the map puts nothing.

The published value is the readers, the mode, the settings, the signal, the timer origin, and the armed edge with its time. A pin with no window has one reader. The origin is the timer's. It is not stored in the map. The service builds the next value in private.

A `reassign` and a setting store put the key first. After that put is durable, the service replaces the published value in one step, with the timer interrupt held off across that replacement, and applies the electrical change from that value in the same step. A failed put leaves the published row, the map, and the log as they were. A signal store applies in memory and does not put.

A release of the last reader idles the pin first, then deletes the key. A failed delete leaves the key. The pin is already idle and gains no further edges. A window pin with another reader drops this reader and leaves the key.

The handler copies the published value at entry and emits from the copy. A copy taken before the replacement finishes the previous edge. A copy taken after it follows the new value.

Opening the map checks keys before any install. A pin that is not in the catalog, a `reserved` pin, a value that does not decode, and a second value that names an image id and index already named by an earlier catalog pin are deleted. The pin is free when it exists.

When an image is installed, each remaining row for that image id is applied before any poll. The index is in range and the stored mode is one bit set in that `PinNeed`. A pwm period is on that timer's list and belongs to one image. A second period for a timer that already has an owner is deleted. A pulse, a level, or a sample in the value is discarded. The mapping and the settings stay. A row that fails those checks is deleted and the pin is free. A row that applies is leased, and its settings are driven before the first poll. Every signal is empty:

- GPIO output calls `drive_idle`. The level is empty until `pin_set_level`.
- GPIO input calls `set_input` and arms listen. `pin_level` returns `None` until a new sample.
- PWM whose timer has a period waits for a pulse. The origin is clear. The pulse store sets it, and the first high is one period after that store.
- PDM armed runs `arm_pdm` before the first poll. `pin_sample` returns `None` until a new sample.
- Any other setting calls `drive_idle`.

An index with no applied row stays unleased. A free pin stays free. Install does not fill holes.

After the slot scan, a reader whose image id was not installed is dropped. The row is deleted, and the pin is free, when no reader remains.

## Calls

Every index call checks, in this order. The first failure returns its `PinError`. It has no side effect, no log record, and no row change. The table below lists only each call's own check and what `0` does. It is the table that rules.

1. A call that writes through `out` requires a non-null `out`. A null `out` is `Unavailable` and writes nothing. Those calls are `pin_leased`, `pin_level`, `pin_period`, and `pin_sample`.
2. The index is in `0..pin_count`. An index outside the list is `Unavailable`.
3. The index is leased. `pin_leased` skips this check and writes 1 or 0. Any other unleased index is `Unleased`.
4. The entry's mode is one this call accepts. `pin_remove` skips this check. Any other mismatch is `Mode`.
5. The call's own check, in the table.

| Call | `0` | Own check |
|---|---|---|
| `pin_leased(index)` | Writes 1 when a row names this image and index, and 0 when it does not | None |
| `pin_set_level(index, high \| low)` | The level already stored returns 0 and adds no log record. A new level stores output and that level and calls `drive_level` | `Mode` when the word is not a level. The log and the row stay |
| `pin_listen(index)` | Already listening returns 0. The direction, the held sample, and the log stay. A new listen stores input, calls `set_input`, and discards a driven level | None |
| `pin_level(index)` | Writes the captured level. The wrapper returns `Some` | `Mode` when the direction is output. ABI `NotReady` when no sample has arrived, and the wrapper returns `Ok(None)`. `out` stays |
| `pin_remove(index)` | This reader is gone and `pin_leased` is 0. A pin with no window, and the last reader of a window, is already idle, the delete succeeded, and the row is gone. A window with another reader stays armed | `Unavailable` when the delete fails. The pin is idle, and the key remains |
| `pin_set_period(index, period_us)` | The first store on the timer makes this image the owner. The owner's new value is on the timer's list, and every stored pulse is below it. That value sets the timer origin to the call | `Conflict` when the caller is not the owner, the period is off the list, or a stored pulse is not below it. The period, the owner, the pulses, and the timer origin stay |
| `pin_set_pulse(index, pulse_us)` | The timer has a period, and `0 < pulse_us < period_us`. The first pulse on a timer with no origin starts the cadence. A later pulse keeps the timer origin | `NotReady` when the timer has no period. `Conflict` when the pulse is 0 or `pulse_us >= period_us` |
| `pin_period(index)` | Writes the timer's period. The wrapper returns `Some` | ABI `NotReady` when the timer has no period, and the wrapper returns `Ok(None)`. `out` stays |
| `pin_restart(index)` | A pulse is stored and the timer has a period. The timer origin is the time of the call. Every channel on that timer that has a pulse restarts. The period and the pulses stay | `NotReady` when the pulse or the period is missing. The timer origin stays |
| `pin_capture(index)` | The block can take the named clock. `arm_pdm` has started the clock, and the row stores armed. An index that is already armed returns 0 and adds no log record | `Unavailable` when that block cannot take the named clock. The log stays |
| `pin_sample(index, slot)` | Writes the span this reader has not taken. `seq` is the first sample's place. A sample older than `window_us` is absent. The wrapper returns `Some` | `Unavailable` when the slot is past `mics`, or past 0 on a gpio window. `Mode` when a gpio pin has no window, or capture or listen is not armed. ABI `NotReady` when this reader has no sample left, and the wrapper returns `Ok(None)`. `out` stays |

## Examples

Management has called `reassign("tim4.ch3", this_image, 2, PIN_GPIO)`. The entry at index 2 accepts gpio. The row names gpio. The image never sees that name.

```rust
if pin_leased(2)? {
    pin_set_level(2, PIN_HIGH)?; // drive_level(tim4.ch3, PIN_HIGH, now)
    pin_listen(2)?;              // set_input(tim4.ch3, now)
    // parked. on_input(tim4.ch3, PIN_LOW). notify(this image).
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

Management has called `reassign("mic.d1", this_image, 0, PIN_PDM)`. The entry at index 0 accepts pdm. The row names pdm. The image never sees that name. Slot 0 is mic 1 and slot 1 is mic 2.

```rust
if pin_leased(0)? {
    pin_capture(0)?;             // log: mic.clk running, mic.d1 armed, now
    // parked. on_pdm(mic.d1, 1, sample). notify(this image).
    let span = pin_sample(0, 0)?; // Some(span) of the samples this reader has not taken. None before the first, and None once it has taken them.
    pin_remove(0)?;              // this reader is gone. mic.d1 stops and mic.clk idles when it was the last
}
```

Another image whose `reassign` named `mic.d1` reads the same window from its own cursor. A sample it does not read before `window_us` is gone, and a later `pin_sample` does not return it.

## Related

- [Board descriptor and the pin service](../architecture.md#board-descriptor-and-the-pin-service)
- [Pin assignment](../app-lifecycle.md#pin-assignment)
- [Gimbal and zoom](../app-design-example.md)
- [Microphones](../mics-use-example.md)
- [Peripheral simulations](peripheral-simulations.md)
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
