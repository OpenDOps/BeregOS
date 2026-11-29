# Microphone use example

Ten digital microphones sit on the H723 board. Each pair shares one data pin, and every microphone clock pin is wired to PE5. An image never sees those names. Management attaches a data pin to an index, one image starts the clock, and every attached image reads the same sliding window.

The pin rules are in [board management](architecture/board.md#pdm). This page is the concrete layout.

## Who is installed

| Image | What it does |
|---|---|
| `recorder` | Calls `pin_capture` on each leased data index. Reads the window and sends one datagram of samples. |
| `meter` | Reads the same windows. It does not have to be the image that started the clock. |

The kernel PDM path is in the kernel image. It is not downloaded. Each image lists `pdm` entries. Install attaches nothing. Management calls `reassign` with the catalog pin and the index. The image asks `pin_leased` and, for a leased index, reads `pin_sample`. It does not receive the pad, the alternate function, or the catalog id.

`board.toml` catalogs the pins. It does not name a product role. On the H723 file each data pin keeps a window of 20000 µs.

## The pairs

One data pin carries two microphones. They share the data line. One select pin sits at ground and the other at 3V3, so one microphone answers on the rising clock and the other on the falling clock. Slot 0 is the first entry in that pin's `mics` list. Slot 1 is the second.

| Pin | Pad | Function | Microphones | Clock from PE5 |
|---|---|---|---|---|
| `mic.clk` | PE5 | `SAI1_CK2` | the clock for all ten | This is the clock pin. It cannot be leased |
| `mic.d1` | PE6 | `SAI1_D1` | 1 and 2 | SAI1 generates this clock and samples this pin |
| `mic.d2` | PE4 | `SAI1_D2` | 3 and 4 | Same SAI1 clock |
| `mic.d3` | PF10 | `SAI1_D3` | 5 and 6 | Same SAI1 clock. The pin is A5 only while SB60 is open |
| `mic.d4` | PD6 | `SAI4_D1` | 7 and 8 | SAI4 cannot take `SAI1_CK2`. `pin_capture` returns `Unavailable` |
| `mic.d5` | PC7 | `DFSDM1_DATIN3` | 9 and 10 | DFSDM cannot take `SAI1_CK2`. `pin_capture` returns `Unavailable` |

`recorder` lists three `pdm` entries and is attached to `mic.d1`, `mic.d2`, and `mic.d3`. Microphones 7 through 10 stay silent until those data pins name a clock their own block can generate.

## What an image does

Management has attached `mic.d1` to index 0 of `recorder` and to index 0 of `meter`.

```rust
if pin_leased(0)? {
    pin_capture(0)?; // SAI1_CK2 starts. The row stores armed.
}

loop {
    let span = pin_sample(0, 0)?; // slot 0, microphone 1
    match span {
        Some(span) => audio.send(&span).await?,
        None => continue,
    }
}
```

`pin_sample` returns the samples after this image's cursor that the window still holds. `seq` is the place of the first sample in that span. The words stay valid until this image returns from the poll. A second call in the same poll, with nothing new, returns `None`.

`meter` is attached to the same pin and does not call `pin_capture`. Its `pin_capture` returns 0, the clock is already running, and the log gains no second record. Its cursor is its own. A read by `recorder` leaves `meter` where it was.

`pin_remove` on `recorder` drops that reader and leaves the clock running while `meter` remains. The last `pin_remove` stops `mic.d1` and, when no other data pin is armed, idles `mic.clk`.

## A sample that was not read

`mic.d1` keeps 20000 µs. `on_pdm` appends one sample per microphone. The samples are memory. They are not written to the storage map.

| Time | Window for microphone 1 | A reader that has not called `pin_sample` |
|---|---|---|
| 0 | sample 1000, at `seq` 0 | that sample |
| 10000 µs | 1000 and 1001 | both, starting at `seq` 0 |
| 20000 µs | 1000 has left. 1001 remains | 1001, at `seq` 1 |

1000 is not returned again. The clock keeps running. The service does not keep a copy for the reader who missed it. `seq` 1 is the hole: one sample was lost, and it cannot be recovered.

`recorder` and `meter` each learn that on their own cursor. One of them can have read 1000 at 10000 µs. The other, waiting until 20000 µs, receives only 1001.

## Why microphones 7 through 10 stay silent

This is RM0468, the reference manual for the STM32H723, Rev 3.

SAI1 can clock this board's first six microphones. Section 56.3 lists PDM on SAI1 for data lines `D[3:1]` and clocks `CK[2:1]`. Section 56.4.10 uses the PDM block with SAI_A in TDM master mode: the block builds the bitstream clock from that SAI's bit clock, drives it on `SAI_CK[m]`, and samples `SAI_D[n]` on that clock. PE5 is `SAI1_CK2`. PE6, PE4, and PF10 are `SAI1_D1`, `SAI1_D2`, and `SAI1_D3`. That is `mic.clk` with `mic.d1`, `mic.d2`, and `mic.d3`.

SAI4 has its own PDM block, on its own `D[3:1]` and `CK[2:1]` (the same table in section 56.3). `SAI_CK` is an output of that SAI (Table 444). The PDM enable sequence configures SAI_A as TDM master, which is the block that generates the clock. Table 445 lets SAI4 set `SYNCIN` to 0 and take SAI1's bit clock and frame sync, and that path is the synchronous subblock, the one that does not generate the clock. `mic.d4` is PD6, `SAI4_D1`. The microphone clock wire is still PE5. SAI4 does not sample that data line from `SAI1_CK2`.

DFSDM samples `DATINy` on `CKINy`, or on `CKOUT` and `CKOUT/2` (section 35.4.4, `SPICKSEL`). `CKOUTSRC` can divide the SAI1 kernel clock onto the `CKOUT` pin. That kernel clock is the SAI1 input clock in the RCC, not the `SAI1_CK2` pad, and the manual uses the internal source when the modulator is clocked from `CKOUT`. `mic.d5` is PC7, `DFSDM1_DATIN3`. These microphones are clocked from PE5. DFSDM has no selection that samples `DATIN3` on `SAI1_CK2`.

`pin_capture` on `mic.d4` or `mic.d5` returns `Unavailable`. The row stays unarmed. `mic.clk` is not started by that call. Arming either pair means giving that block a clock pin of its own and naming that pin as `clock`.

## Related

- [PDM](architecture/board.md#pdm)
- [Window](architecture/board.md#window)
- [NUCLEO-H723ZG](step5/stm32h723.board.toml)
- [Step 5 plan](step5/plan.md)
- [Peripheral simulations](architecture/peripheral-simulations.md)
