---
phase: quick-261128-dtf
plan: 01
subsystem: launch-funnel
tags: [rust, gamelib-launch, single-flight, notification, golden-delta]
status: complete
requirements: ["quick:261128-dtf"]
commits: 2
plan_head_before: d40ae080f8db164f3271eada49088b9c3800aae2
plan_head_after: 0e2bead50806165a717e3674c3015d24a1859e0c
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/src/runner/error_handler.rs
    - src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
decisions:
  - "The non-Steam join notifies with the Steam dispatch's key, text and title shape; the notice races the join's wait (biased select), so it never holds the joiner past its leader."
---

# Phase quick-261128-dtf Plan 01: Non-Steam join shows the already-starting notice

A second Play of a non-Steam game that joins the launch in flight now shows the OS notification the Steam dispatch shows (`gamelib:steam.bridge.alreadyLaunching`, the manager's title), raced against the join's wait so it never delays the joiner.

## Commits

- `0d59b0a1c` feat: the notice, the tape UI in the rig, the second golden delta, three tests (5 paths)
- `0e2bead50` docs: todo moved `pending/` to `completed/` by `git mv`, with its Resolution

## Counts

| Test | PRE | POST |
|------|-----|------|
| `--test single_flight` | 15 | 18 |
| `--test funnel` | 18 | 18 |
| `--test stub_game` | 15 | 15 |
| `--test golden_error_handler` | 1 | 1 |
| `--lib funnel::` | 22 | 22 |

clippy `-D warnings` (1.99.1) and `cargo fmt --check` exit 0. Planning gates 12/12.

**RED** (rig, tests and delta added, `run.rs`/`error_handler.rs` untouched): `single_flight` 16 passed, 2 failed, exactly `golden_single_flight_compared_at_its_floor` and `a_joiner_is_told_the_game_is_already_starting`.

**Guard mutations** (each reverted): deleting `ui.notify` failed the floor test and the told-joiner test; awaiting the notice before the wait failed `a_joiner_whose_title_never_answers_still_ends_with_its_leader`; dropping the `gamelib:` prefix failed `a_joiner_is_told_the_game_is_already_starting`.

## Notes

- Rust shutdown contract: no spawn, task, timer or exit work added. The notice is a branch of a `tokio::select!` inside the joiner's own future, which already ends on the shutdown token through `FlightJoin::wait`.
- No recorded `expected/`, `cases.json` or `MANIFEST.json` byte changed; only `deltas.json` (now two keys, dte's pair-key delta kept).
- `FunnelRig::ctx` now delegates to the new `ctx_with` with an identity closure; the `funnel` replays are unchanged (18/18).
- Prettier: no `npx prettier --check` run, all five paths are `.rs` (no parser) or prettier-ignored.
- `graphify update .` ran (graphify-out is gitignored).

## Deviations from Plan

None - plan executed as written.

## Self-Check: PASSED

Both commits exist; the five-path commit holds only `deltas.json` among fixtures; the todo exists under `completed/` and not under `pending/`.
