# Phase 90.4: Deferred Items

Out-of-scope discoveries logged by executors. Not fixed in the plan that found them.

## 90.4-09 (found 2026-12-08)

- `gamelib-steamlaunch` lib test `direct::tests::launcher_settings_declare_the_paradox_launcher`
  (`src-tauri/crates/gamelib-steamlaunch/src/direct.rs:1447`) fails on Windows. The expected root is
  `/h/Library/Application Support/Paradox Interactive`, but the code joins with the host separator and
  answers `/h\Library\Application Support\Paradox Interactive`. Pre-existing (the file was last touched by
  `c2eb020c0`, before this plan) and unrelated to the delisted fetch. CI is ubuntu-only, so it stays green
  there. Every other `gamelib-steamlaunch` target passes on this Windows host.
