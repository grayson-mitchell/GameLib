---
phase: quick-261223-ib9
plan: 01
subsystem: steam-bridge
tags: [steam-bridge, review-findings, placement, helper, shell]
requires: []
provides:
  - "Nine Info findings from the 95 and 96 code reviews fixed, both disposition ledgers closed"
key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/notices/deltas.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/place/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/head/engine.rs
    - src-tauri/crates/gamelib-steambridge/src/head/notices.rs
    - src-tauri/crates/gamelib-steambridge/src/place.rs
    - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
    - src-tauri/crates/gamelib-steambridge/src/prod.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/spawn.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/ready.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/lines.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/ops.rs
    - src-tauri/src/steambridge_dispatch.rs
key-decisions:
  - "96 IN-08: the word helper:helper-missing still marks the bridge failed and sends the setup notice (reason unreachable, fallback offered); every other rejected word stays silent"
  - "95 IN-04: the quit check is asked once before a runtime-loaded batch, never inside it"
metrics:
  completed: 2026-12-23
actuals:
  tokens: 20400
  tasks: 3
  commits: 5
commits: 5
plan_head_before: 147f34d5d3ab8e4a7c94a6b6f380e00bd4bf8abf
plan_head_after: f77351239e39a9318419bba29e43e6b8ab57d335
status: complete
---

# Quick 261223-ib9: Nine open Info review findings from Phases 95 and 96 Summary

A busy bridge bottle now says another game is running instead of telling the player to reinstall; placement batches finish
whole, placement errors and the pin log name no path, and the helper's missing-file, shutdown, line-cap, appId and notice
lock findings are closed. Both ledgers read `open: 0` (17 and 12 rows).

## Commits

| Commit | Findings |
| ------ | -------- |
| `b16d25b327` | 95 IN-05 |
| `52e31237b4` | 95 IN-04, IN-03 |
| `4849658def` | 96 IN-08, IN-07, IN-06, IN-04 |
| `4ad440476e` | 96 IN-03, IN-05 |
| `f77351239e` | both ledgers |

Merge this branch; do not squash or cherry-pick, because the ledgers cite the hashes.

## 96 IN-08: the player keeps the notice

A helper file that is not there now answers `helper:helper-missing` from the production spawner. Before, it surfaced as
`unreachable`, which marked the bridge failed and showed the setup notice. A bare rejected word is silent, so
`session/launch.rs` handles exactly this word: it logs it at warn, marks the app bridge-failed, sends one
`steamBridgeSetupRequired` frame (`unreachable`, fallback available) and refuses. The frontend is unchanged.

- This also covers a build with no helper path at all (`helper_path` is `None`). That case was silent before and now
  shows the notice.
- Other callers of the ensure answer: none found. The bridged session launch is the only production consumer. The
  `steambridge_helper_ensure` op has no caller in `src/`, and the DRM launch and install flows never ensure the helper.

## Tests seen failing before their fix

- Each new behaviour test failed for its stated reason before the fix.
- `a_quit_before_a_runtime_loaded_batch_writes_nothing` passed under the old per-dll check, as expected. It was seen
  failing (`PlacedMiss`) with that check removed and the new caller check not yet added.
- The `deltas.json` set tests were written together with their files.
- IN-04 (95) and the two shell findings needed a behaviour-preserving extraction first, so their tests could be written.

## Verification

| Check | Result |
| ----- | ------ |
| `cargo test -p gamelib-steambridge --no-fail-fast` | 90 targets, 1752 passed, **1 failed** (pre-existing, below) |
| `cargo test --bin gamelib-shell steambridge_dispatch` | 85 passed, 0 failed |
| `cargo fmt ... --check` (both packages) | clean |
| `cargo clippy --keep-going ... --all-targets` | no hit in `gamelib-steambridge` or `steambridge_dispatch.rs`; exits 101 on `single_instance/macos_launch_url.rs:200` (`erasing_op`), a file these commits do not touch |
| jest, the 14 named suites | 887 passed, 1 failed (`game_control_native.rs:527`, as planned), once the steambridge CLI was built |
| ledger script, scope check, recordings check | `ledgers ok`, `scope ok`, only `deltas.json` files changed |

Prettier omitted as the plan says: the written `.planning` and fixture paths are prettier-ignored.

## Pre-existing failure the plan did not list

`golden_orchestrate_install::every_install_golden_replays_exactly` fails on case `op-panics` (`driver dones 1 != 0`, one
extra `done` status frame). It fails the same way on an export of the base commit `147f34d5d3`. It comes from
`f3a3c154c4` (95.2 IN-02, "send the done on the install panic word too"), which changed `orchestrate/install.rs` without a
`bridge_install/deltas.json` entry. Not fixed here: it is outside this plan.

## Deviations from Plan

**1. [Rule 3 - Blocking] Shell build needed two bundled resources.** `vite build` and `build:sidecar-sea` were not
enough: the build script also wants `build/bin/x64/win32/EpicGamesLauncher.exe` and `GalaxyCommunication.exe`. Empty
placeholders were created there (gitignored, this worktree only).

**2. [Rule 3 - Blocking] Two jest tests skipped without the CLI binary.** `gamelib-steambridge-cli` was built into the
scratchpad target directory and jest was run with `CARGO_TARGET_DIR` pointing at it.

**3. `CARGO_TARGET_DIR`** was set to a scratchpad directory, as the dispatch said, not left unset as the plan says.

**4. The pin log format strings** moved into `pin_wait_line`, so the `shellLogCategoryOnly` source gate no longer sees
them. The new Rust test holds the no-path rule.

## Noted, not changed

`orchestrate/install.rs`, `bottled/launch.rs` and `bottled/provision.rs` still quote a raw appId or bottle name in their
own refusals. 95 IN-03 was about the placement texts only.

## Not covered

No live launch was made. The bottle-busy dialog and the missing-helper refusal are proved by tests only.
`graphify update .` was not run (the worktree has no `graphify-out/`).

## Self-Check: PASSED

The five commits are ancestors of HEAD and both new `deltas.json` files exist.
