# Peripheral simulations

A test can put a virtual device on the far side of a catalog pin. The device is a crate that test includes. The kernel image does not link it, and an app still imports only `bereg-api`. The PCB file stays the board descriptor. A second file, read by the test, names which device sits on which pin.

The pin rules stay in [board management](board.md). This page is the test devices and the files that connect them.

## Devices

| Device | Crate | Pins | What the test observes |
|---|---|---|---|
| MG996 servo | `bereg-sim-mg996` | One `pwm` pin | The angle of the pulse the frame just completed |
| PDM microphone | `bereg-sim-mic` | One clock pin and one data pin | The window, decoded back to the audio file that was scheduled |

The servo is the MG996 in [gimbal and zoom](../app-design-example.md). The microphone is a data pin on the H723 table, as in [microphones](../mics-use-example.md).

## Device descriptor

The test passes one device file. A row names the device and the catalog pins it uses. A pin id that is not in the linked board table is refused, and that row is not attached. A second device on a pin that already has one is refused.

```toml
[[device]]
kind = "mg996"
pin = "tim1.ch1"

[[device]]
kind = "pdm-mic"
clock = "mic.clk"
data = "mic.d1"
schedule = "clips.toml"
```

`kind` is `mg996` or `pdm-mic`. `pin` is the pwm pin the servo watches. `clock` and `data` are the pins the microphone drives. `schedule` is the input file for that microphone.

## Input schedule

A microphone schedule names audio files and the host-clock time each one starts. `mic` is the catalog microphone number, the same number `on_pdm` receives. `start_us` is microseconds on the host clock.

```toml
[[clip]]
file = "tone.wav"
mic = 1
start_us = 0

[[clip]]
file = "quiet.wav"
mic = 1
start_us = 20000
```

The file is 16-bit PCM WAV, one channel. The sample period is the one in the file header. The virtual microphone drives the data pin with one level per file sample, on that microphone's edge of the clock. The host port delivers `on_pdm` from those levels. `pin_sample` is the decode. The span is the file samples whose times are still inside the pin's `window_us`.

## Servo

`bereg-sim-mg996` reads the host log on its pin. A `Level` high and the `Idle` one pulse later are one completed pulse. The angle is that width, mapped in a straight line from 1000 µs at 0° to 2000 µs at 180°. A width of 1500 µs is 90°. A width outside that range stays at the nearer end. After each completed pulse the crate reports that angle. After the pin is idle it reports that the servo is not holding.

## Microphone

`bereg-sim-mic` plays the schedule on the host clock. A clip starts at `start_us` and runs for the length of the file. Capture appends each delivered sample to the window for `window_us`, as in [Window](board.md#window).

A reader that does not take a sample before it leaves the window has lost it. The decoded span does not contain it. A second image attached to the same data pin decodes its own cursor. One image's read leaves the other cursor where it was.

`mic.d4` and `mic.d5` are not played. SAI4 and DFSDM cannot take `SAI1_CK2`, as [microphones](../mics-use-example.md) records. A device row that names either pin is refused.

## Crates

`bereg-sim-mg996` and `bereg-sim-mic` are workspace crates. A test depends on the one it exercises. The kernel image, `bereg-api`, and an installed app do not depend on them. The [step 5 plan](../step5/plan.md#substep-513-device-file) adds them in order: the device file, the servo angle, the clip file, the pin signals, and the decode.

## Related

- [Board management](board.md)
- [Window](board.md#window)
- [PDM](board.md#pdm)
- [Gimbal and zoom](../app-design-example.md)
- [Microphones](../mics-use-example.md)
- [Step 5 plan](../step5/plan.md#substep-513-device-file)
