# Step 5 design issues

This page lists what an audit of [board management](../architecture/board.md) and the [step 5 plan](plan.md) found and has not fixed yet. [Remaining](remaining.md) is the settled list. This page is the open one. When an item is decided, the board page or the plan changes, and the item moves to the settled list in [remaining](remaining.md).

Each item says what is wrong, what has to be decided, the proposed fix, and the substep that may not start until it is decided.

## Fixed by this audit

- **Shared-timer fixture.** Both `tim4` channels on [host.board.toml](host.board.toml) now allow 20000 µs and 5000 µs, so `shared_timer_refuses_a_retune` tests the [Timer](../architecture/board.md#timer) rule and not the allowlist. `tim3.ch1` is the off-list pin in `driver_period_sets_the_frame`. `catalog_is_the_file` asserts the new periods and is green.
- **Capture depends on release.** Capture was 6.1 and is now 5.8a. It starts when 5.6 and 5.8 are green, because `kill_stops_the_clock` needs the kill release from 5.8.
- **Numbering.** Substeps are 5.1–5.17 plus 5.6b, 5.8a, and 5.8b. "Step N" with no point is always the main plan. The dependencies are one table in [Order](plan.md#order) and one column in [Status](plan.md#status).
- **Contract pages hold no plan state.** The board page shows the finished signature. The plan's [Fixtures](plan.md#fixtures) say what 5.2, 5.6, and 5.8a each land. "Before the map exists" text moved to the plan's [Order](plan.md#order). The stray "This is step 5" line is gone.

- **Rules with no gate.** Each now has one:

  | Rule | Gate |
  |---|---|
  | Null `out`, then the index range, on `pin_leased` | 5.3 `leased_checks_out_then_index` |
  | Null `out` on `pin_level`, `pin_period`, and `pin_sample` | 5.5 `listen_stores_one_level`, 5.6 `shared_timer_refuses_a_retune`, 5.8a `sample_stores_the_pair` |
  | A sample for a pin that is unleased, pwm, or output is dropped | 5.5 `sample_for_a_pin_not_listening_is_dropped` |
  | Uninstall, as distinct from kill | 5.8 `uninstall_forgets_the_pin_list` |
  | No `notify` for an image whose kill has started | 5.8 `kill_does_not_notify_the_dying_image`, through `Loader::set_prerelease_hook` |
  | The in-memory slot replace in 5.1–5.8 | 5.8 `replace_keeps_the_rows_in_memory`. 5.8 adds `replace(old, image)` as the stand-in for the step 6 slot commit |
  | Map open drops a value that does not decode, and a second value for the same image and index | 5.12 `open_drops_a_bad_key` |

- **A gate that checked nothing.** `board_files_match_the_modes` now compares timer shapes. The H723 shape equals the host shape. The ESP32 shape is four single-channel timers. The H723 `tim4` now allows 20000 µs and 5000 µs, so the retune refusal can fire on that board. The test in `bereg-services/tests/descriptor.rs` was rewritten to match and is green.
- **An ambiguous fixture.** The 5.5 image lists `gpio`, `pwm`, `gpio`. Index 1 is leased as `pwm` for the mode refusals, because the lease check comes before the mode check. Index 2 has no row, for the unleased refusals.
- **Overloaded gates.** `driver_period_sets_the_frame` is now four gates: `period_and_pulse_start_the_frame`, `off_list_period_is_refused`, `owner_switches_to_5ms`, and `allowlist_is_per_timer`. `empty_list_fills_the_pin_entries` calls all seven wrappers and requires `Unavailable` from each. Its fixture and test were updated and are green.
- **5.6 and 5.7 overlap.** 5.7's Adds now covers only how the frame and samples work with `schedule`, stacked calls, and an image already in its level queue.

## Open

Nothing in the plan is open. New findings go here.
