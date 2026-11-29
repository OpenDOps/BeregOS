# Step 5 design issues

This page lists what an audit of [board management](../architecture/board.md) and the [step 5 plan](plan.md) found and has not fixed yet. [Remaining](remaining.md) is the settled list. This page is the open one. When an item is decided, the board page or the plan changes, and the item moves to the settled list in [remaining](remaining.md).

Each item says what is wrong, what has to be decided, the proposed fix, and the substep that may not start until it is decided.

## Fixed by this audit

- **Shared-timer fixture.** Both `tim4` channels on [host.board.toml](host.board.toml) now allow 20000 µs and 5000 µs, so `shared_timer_refuses_a_retune` tests the [Timer](../architecture/board.md#timer) rule and not the allowlist. `tim3.ch1` is the off-list pin in `driver_period_sets_the_frame`. `catalog_is_the_file` asserts the new periods and is green.
- **Capture depends on release.** Capture was 6.1 and is now 5.8a. It starts when 5.6 and 5.8 are green, because `kill_stops_the_clock` needs the kill release from 5.8.
- **Numbering.** Substeps are 5.1–5.12 plus 5.8a and 5.8b. "Step N" with no point is always the main plan. The dependencies are one table in [Order](plan.md#order) and one column in [Status](plan.md#status).
- **Contract pages hold no plan state.** The board page shows the finished signature. The plan's [Fixtures](plan.md#fixtures) say what 5.2, 5.6, and 5.8a each land. "Before the map exists" text moved to the plan's [Order](plan.md#order). The stray "This is step 5" line is gone.

## Decide before a substep starts

| # | Item | Decide before |
|---|---|---|
| D2 | [Phase of a shared timer](#d2-phase-of-a-shared-timer) | 5.6 |
| D8 | [The PDM model](#d8-the-pdm-model) | 5.8a |
| D10 | [IO puts wear the flash](#d10-io-puts-wear-the-flash) | 5.9 |

### D2. Phase of a shared timer

**Settled.** The origin belongs to the timer. The row keeps the pulse and the shared period. `shared_timer_shares_the_phase` covers the late start: `tim4.ch4` at 1500 µs and `tim4.ch3` at 800 µs, started 7 ms apart, both go high at 20000, 40000, and 60000. `schedule_edge` on a pin clears that pin's hardware pulse. A sibling keeps its pulse and the timer origin.

**Open.** `pin_restart` and a changed period set the timer origin when that channel is the one running. Either call, while a sibling channel on that timer has a pulse, is not specified. The late-start gate does not say what restart does to the sibling. Decide that before 5.6 writes the frame.

### D8. The PDM model

**Problem.**
- `on_pdm` delivers one `u32` per call, the service keeps the latest value per slot, and each sample can append the image. A real PDM stream is decimated to PCM at 16 kHz or more. Latest-value delivery loses audio.
- The H723 file routes every clock to PE5 (SAI1_CK2), but `mic.d4` is SAI4 and `mic.d5` is DFSDM. Check against the reference manual that those blocks can be clocked from SAI1_CK2.

**Proposed.** Either state on the board page that 5.8a is plumbing and moves single samples only, and put streaming in [remaining](remaining.md), or design a buffer delivered through `lend`. Appending that buffer call does not raise `ABI_VERSION`.

### D10. IO puts wear the flash

**Problem.** From 5.9, every successful `pin_set_level`, `pin_listen`, `pin_set_period`, `pin_set_pulse`, and `pin_capture` is a durable put. A 50 Hz servo loop writes 50 puts a second. A bit-banged gpio writes thousands. The H723 file uses `compact` with 128 KB sectors and is rated for about 10k cycles, so the flash wears out in hours.

**Options.**
- Persist only the binding (image, index, mode). IO is memory. A reload restores leases at idle.
- Persist the binding plus the boot-relevant IO: gpio direction and level, the pwm period, armed. The pulse is never persisted, and a restored frame needs a new pulse.
- Persist IO only on an explicit `pin_commit(index)`. That adds an entry. Appending an entry does not raise `ABI_VERSION`.

**Proposed.** The second option, plus a write-rate rule: the service puts a key only when its persisted fields change. `load_restores_the_binding_and_the_io` and `replace_keeps_the_rows` then expect no frame until the pulse is stored again. If restoring the frame after a reset is a product need, take the third option.

**Gate to add in 5.9.** `pulse_store_puts_nothing`. 100 pulse stores change the map's write count by 0.

## Contract text that is missing

These need wording on the board page, not a decision.

- **One Port section.** The port calls are spread across GPIO, PWM, and PDM. Write the full list in one place: `drive_level(pin, level, t)`, `drive_idle(pin, t)`, `set_input(pin, t)`, `arm_frame(pin, period, pulse, origin)`, `disarm_frame(pin, t)`, `arm_pdm(pin, t)`, `disarm_pdm(pin, t)`, and the callbacks `on_input(pin, level)` and `on_pdm(pin, mic, sample)`. Release idles the pin before the delete. The list has no `disarm_frame`.
- **The host log schema.** Every gate asserts on the log, and the log has no type. Define `enum LogRecord { Level { pin, level, t }, Idle { pin, t }, Input { pin, t }, PdmRun { clock, data, t }, PdmStop { pin, t } }`. A gate then compares an exact sequence.
- **Repeated calls.** Say what happens for `pin_capture` on an armed index, `pin_listen` while already listening (is the held sample kept?), and `on_input` or `on_pdm` for a pin that is unleased, is output, or is not armed. A `pin_set_period` of the stored value is already settled: it returns `0` and leaves the origin. Proposed for the rest: a repeated call returns `0` and changes nothing, and a sample for a pin that is not listening or not armed is dropped.
- **Image id before step 6.** The board page says the id becomes the slot from step 6 on. For step 5 it is the kernel's install handle. Say so.
- **Lost edges.** Listen keeps only the latest level. Say that changes between two polls are lost. That is fine for a button and wrong for an encoder.
- **Header layout.** `AppHeader` has a `u16` before a pointer, and the pointer is 64-bit on the host cdylib and 32-bit on Cortex-M and Xtensa. Add explicit padding fields and per-target `const` asserts on the offsets.

## Structure of the board page

- **One precondition chain.** The section prose, the Entry table, the Row IO table, and the Calls table each restate the preconditions, and the copies have drifted. Calls omits "index outside the list" for `pin_level` and `pin_listen`, and null `out` for `pin_sample`. Write the chain once: every index call checks a non-null `out`, then the index range, then the lease, then the mode, then the call's own checks. The first failure returns its `PinError` with no side effect, no log record, and no row change. The Calls table then lists only each call's own checks and effects, and it is the one table that rules.
- **One state table.** Merge Entry's state table and Row's IO table into one table with the columns state, stored IO, electrical output, and kept after reboot.
- **A glossary.** "Descriptor" means both `board.toml` and the image's pin list ("forget the descriptor"). "Lease", "bind", "row", and "attach" are used as near-synonyms. Fix the terms: catalog, pin list, entry, index, row, leased, published value. Use "attach" only for `reassign`.
- **One wake primitive.** The GPIO section carries a dense paragraph of scheduler rules, and PDM points back to it. Define `notify(image)` once, as an idempotent operation in [process management](../architecture/process.md). GPIO and PDM samples call it. The frame handler never does.
## Gaps in the plan

- **Rules with no gate.** Build a table of section → gates. Today these rules have none:
  - null `out` on `pin_leased`
  - uninstall, as distinct from kill
  - "the handler does not append an image whose kill has started"
  - the in-memory slot replace in 5.1–5.8
  - deletion at map open of a value that does not decode, and of a second value for the same image and index
  - `on_input` for a pin that is not listening
- **Gates that check nothing.** `board_files_match_the_modes` asserts that every pwm pin lists `pwm` and that its timer allows the periods in the catalog, which is true by definition. Proposed: compare timer topology. Each PCB file has one single-channel timer with {20000, 5000}, one timer shared by two channels, and one more single-channel timer, the same shape as the host file, including that shared timer's periods.
- **An ambiguous fixture.** 5.5 leaves a pwm index "without a row or attaches it separately". Pick one.
- **Overloaded gates.** `driver_period_sets_the_frame` asserts five things. Split it into the frame, the off-list period, the 5 ms period, and the second image. `empty_list_fills_the_pin_entries` calls four of the seven wrappers. Call all seven.
- **5.6 and 5.7 overlap.** 5.6 already asserts that the frame does not poll the image, and 5.5's `listen_stores_one_level` already covers the append. Reword 5.7's Adds as "the frame and samples work with `schedule` and stacked calls".

## Follow-ups from this audit's edits

- [Platform API](../architecture/platform-api.md) and [architecture](../architecture.md) still say seven pin entries. The board page shows the finished signature, ten pin entries at `ABI_VERSION` 4, including `pin_restart`. 5.8b reconciles the other pages once 5.8a lands. Until then they describe the code, and the board page describes the target.
- The step 2, 3, and 4 plans still number substeps 1, 2, 3, and their test files say "Step 3 substep 8". Only step 5 had a substep number that collided with a main-plan step. Either rename the others to the `N.M` form for consistency, or leave them and say so in [Order](plan.md#order).
- Test-file comments for step 5 (`bereg-kernel/tests/pins.rs`, `image.rs`, and `bereg-services/tests/descriptor.rs`) say "Step 5 … gates". When 5.3 and later add files, use the `5.N` form in the first line.
