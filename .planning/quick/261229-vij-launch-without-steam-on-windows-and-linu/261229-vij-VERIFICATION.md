---
phase: quick-261229-vij
verified: 2026-12-29T10:40:00Z
status: human_needed
score: 8/9 must-haves verified
covered_files:
  - ".planning/quick/261229-vij-launch-without-steam-on-windows-and-linu/261229-vij-PLAN.md"
  - ".planning/quick/261229-vij-launch-without-steam-on-windows-and-linu/261229-vij-SUMMARY.md"
  - "src-tauri/crates/gamelib-app/src/steam_actions.rs"
  - "src-tauri/crates/gamelib-app/tests/fixtures/golden/steam_actions/verdict-reply-unknown-kind.json"
  - "src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs"
  - "src-tauri/crates/gamelib-steambridge/src/launch_exe.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/ctx.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/direct.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/elf.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/installed.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/lib.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/macho.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/play.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/prod.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/proton.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/scripts.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/stop.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/watch.rs"
  - "src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs"
  - "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json"
  - "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--host-unsupported-linux.json"
  - "src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs"
  - "src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs"
  - "src-tauri/src/steamlaunch_dispatch.rs"
  - "src/common/types.ts"
  - "src/common/types/steam.ts"
  - "src/frontend/screens/Settings/components/__tests__/LaunchWithoutSteam.test.tsx"
  - "src/frontend/screens/Settings/sections/GamesSettings/__tests__/enginePlacement.test.ts"
  - "src/frontend/screens/Settings/sections/GamesSettings/__tests__/runAdvancedTabs.test.ts"
  - "src/frontend/screens/Settings/sections/GamesSettings/index.tsx"
covered_digest: "v4:sha256:efaef69e6d5d9ad6c416479c80c41123cc770bf7374c35bc407f7fa61992e504"
behavior_unverified: 1
overrides_applied: 0
behavior_unverified_items:
  - truth: "On Windows, Stop ends a game started without Steam"
    test: "Start a game without Steam on Windows, then press Stop"
    expected: "The whole game tree ends, GameLib shows it as not playing, and no early-exit offer appears"
    why_human: "The new tests only simulate an exit flagged killed_by_us; no test calls Stop on a run of a new kind, and the Windows Game Job cannot run here"
human_verification:
  - test: "Run checks 1 to 3 of .planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md (Windows)"
    expected: "Game starts with Steam closed; Stop and in-game quit are both seen; an administrator exe goes through Steam"
    why_human: "Needs real Windows"
  - test: "Run checks 4 to 8 (Linux native and Proton, second library, then a Steam launch of the same prefix)"
    expected: "As written in the todo; no process left after Stop; Steam's prefix is not set up again"
    why_human: "Needs real Linux, Steam and Proton; config_info and toolmanifest.vdf are only stand-ins here"
  - test: "Run checks 9 to 13 (DRM toggle, early exit, Steam takeover, scripts, no empty card)"
    expected: "As written in the todo, on both systems"
    why_human: "Real games, real Steam takeover and visual check"
  - test: "Run check 14 (macOS Mac game and bridge game)"
    expected: "Both still start without Steam"
    why_human: "Live launch; recorded cases pass"
---

# Quick 261229-vij Verification Report

