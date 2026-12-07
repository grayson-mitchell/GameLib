---
created: 2026-12-02T05:42:00.000Z
title: "Steam setup download: the error progress frame carries the bytes so far but percent 0, after running frames that carried a real percent"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs (ClientSetup::download_payload, the error frame)
  - src/backend/storeManagers/steam/setupDownloads.ts (downloadSetupPayload: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

When the installer download fails, the `steamSetupDownloadProgress` error frame is `{state: 'error', bytes: <last>,
percent: 0}`. The running frames before it carried a real percent, so a Downloads "Setup" row that draws the last frame
jumps from, say, 25 percent back to 0 as it turns into an error.

Recorded by the 90-06 oracle (`client_setup--guided-download-fails`: `running 1048576 25`, then `error 1048576 0`) and
copied as recorded by 90-09 (D-18).

## If it ever matters

Keep the last percent on the error frame (the same state the bytes already come from). The renderer's setup row would
need to be checked first, since it may rely on 0 to mean "no progress to show".

## Resolution (2026-12-03)

Fixed in quick 261203-qas (fix commits `2b67c8f40`, Rust, and `29680d89c`, TS). `ClientSetup::download_payload`
(`gamelib-steamsvc`, the native installer, `kind: 'steam-client'`) and `downloadSetupPayload` (`setupDownloads.ts`, the
CrossOver bottle's SteamSetup.exe, `kind: 'steam-bottle'`) both remember the percent of the last running frame beside its
bytes and send it on the error frame. A failure before any progress still sends 0 bytes and 0 percent; a tick with no
usable total sends 0, so a later failure repeats that 0 (the error frame repeats what was last on the wire). `done` stays 100.

Where this todo was not exact: the renderer was checked first, as it asked, and needed no change. The push has one
subscriber, `src/frontend/state/SteamSetupDownloads.ts`, which folds every frame through `applySetupDownloadEvent`
(`SetupDownloadItem/setupModel.ts`); that keeps a frame only when it is `running` and deletes the kind's row on `done` or
`error`, and `setupRowsInOrder` returns running rows only. So no row ever drew an error frame's percent: the "jump from 25
back to 0" never reached the screen, the row disappears. The fix makes the wire contract consistent; it has no visible
effect. No file under `src/frontend`, `src/common` or `src/preload` changed.

The golden: `client_setup--guided-download-fails` and `MANIFEST.json` are kept as recorded. The case replays as a
documented delta in `tests/fixtures/golden/client_setup/deltas.json`, derived from its recording by one rule
(`error_frame_keeps_last_percent`: within a step, an error frame's percent becomes the percent of the last running frame
before it). The guard test applies the rule to all 23 cases and pins it to that one case, step 0, the error frame's
percent alone (recorded 0, derived 25). `client_setup--guided-darwin-download-fails` replays as recorded: its only running
frame carried 0.

Evidence (run on Windows, `-j 2`). Before the Rust fix, with the rule and the delta in place, the replay failed on
`client_setup--guided-download-fails step 0: the emits were [...]` alone, the Rust's error frame at percent 0 against the
expected 25 (guard test passing). After: `golden_client_setup` is 3 passed, 0 failed (3 before), "compared 23 floor 23";
the whole crate is 171 passed, 0 failed (171 before; the guard test was widened in place); `cargo fmt --check` is clean
and pinned clippy (1.99.1) shows no warning in `gamelib-steamsvc`. On the TS side the new test failed first on the error
frame's percent (0 received, 25 expected); after, `setupDownloads.test.ts`, `setupModel.test.ts` and
`steamSvcClientSetup.oracle.test.ts` are 3 suites, 17 passed, 0 failed (16 before), and `pnpm -s codecheck` and the
scoped prettier check pass.
