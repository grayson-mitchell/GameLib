---
phase: quick-261205-dj5
plan: 01
subsystem: steam-launch
tags: [steam, stop, golden, rust]
status: complete
requires: []
provides:
  - "stop_inner answers failed when a termed pid outlives the grace but the rescan misses it"
affects:
  - src-tauri/crates/gamelib-steamlaunch (stop)
tech-stack:
  added: []
  patterns:
    - "documented golden deltas derived from the recording (stop/deltas.json + expected_case)"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json
    - .planning/todos/completed/2026-12-05-steam-stop-empty-rescan-after-grace-reports-stopped.md
decisions:
  - "A termed pid the rescan missed is reported (failed), never signalled: only a rescanned pid is force-ended"
  - "Pids the grace saw gone are not re-probed, keeping stop--posix-one-survivor-killed at 38 probes"
  - "One error message on posix and win32: the failure is the rescan's, not a signal's"
  - "Golden replay probe model: a stamp read of a pid the latest listing does not show is a probe"
metrics:
  duration: "~35 min"
  completed: 2026-12-05
actuals:
  tokens: 6400
  tasks: 3
  commits: 4  # measured from the ledger; 3 are this plan's, 7d7288a6b (quick 261205-dn0) landed on main concurrently
plan_head_before: 4b223a776be7a5b365570dcd56e8638a2cb2e527
plan_head_after: e15b320a04731f3aad4bdfce9afe0e178f3a69e2
---

# Quick 261205-dj5: Steam Stop reports failed when a pid outlives the grace but the rescan misses it

The stop's force step now gives each termed pid that the rescan did not list, and that the grace never saw exit, one
fresh stamp probe. If that pid is still alive with its first stamp, the stop answers
`failed: pids [N] still running after the grace, missing from the rescan` and does not send `done`. Before, it
answered `stopped` and sent `done`. This applies on posix and win32, and is pinned by two documented golden deltas.

## Commits

| Task | Commit | Subject |
|------|--------|---------|
| 1 (RED) | 5362a8f4f | test(quick-261205-dj5): expect a stop whose grace ends with a live pid the rescan missed to answer failed |
| 2 (GREEN) | 743043ac3 | fix(quick-261205-dj5): answer failed when a pid outlives the grace but the rescan misses it |
| 3 | e15b320a0 | docs(quick-261205-dj5): close the empty-rescan stop todo |

## What changed

- **`stop.rs`**: the `any_alive` closure became `probe_round(ctx, &termed, &mut gone)`, which is `Iterator::any`
  that also records the pids that answered dead. The TS probe count and order are unchanged. In the force step, a
  pid that is not in the rescan and not in `gone` gets `alive(ctx, target)`, and a live one goes into `missed`. The
  error parts (the 261205-u22 unreached text, then the missed text) are joined with `; ` into `StopOutcome::Failed`.
  The module doc and the `Failed` doc now record two deliberate divergences. The claim that "an empty rescan still
  reports stopped" is deleted. `Signal::` 2, `spawner.spawn` 1 (unchanged).
- **`golden_stop.rs`**: `World` gained `seed_spawns`, `spawned` and `listed`. A listing spawn with a `scan` replaces
  `listed`. `stamp_of` answers uncounted only when `!probing && listed.contains(pid)`; any other read is a probe.
  There are two new `DELTAS`, a `derive_missed_after_grace` derivation (every value is read from the recording, with
  asserts) and two named case tests.
- **`deltas.json`**: three sorted keys. The two new reasons name Quick 261205-dj5.

## Verification (measured)

- RED (5362a8f4f): only the two delta cases appear in problem lines. Each shows
  `probes recorded 22, the Rust probed 21`, plus outcome, emits and bus. `FAILED. 2 passed; 3 failed`.
- GREEN (743043ac3): `golden stop: compared 35 floor 35`, `ok. 5 passed; 0 failed`. Crate:
  `suites_ok=14 passed=121 failed=0`. `cargo fmt --check` and `clippy --all-targets -D warnings` are clean.
- Mutations (each restored with `git show HEAD:<path> >`, and porcelain was clean afterwards):
  M1 failed `stop--posix-one-survivor-killed ... probes recorded 38, the Rust probed 39`. M2 and M3 each failed both
  delta cases on `probes recorded 22, the Rust probed 21`.
- `pnpm -s planning-gates`: `12/12 planning gates passed.`
- Task 3 commit: the move is recorded as `A`/`D` under git's default 50% rename threshold, because the appended
  Resolution makes the file mostly new. With `-M20%` it shows as `R020` pending -> completed. Both paths were
  committed by name.
- Prettier: none of the touched paths has a parser (`.rs`) or is visible to it (`deltas.json`, `.planning`), so
  there is no prettier check; `cargo fmt --check` is the formatter check.

## Deviations from Plan

None. The plan was executed as written.

## Known Stubs

None.

## Not claimed

No live Stop on a Mac or on Windows.

## Self-Check: PASSED
