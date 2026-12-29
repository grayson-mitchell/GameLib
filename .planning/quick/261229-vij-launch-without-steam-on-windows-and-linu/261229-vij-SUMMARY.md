---
phase: quick-261229-vij
plan: 01
subsystem: steam-launch
status: complete
tags: [steam, launch-without-steam, windows, linux, proton, elf]
requires: []
provides:
  - Launch without Steam verdict and launch on Windows and Linux (native and Proton)
affects: [gamelib-steamlaunch, gamelib-steambridge, gamelib-app, settings]
key-files:
  created:
    - src-tauri/crates/gamelib-steamlaunch/src/installed.rs
    - src-tauri/crates/gamelib-steamlaunch/src/elf.rs
    - src-tauri/crates/gamelib-steamlaunch/src/proton.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs
    - .planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
    - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
    - src-tauri/crates/gamelib-steamlaunch/src/macho.rs
    - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
    - src/frontend/screens/Settings/sections/GamesSettings/index.tsx
key-decisions:
  - A Windows game on Linux runs only in the prefix Steam made, under the Proton its own config_info names.
  - The install type on Linux is what is on disk; a native build wins over a Windows one.
  - On Linux a steam-drm answer and every route-unsupported answer are not cached.
actuals:
  tokens: 47724
  tasks: 3
  commits: 5
# first-parent, no merges: main was merged into the branch between the third and fourth.
commits: 5
plan_head_before: 47ddfd1fd23d5a9d06aad38cd0034c2e2d7bd80e
plan_head_after: a329c45b8b5d3c8c6735accf8abe62db908492b3
completed: 2026-12-29
---

# Quick 261229-vij: Launch without Steam on Windows and Linux Summary

Launch without Steam now has a verdict and a launch for a Windows game on Windows, a native Linux game, and a Windows game on Linux in
Steam's own prefix and Proton. **Nothing has run on Windows or Linux.** Everything was tested on a Mac with stand-ins; the live checks are
in `.planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md`.

## Commits

| Task | Commit | What |
| --- | --- | --- |
| 1 | 419599b470 | Windows arm, elevation hand-off to Steam, Steam card gated by store |
| 2 | c294e96906 | Native Linux arm, bounded ELF reader, amended recorded case |
| 3 | b5ba2c504b | Proton arm, docs, todo closed, live checks filed |
| review | 81b6a07d66 | WR-01 to WR-05 |
| review | a329c45b8b | steambridge tests compile for Windows |

## Review fixes (261229-vij-REVIEW.md)

Two further commits, after main was merged into the branch at 4bff6f611e. Each fix had a failing test first.

| Finding | Fix |
| --- | --- |
| WR-01 | Among entries that fit the system: by type, then tagged before untagged, then 64-bit first. |
| WR-02 | On Linux, `UserConfig.platform_override_source` = `windows` in the game's appmanifest skips the native arm. The cached buildid is marked, so a record made in either state is not answered in the other. |
| WR-03 | No setting stands in for a recorded client folder that is gone: no plan. |
| WR-04 | The game, the recorded Proton and the recorded client folder must all lie under a Flatpak Steam's folder, or none. |
| WR-05 | An `unknown` verdict is cached only for a `#!` native binary or a `.bat`/`.cmd` entry, and answered only for the three new kinds. |
| IN-01 | Accepted, no change. |

The Windows compile error of deviation 1 below is fixed: `head_scripts.rs` is now `#![cfg(unix)]`, like the other users of the head rig.

Results on the final tree:

| Check | Result |
| --- | --- |
| Tests of steamlaunch, steambridge, gamelib-app | 2512 passed, 0 failed |
| shell `steamlaunch_dispatch` | 36 passed |
| Windows gnu cross-check, three crates, `--tests` (no longer narrowed) | no warnings |
| Linux gnu cross-check, three crates, `--tests` | no warnings |
| fmt, clippy `-D warnings` | clean |
| Read-only source gate | passed |

The table below is from before the review fixes.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p gamelib-steamlaunch` (final tree) | 388 passed, 0 failed |
| `cargo test -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app` | passed (before the last two test-only `cfg(unix)` gates) |
| `direct_hosts` | 27 passed |
| shell `steamlaunch_dispatch` | 36 passed |
| Frontend jest, the 4 files in the plan | 50 passed (Task 1; no TS changed after) |
| `pnpm codecheck`, prettier on the 6 TS files | passed (Task 1) |
| `cargo fmt --check` | clean |
| `cargo +1.99.1 clippy -D warnings`, three crates, all targets | passed |
| Linux gnu cross-check, three crates, `--tests` | no warnings |
| Windows gnu cross-check | no warnings, narrowed: see below |
| Read-only source gate on the three new modules | passed |
| `impossible off macOS` in `direct.rs` | 0 matches |
| `pnpm planning-gates` | 12/12 passed |
| `Cargo.lock` and manifests | unchanged |
| `pnpm exec vite build` | run once, so the shell test build had its `build/` resource |

Not run: `graphify update` (this worktree has no `graphify-out`); any run on Windows or Linux; the frontend suite as a whole.

## Deviations from Plan

1. **[Rule 3] Windows cross-check narrowed.** `--tests -p gamelib-steambridge` fails for Windows with E0432,
   `unresolved import crate::common::overlay_steps::seed_clone_tree` in `crates/gamelib-steambridge/tests/head_rig/mod.rs`. The function is
   `#[cfg(unix)]`; the test target came with 8f84b6b666 (261229-txd), so this predates the task and was left alone. Checked instead:
   `--tests -p gamelib-steamlaunch -p gamelib-app` and `--lib -p gamelib-steambridge`. CI's Windows leg is likely to fail on it.
2. **[Rule 3] `prod.rs` changed, which the plan did not list.** The PE probe bodies became `pub(crate)` functions that the bridge and the
   new arm both call.
3. **[Rule 1] One golden word changed.** `gamelib-app` `verdict-reply-unknown-kind.json` used `windows` as its unknown kind; `windows` is
   now a real kind, so the word is `wine`. The assertion is the same.
4. **Commit attribution differs between commits.** Tasks 1 and 2 name Claude Opus 5.6, as the dispatch asked; Task 3 names Claude
   Sonnet 5.6, following the session's later attribution instruction and the model that made it. The two review-fix commits name
   Sonnet 5.6 for the same reason.

## Known limits

- Proton's per-game workarounds do not apply without an app id (D-04). For a game that has one, Proton may refresh the prefix when launches
  alternate between Steam and GameLib.
- Prefixes of Proton 5.0 and older go through Steam.
- A Proton game cannot be stopped from a GameLib that was killed and started again.
- Native Linux games run without Steam's runtime; one that misses a library ends at once and gets the offer to play with Steam.
- On Linux, when the launch entry cannot be read (offline and nothing cached), the install type is unknown: the toggle shows with the
  warning, also for a Windows game with no prefix, and Play goes to Steam.
- A game run with no container (a Proton that requires no runtime) whose child opens a session of its own outlives Stop and the end watch
  (T-261229vij-09, accepted).
- Proton's start and end count towards the 15 second early-exit window.
- A Flatpak Steam library outside `.var/app/com.valvesoftware.Steam` cannot be told apart by its path (WR-04).
- `platform_override_source` is a key name from knowledge of Steam; it has not been seen on a real forced install here.

## Known Stubs

None.

## Self-Check: PASSED

The five commits are ancestors of HEAD, and the created files and the moved todo exist.
