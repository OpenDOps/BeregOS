# App design example: gimbal and zoom

A camera product accepts pitch, yaw, and zoom. The mechanism underneath changes: two hobby servos, three servos, a 360° positional servo, a continuous-rotation servo, a precise gimbal with an encoder, or a separate motor on the lens. The camera app stays installed. The matching driver is downloaded into a driver slot. Both speak one command datagram. The kernel timer is what moves the servo.

This page is the concrete layout. The rules for a driver binary are in [architecture.md](architecture.md). The install and uninstall commands are in [app-lifecycle.md](app-lifecycle.md). How long each image may spend inside one `poll`, and when a stuck one is killed, are in [process management](architecture/process.md).

## 2-axis and 3-axis

A 2-axis camera aims in two directions. Yaw turns it left and right. Pitch tilts it up and down. The horizon tilts when the mount banks, because nothing rotates the camera about the lens.

A 3-axis camera adds roll. Roll turns the camera about the optical axis so the horizon stays level while the mount tips. The sensor is the same. The extra axis is a third motor on the gimbal.

Optical zoom is not one of those axes. It moves glass inside the lens to change focal length. It is a second device, with its own binding (`lens`) and its own driver. Digital zoom, a crop in software, never appears here.

## Who is installed

| Image | Kind | Binding | What it does |
|---|---|---|---|
| `camera` | app | none | Receives pitch, yaw, and zoom from the network. Writes one datagram. Selects which driver the server should install. |
| `mg996-2axis`, `servo-360`, `gimbal-precise`, … | driver | `gimbal` | Stores a period and a width on the indexes management has attached. Converts millidegrees into a pulse width. |
| `lens-zoom` | driver | `lens` | Stores a period and a width on the zoom index management has attached. Reads zoom only. |

The kernel PWM service is in the kernel image. It is not downloaded. The driver lists two `pwm` entries. Install attaches nothing. Management calls `reassign` with the catalog pin and the index. The driver asks `pin_leased` and, for a leased index, stores a period and a width. The timer interrupt applies both. The driver does not receive the pad, the register, or the catalog id.

`board.toml` catalogs the pins and the modes each one can take. It does not name yaw or pitch. A two-axis driver lists two `pwm` entries. A three-axis driver lists three. The zoom driver lists one. A relay image lists `gpio`. The contract is [board management](architecture/board.md). The image still only sees whether that index is leased.

On the Mac that interrupt is `bereg-port-host`. The test advances a mock clock, the port calls the same timer handler, and each leased pin is a log of edges. The MG996 driver stores a 20 ms period. Driver install writes a flash file. The handler, the assignment, and the slot commit are the ones the board will use.

```text
camera app --motion.command--> gimbal driver --set_pulse(yaw|pitch|roll)--> kernel PWM
         \--lens.command----> zoom driver   --set_pulse(zoom)-----------> kernel PWM
```

```rust
if pin_leased(0)? {
    pin_set_period(0, 20_000)?;
}
if pin_leased(1)? {
    pin_set_period(1, 20_000)?;
}

loop {
    let cmd = motion.recv().await?;
    if pin_leased(0)? {
        pin_set_pulse(0, map_mdeg(cmd.yaw_mdeg))?;
    }
    if pin_leased(1)? {
        pin_set_pulse(1, map_mdeg(cmd.pitch_mdeg))?;
    }
    status.send(accepted).await?;
}
```

The driver parks on `recv`. `set_period` is how often the pin pulses. Twenty milliseconds is the period an MG996 driver stores. A stacked call enters this parked `recv` on the caller's deadline. When that poll returns, the caller continues on the time left. If that deadline passes, the driver and the caller are both reclaimed. The interrupt still does not enter the driver.

A precise gimbal also receives encoder samples. The kernel capture interrupt `try_send`s them on a kernel-event socket. The driver wakes, corrects the pulse, and calls `set_pulse` again. A digital servo on the same binding stores a shorter period from that timer's allowlist.

## The shared command

Every gimbal driver and every zoom driver speaks protocol 1. The camera app sends protocol 1. The server refuses a driver built for a different protocol.

```text
socket "motion.command"    datagram, binding gimbal
  yaw_mdeg:   i32     // thousandths of a degree
  pitch_mdeg: i32
  roll_mdeg:  i32
  zoom_milli: u32     // ignored by a gimbal driver

socket "lens.command"      datagram, binding lens
  zoom_milli: u32     // 0 = widest, 1000 = full telephoto

socket "motion.status"     datagram, driver to app
  binding, accepted | unsupported | rate_only
```

The camera app does not link the driver. There is no Rust trait across the two binaries. The datagram layout is the API they share.

