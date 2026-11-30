---
phase: quick-261128-acl
plan: 01
subsystem: engine-registry
tags: [rust, engine, registry, logging, steam-bridge, live-gate, run-sheet]
requires:
  - "87-61 the shell wires ShellEngineLog into build_ctx"
provides:
  - "one [Shell] info line per real engine-selection clear: Engine: <key> selection cleared (was <label>)"
  - "261128-acl-MAC-RUN-SHEET.md: operator Mac run sheet for owed live checks 56b-1, 56b-2, 56b-3, 56c-3"
affects:
  - src-tauri/crates/gamelib-engine/src/bottles/registry.rs
  - src-tauri/crates/gamelib-engine/src/lib.rs
  - src-tauri/crates/gamelib-engine/src/launch/step.rs
  - src-tauri/src/engine_dispatch.rs
key-files:
  modified:
    - src-tauri/crates/gamelib-engine/src/bottles/registry.rs
    - src-tauri/crates/gamelib-engine/src/lib.rs
    - src-tauri/crates/gamelib-engine/src/launch/step.rs
    - src-tauri/crates/gamelib-engine/src/tool_settings.rs
    - src-tauri/crates/gamelib-engine/tests/golden_launch.rs
    - src-tauri/crates/gamelib-engine/tests/golden_bottles.rs
    - src-tauri/src/engine_dispatch.rs
  created:
    - .planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md
decisions:
  - "The set side is unchanged: set_engine_selection_quiet already wrote Engine: <key> uses <label>; no second set line was added"
  - "Clear methods take the log first, mirroring the set methods; None writes nothing and still removes"
  - "TS-registry replays (golden_bottles, golden_launch registry-clear) pass None; golden_launch drops the Rust-only clear line with is_registry_clear_line"
metrics:
  tasks: 2
  files: 8
completed: 2026-11-28
status: complete
commits: 1
plan_head_before: 9705ff86f07ca6069e97eb4622fd8f95c290c626
plan_head_after: 5d835e04560a8e5f1244e09be05d14711099b0bd
actuals:
  tasks: 2
  commits: 1
---

# Phase quick-261128-acl Plan 01: engine registry logs each real selection clear, and the Mac run sheet Summary

The Rust engine registry now writes `Engine: <key> selection cleared (was <label>)` once per real clear, so a Steam Stop's `engine_selection_clear` reaches `gamelib.log` as an `[INFO]` `[Shell]` line, and the operator has a Mac run sheet for owed checks 56b-1, 56b-2, 56b-3 and 56c-3.

## What changed

**Task 1 (tracer, commit `5d835e045`).** `Registry::clear_engine_selection_quiet(log, key)` and `clear_engine_selection(log, key)` take the log first. A real removal writes one info line with the removed selection's `log_label()`; a clear of nothing writes nothing; a clear given no log still removes. The map guard is dropped before the line is written. The `engine_selection_clear` op, the launch refusal (`refuse`) and `end_engine_launch` pass `ctx.log`. Replays of TS registry ops (`golden_bottles`, `golden_launch` `registry-clear`) and unit tests that do not assert lines pass `None`. The set line was already there since 87-61 and is untouched.

**Task 2 (not committed, by instruction).** `261128-acl-MAC-RUN-SHEET.md` covers the four checks with preconditions, exact commands, expected lines quoted from source, the macOS log path and rotation, pass/fail/skip criteria and restore steps, and ends with four `### N.` UAT items (`expected:` inline, `result: pending`). The todo and `87-HUMAN-UAT.md` are byte-identical to HEAD.

## Tests: baseline and after (this Windows machine)

| Suite | Baseline | After |
|---|---|---|
| `-p gamelib-engine` | 169 lib + 24 + 9 passed | 174 lib + 24 + 9 passed |
| `-p gamelib-launch` | 158 lib + the integration binaries, all passed | identical counts per binary, all passed |
| `--bin gamelib-shell` | 1022 passed, 4 ignored, 0 failed | 1023 passed, 4 ignored, 0 failed |
| workspace `cargo check --all-targets` | finished, 3 test-target warnings in gamelib-shell | finished, same 3 warnings |
| `cargo fmt --check -p gamelib-engine`, `rustfmt --check engine_dispatch.rs` | not run at baseline | clean |

New tests: 5 registry tests and the extended op test in gamelib-engine (the op test now asserts exactly one clear line over two dispatches), and the shell test `the_selection_set_and_clear_lines_reach_gamelib_log_as_shell_info_lines`. It runs `build_ctx` plus a capturing `ShellEngineLog` into a real gamelib-log `Logger`, then reads the written `gamelib.log`: exactly two `Engine: 206060 ` lines, both `[INFO]` `[Shell]`, bodies byte-equal to the expected set and clear text (the redactor changed nothing), one clear line in the file. Red was observed first (the new signatures did not compile).

Baseline-red tests: none. No Windows-local failure appeared in these suites.