**Goal:** "Launch without Steam" works on Windows (Windows games) and Linux (native games, and Windows games through Steam's own prefix and Proton), macOS unchanged.
**Status:** human_needed
**Re-verification:** No

The code for the goal is present, wired and passes its tests with stand-ins. Nothing has run on Windows or Linux.

## Observable Truths

| # | Truth | Status | Evidence |
| - | ----- | ------ | -------- |
| 1 | Windows: Play starts the game's exe; Stop and own exit end the run | PRESENT_BEHAVIOR_UNVERIFIED | `installed::verdict`/`launch` to `start_direct` to `FunnelDirectGames`; `before_bridge` calls `kill_tracked(steam-direct)` with no host gate. Launch and exit tested; Stop only simulated |
| 2 | Linux: native binary; Windows game in Steam's prefix with its Proton | VERIFIED (stand-ins) | `a_native_linux_game_starts_its_own_binary`, `a_windows_game_runs_under_the_proton_of_its_prefix`, `the_built_command_really_runs_through_the_runtime_and_proton` |
| 3 | No prefix, Proton or runtime: plays through Steam, no toggle | VERIFIED | `proton::plan` asked on each question and at launch; `route-unsupported` not cached; component hides it |
| 4 | Steam DRM disabled on every system; Steam API or unreadable warns | VERIFIED | shared `judge_exe`; ELF arm; tests pass. See the offline note below |
| 5 | Administrator exe goes to Steam | VERIFIED | os error 740 to `ViaSteam`; `ProcGameSpawner` keeps the raw code |
| 6 | Steam card on every system, never empty (D-08) | VERIFIED | gate `isSteamTitle`; `index.scss` hides a title-only card; overlay control is eligible only from the macOS bridge head |
| 7 | Before and after scripts around each new launch (D-09) | VERIFIED | tests assert both; Proton passes the prefix |
| 8 | Early exit offers Steam; takeover reported (D-06) | VERIFIED | tests on the `win32` rig; the Linux path is the same code using the RunningAppID poller, not tested as `linux` |
| 9 | macOS unchanged (D-11) | VERIFIED | recorded macOS cases pass unaltered; the darwin branch is unchanged |

**Score:** 8/9 (1 present, behavior-unverified)

## Decisions D-01 to D-11

All have code. D-01 to D-03 are in `proton.rs` (recorded path, no new prefix, five variables, `waitforexitandrun`, required runtime). D-04: the read-only source check passes, no app id is set, inherited ids are dropped. D-05: one rule function for bridge and installed arms, bounded ELF reader. D-07: the install type follows the files on disk. D-10: record shape and `CACHE_VERSION` 4 unchanged.

## Changed recorded cases

No macOS case changed.

- `dl--host-unsupported-linux.json`: legitimate. It recorded Linux being refused, which the goal reverses. The new answer is explained in `deltas.json`, and `host-unsupported` is still tested with `freebsd`. The file name is now misleading.
- `verdict-reply-unknown-kind.json`: legitimate. `windows` became a real kind, so the unknown word is now `wine`.

## Artifacts and Key Links

`installed.rs`, `elf.rs`, `proton.rs`, `tests/direct_hosts.rs` and the live-check todo exist, are substantive and are used. All six planned links are wired. `DirectHost` gets `InProcessScans` and Stop's library reader in production (`ctx.rs`).

## Checks Run Here

| Check | Result |
| ----- | ------ |
| `cargo test -p gamelib-steamlaunch` | 388 passed, 0 failed (27 in `direct_hosts`) |
| `cargo test -p gamelib-steambridge -p gamelib-app` | 2116 passed, 0 failed |
| shell `steamlaunch_dispatch` tests | 36 passed |
| Frontend jest, 4 files | 50 passed |
| `cargo check --tests -p gamelib-steamlaunch`, Windows and Linux gnu | finish with no warning |
| `cargo fmt --check` | clean |
| Manifests and `Cargo.lock` | unchanged |

Clippy and codecheck were not re-run.

## Findings (not blocking this goal)

- **Warning:** `cargo check --tests -p gamelib-steambridge --target x86_64-pc-windows-gnu` fails (E0432, `seed_clone_tree` is `cfg(unix)`, test `head_scripts`). The test files are untouched by this task. CI runs `cargo test --workspace`, so its Windows leg is likely red and would not run the new Windows tests. No pending todo mentions it.
- **Info:** on Linux a `steam-drm` answer is not cached, so offline a DRM Windows game shows an enabled toggle with the "could not check" warning. Play still goes to Steam. The same answer is recomputed on every question.

## Requirements and Anti-Patterns

QUICK-261229-vij is met in code. No debt markers in the changed source files.

---

_Verifier: Claude (gsd-verifier)_