## What each driver does with the same numbers

| Driver | Hardware | How it reads the datagram |
|---|---|---|
| `mg996-2axis` | Two MG996R, about 180° each, pulse roughly 1000–2000 µs. The driver stores a 20 ms period. | Allocates yaw and pitch. Maps those axes into that pulse range. Ignores roll. Does not open `lens.command`. |
| `mg996-3axis` | A third MG996R on roll | Same map, and roll allocates the third assigned pin. |
| `servo-360-pos` | Positional servo whose travel is a full turn | Same millidegree fields, a different microsecond range, and the period that pin allows. |
| `servo-360-cont` | Continuous-rotation servo. The pulse is speed and direction. It cannot hold an angle. | Rejects `yaw_mdeg` and answers `rate_only` on `motion.status`. A later protocol adds a rate field. Protocol 1 does not pretend the pulse is a position. |
| `gimbal-precise` | Digital servo or a motor with an encoder | Still accepts millidegrees. Stores the shorter period that pin allows. Uses capture samples to trim the pulse. The camera app sends the same datagram. |
| `lens-zoom` | Motor on the zoom ring | Allocates the zoom pin, stores that pin's period, and reads `zoom_milli` on `lens.command`. |

Selecting a device means naming that driver. The camera app asks the management client to bind `gimbal` to `mg996-2axis` 1.0.0, or to `gimbal-precise`, or to add `lens-zoom` on `lens`. The app never receives the binary. The management client downloads it the same way it downloads any signed image: URL, hash, inactive half, commit. The loader's extra checks for a driver are the binding name, the capability bits, and the protocol.

## Install and uninstall

Install of `mg996-2axis` onto an empty `gimbal` binding:

1. The camera app asks the management client for that driver name and version.
2. The server audits it, signs it against the device ABI, and checks that protocol 1 matches the camera app.
3. The device programs the `gimbal` slot and commits it.
4. Install remembers the driver's two `pwm` entries and writes no row. The loader passes a `Host` whose pin calls are live.
5. Management has called `reassign` for those indexes. The driver's first `poll` sees them leased, stores 20 ms, and opens `motion.command`. The camera app is still running.

Replace, when the operator or the app selects `gimbal-precise` while `mg996-2axis` is bound:

1. The kernel revokes the gimbal pin leases, stops their frames, and drives those pins to the catalog idle level.
2. The loader stops `mg996-2axis`, drops its grant and sockets.
3. The new half is committed and polled. `motion.command` opens again.
4. The camera app is not restarted. A `send` during the switch sees a closed socket, then an open one.

Uninstall of the gimbal driver:

1. The kernel stops the frame and revokes the leases. The driver's period is discarded. The driver is not asked to do this, including when its `poll` never returns.
2. The slot is tombstoned. Grant and sockets are dropped. The pins sit at the catalog idle level.
3. The camera app keeps running. The next command sees `motion.command` closed until a driver is bound again.
4. The zoom driver, if installed, is untouched. Its binding is `lens`.

The catalog idle is the electrical rest of the pin: low, high, or float. Float is a high-impedance input. The timer channel is stopped. After uninstall nothing generates a servo frame. An MG996 with no pulses stops holding its angle. Holding that angle with no driver installed would be another driver's job. Nothing in an app slot is holding the timer.

## How this differs from managing the camera app

| | Camera app | Gimbal or zoom driver |
|---|---|---|
| Slot | Its own, with a previous half | Its own, with a previous half |
| Download | Management client, signed image, hash, commit | The same path |
| Who asks | Operator, or a management command | The camera app, through the management client, or the operator |
| Header | `kind = app`, empty binding, capabilities 0 | `kind = driver`, binding `gimbal` or `lens`, PWM bit set |
| `Host` | Sockets, sleep, and the grant. An empty pin list leaves the pin calls null | Those, plus `pin_leased`, `set_period`, and `set_pulse` for the indexes in its pin list |
| How many | Several apps run together | One driver per binding. `gimbal` and `lens` run together. A second gimbal driver replaces the first |
| Uninstall | Tombstone, drop grant and sockets. Pin leases it never held stay as they are | Stop the frame, revoke the leases, then the same tombstone. The pins sit at the catalog idle level |
| Shared API | Opens `motion.command` and `lens.command` as a sender | Opens the socket for its binding as the receiver, at the same protocol |
| Kernel image | Unchanged | Unchanged. The timer interrupt is already in the kernel |

Deleting the camera app does not idle the gimbal and does not remove the driver. The driver keeps the last pulse until a new command arrives or the driver itself is uninstalled. Deleting the driver does not remove the camera app.