**Not verifiable on this machine.** `golden_launch.rs`, `golden_bottles.rs`, `bottle_removal.rs` and gamelib-wine's `tool_bottle_target.rs` are `#![cfg(unix)]`, so they compile out on Windows and ran neither at baseline nor after. A cross-check (`--target x86_64-unknown-linux-gnu`) is not possible here (only the msvc target is installed), and a temporary cfg removal failed on unrelated unix APIs before type-checking. The edits to those files were reviewed by eye and rustfmt-formatted; they are the signature updates and the filter. CI (ubuntu) is the first real run of `golden_launch`'s filtered comparison.

## Golden and line-list tests that needed the new line

- `golden_launch` (unix only): cases `fallback-toast-on-every-launch`, `deadline-cancel-by-end-launch` and `deadline-end-launch-without-arm` run `select` then `end`, so `end_engine_launch` now writes the Rust-only clear line. Treated by filter: `is_registry_clear_line` (next to `is_probe_noise`) drops lines starting `Engine: ` that contain ` selection cleared (was `, with a doc comment naming this quick task. No fixture JSON and no `deltas.json` changed.
- `golden_bottles` and `golden_launch` `registry-clear`: replay a TS op whose golden has no clear line; pass `None`.
- No hand-written expected-line list in the Windows-runnable suites differed.

## Quoted templates and source hit counts

Each fixed text quoted in the run sheet was grepped in the file it names (fixed-string, 1 hit each):

| Template | File | Hits |
|---|---|---|
| `Engine: {key} selection cleared (was {})` | `gamelib-engine/src/bottles/registry.rs` | 1 |
| `Engine: {key} uses {}` | `gamelib-engine/src/bottles/registry.rs` | 1 |
| `Engine: ${key} uses ${engineLogLabel(copy)}` | `steam/engine/engineSync.ts` | 1 |
| `engine switch for "{bottle_name}": {} -> {}` | `gamelib-engine/src/bottles/switch.rs` | 1 |
| `DRM launch cannot switch the bottle back to CrossOver (${prep.reason}: ${prep.detail}); not launching` | `steam/gameEngineDialogs.ts` | 1 |
| `drm setup: appId ... ready crossover=... client=... component=... runner=... valve=...` | `steam/bridge/drm/drmLaunchSetup.ts` | 1 |
| `Engine: CrossOver trial notice dismissed daysRemaining={days} trialEndDay={end} ok={ok}` | `gamelib-engine/src/state/notices.rs` | 1 |
| `[engine-notice] Buy CrossOver clicked runner=... appName=... daysRemaining=...` | `EngineNotices.tsx` | 1 |
| the no-CrossOver note body text | `EngineNotices.tsx` | 1 |
| `noCrossoverNoteDismissed`, `__timestamp.{key}` | `state/notices.rs` | 1 each |
| `GameLibSteamBridge-<appId>` | `bridge/sharedRedistInstall.ts` (comment) | 1 |

## HEAD path the run sheet describes

A Steam bridge built-in launch takes the TypeScript bridge path at HEAD: `gameLaunch.ts` to `launchBridgeGame` (`gameBridgeLaunchGate.ts`) to `fireBridgeWineLaunch` (`gameBridgeWineLaunch.ts`), cleared by `dropEngineSelection` through the `engine_selection_clear` op. The Rust funnel (`gamelib-launch/src/funnel/`, `end_engine_launch`) runs non-Steam Play (`launchrust/launcher.ts`). Both sites now log.

## Deviations from Plan

None. The plan was executed as written; one small addition inside Task 1's remit: the pinned-clear unit test uses `FakeHome` for its two binary stubs.

## Points the run sheet leaves open

- 56b-2 DRM half needs a title that is naturally SteamStub (Grim Dawn 219990, Raft 648800 and Ranch Simulator 1119730 are named); GameLib cannot put a title into DRM mode. With none, it is scored skipped.
- 56b-2 install half has no known cheap trigger (an install over an existing per-game bottle); likely skipped.
- The `__timestamp` on-disk nesting for the notices file and the `steam_metadata.json` shape (used by the DRM-candidate one-liner) are described from code, not observed; the sheet tells the operator to print the real file and record what is there.
- 56b-1 assumes the `[Shell]` set line is written on every Steam bridge launch (`prepareBottle` always sends `registerSelection: true`); if the bottle needs no switch and the line is absent, the sheet scores FAIL and asks for the line list, so that outcome would need investigation.
- 56b-3 cannot isolate the synchronous lookup from the asynchronous Spotlight lookup; the sheet states the limit and uses the process paths as the proof of where CrossOver ran from.
- The wait after Stop for the clear line (up to 2 minutes of 10 s polls) is an operator-side bound, not a measured one.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: commit `5d835e045` (`git log`)
- FOUND: the seven modified Rust files and `261128-acl-MAC-RUN-SHEET.md`
- Task 2 verify chain printed `VERIFY_OK`; todo and `87-HUMAN-UAT.md` unchanged
