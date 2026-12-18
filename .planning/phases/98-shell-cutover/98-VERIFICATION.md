---
phase: 98-shell-cutover
verified: 2026-12-18T00:00:00Z
status: human_needed
score: 8/8 must-haves verified
covered_files:
  - src-tauri/crates/gamelib-app/src/lib.rs
  - src-tauri/src/app_shell_native.rs
  - src-tauri/src/connectivity_native.rs
  - src-tauri/src/files_native.rs
  - src-tauri/src/game_native.rs
  - src-tauri/src/sidecar_served_ledger.rs
  - src-tauri/src/store_embed_native.rs
  - src/backend/online_monitor.ts
covered_digest: "v4:sha256:00f292a89296582a515a408c9df81ae1d5e1513ca6e3d7ce1bebf90d4d9e8e1b"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "A game finishes downloading or a Steam token notice appears (notify channel)"
    expected: "A real macOS notification is shown through the Rust UserNotifications path; the title and body are not written to the log"
    why_human: "OS notification centre and authorization prompt cannot be exercised by a unit test"
  - test: "Play a game with the settings that hold a wake lock, then quit it (lock / unlock channels)"
    expected: "The display or system sleep assertion is held while playing (pmset -g assertions) and released on unlock; one lock per kind however many times lock is sent"
    why_human: "Needs a real power assertion on the machine"
  - test: "Settings -> relaunch (relaunchApp), and a failed-relaunch path if reachable"
    expected: "GameLib restarts and comes back; a refused relaunch leaves the app able to quit"
    why_human: "A process restart cannot run under cargo or jest"
  - test: "Open a file picker from the renderer (openDialog), including one raised while the window is hidden to tray, and an engine, download, shortcut, Steam token or bridge in-app dialog (dialogDisplayed)"
    expected: "The OS picker appears and returns the chosen path or the cancel value; an in-app dialog raises a window GameLib hid, and does not raise one that was never hidden (bridge raise rule changed in 98-06)"
    why_human: "Native modal pickers and window raising are OS behaviour"
  - test: "Click the Ko-fi, login, Wine prefix FAQ, SID info and webview-page links (openKofiPage, openLoginPage, openWinePrefixFAQ, openSidInfoPage, openWebviewPage)"
    expected: "Each page opens in the default browser, not in the app"
    why_human: "Needs the real OS URL handler"
  - test: "Open the in-app store browser: open, navigate, back, forward, reload, hide, show, resize the window, close (ten storeEmbed channels)"
    expected: "The child webview sits at the reported bounds, nav events reach the renderer, hiding and closing leave no stray webview. Test on macOS with frameless titlebar both ON and OFF"
    why_human: "Child-webview geometry and navigation are visible only in the running app (the macOS frameless OFF case once put the embed 28px high)"
  - test: "Open folder, reveal config file and reveal item (openFolder, showConfigFileInFolder, showItemInFolder), pathExists on a missing path, checkDiskSpace on a real install path"
    expected: "Finder opens or reveals the right target; a bundle such as a .app is revealed rather than launched; disk-space numbers match df"
    why_human: "Needs Finder and a real volume"
  - test: "Turn the network off only for the action (per the offline-UAT rule): get-connectivity-status, the offline banner, retry countdown, then network back on"
    expected: "Rust owner publishes offline, counts down 5, 10, 15 s, returns online; the sidecar mirror follows and a Play while offline takes the offline path; set-connectivity-online from the renderer resets the backoff"
    why_human: "Real network transitions and timing"
  - test: "Open a game page, an uninstalled game's install dialog, the launch-options list, Move and pin version, change install path (getGameInfo, getExtraInfo, getInstallInfo, getLaunchOptions, isNative, isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus, setGameMetadataOverride)"
    expected: "The renderer shows the same game page the TS produced (goldens cover shapes, not the live renderer) and a metadata override pushes metadataChanged"
    why_human: "End-to-end renderer-to-Rust route in the running Tauri app; the 98.5 live gate (D-11) owns it, Mac only, pnpm tauri:dev"
  - test: "Full pnpm tauri:dev boot with the sidecar still spawned"
    expected: "App starts, the sidecar reports ready, the 57 sidecar-served channels still answer (settings, launch, library, quit)"
    why_human: "SC4 is proved in code by smoke:sidecar and the jest and cargo suites; a real boot is the live gate"
---

# Phase 98: Shell cutover (sub-phase 98 only) Verification Report

**Phase Goal (ROADMAP, as split 2026-12-17):** The pass-through channels, store embed, files, connectivity, dialogs service, and game info and game-ops channels are served by Rust, with the sidecar still running for the rest.
**Verified:** 2026-12-18
**Status:** human_needed
**Re-verification:** No, initial verification

Scope: 98 only. RET-01 and RET-04 are shared with 98.1 to 98.5 and are not expected complete. The family's original SC1 (links, single-instance) and SC2 (quit) belong to 98.4/98.5, SC3 (dev vault) and SC4 (deletions) to 98.5; the four success criteria judged here are the sub-phase 98 ROADMAP criteria.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: every renderer channel in these families is answered by Rust, with parity against goldens recorded from the real TS | VERIFIED | 43 channels made native (clipboard x2, getMaxCpus, 2 app-management, 5 open-page, notify, lock, unlock, relaunchApp, openDialog, dialogDisplayed, 10 store embed, 5 files, 3 connectivity, 9 game). Each is in `src/common/types/ipc/nativeChannels.json` and has a handler arm in `src-tauri/src/native_router.rs` with a real host (`native_router.rs:405-416` maps `AppOp` to `clipboard`, `notification_show`, `app_lifecycle`, `dialogs`, `store_embed_native`, `shell_open`). I grepped every one of them across non-test `src/backend`: no TS registration remains (the one `lock` hit is an unrelated `isLocked`). Goldens exist and replay: `gamelib-app/tests/fixtures/golden/{connectivity 24 files, files 153, game 10 (140 cases, floor 130), store_embed 59}`; `cargo test -p gamelib-app` passes (49 unit + 5 suites). Connectivity goldens were recorded from the real monitor first (git: `f57eaee828` records, `1427e04cb8` ports, oracle deleted only in `aa3b209d05`). "In the running app" is the live gate (human items) |
| 2 | SC2: dead channels and handlers deleted on both sides; `pnpm check:ipc-contract` green | VERIFIED | `pnpm check:ipc-contract`: `ipc_contract.rs` and `ipcSchemaSnapshot.json` up to date. The 5 dead channels (getWebviewPreloadPath, getCometVersion, getShellPath, setTitleBarOverlay, devSweepEpicCookieDomain) occur only in comments under `src`, `src-tauri`, `meta`. `rustInvokeOrphanCensus.test.ts` passes (33 orphaned rustInvoke channels retired, the rest owned by a sub-phase). Orphaned TS files deleted (`utils/openDialog.ts`, `dialogFlowRegistration.ts`, `utils/filesystem/*`). `pnpm find-deadcode` PASS against the baseline. Two deliberate leftovers (see Anti-Patterns) |
| 3 | SC3: no schedule row dated `deletedBy: 98`; schedule tests green | VERIFIED | Independent grep of `src` and `meta` for a property equal to 98 finds only `phase98RowCensus.test.ts` self-test strings and the one allowed planted fixture in `steamLaunchPortComplete.test.ts`. 16 suites (phase98RowCensus, storeMirrorSchedule, 11 `*ShimSchedule`, rustInvokeOrphanCensus, nativeChannelOwnership, flowRegistrationCensus, tauriShellSource): 763 tests pass |
| 4 | SC4: the app still builds and runs with the sidecar spawned for the families not yet cut over | VERIFIED | `tsc --noEmit` clean; `pnpm build:sidecar` then `pnpm smoke:sidecar`: PASS (built, started, READY marker, exit 0 on stdin EOF); `cargo test --bin gamelib-shell`: 1935 passed, 1 failed (the known macOS steamlaunch delete-route test); jest `src/backend/sidecar`, `src/backend/__tests__`, `gamedetails`, `frontend/helpers`: 278 suites, 7798 passed, 1 skipped, 0 failed |
| 5 | The 57-channel sidecar-served ledger equals the generated contract | VERIFIED | `src-tauri/src/sidecar_served_ledger.rs` lists 57 rows, owners 98.1 (32), 98.2 (13), 98.3 (5), 98.4 (7). Its equality test (RENDERER_CHANNELS minus native invoke and send) passes with the plant and drop self-tests. Independently: all 57 still have a TS registration under `src/backend/sidecar` and none is in `nativeChannels.json`; `kill` and `repair` are registered in `gameDetailsFlowRegistration.ts` as the ledger says (98.3) |
| 6 | Connectivity owner is in Rust (gamelib-app machine plus `connectivity_native.rs`), replacing the sidecar.rs sniff | VERIFIED | `gamelib-app/src/connectivity.rs` (446 lines) is the pure machine; `connectivity_native.rs` runs it with a `ReqwestProbe` HEAD (real network probe, 10 s timeout) started from `main.rs:2116`. `sidecar.rs:535` carries no sniff (comment only, no code). `src/backend/online_monitor.ts` is a read-only mirror: seeds once from `RUST_CONNECTIVITY_STATUS`, applies `connectivityMirror` frames by (epoch, seq), pushes nothing to the renderer, creates no timer or socket |
| 7 | D-12: upgrade check 4 re-homed to Phase 99; the three folded todos name their 98.x owners | VERIFIED | Phase 93 live-checks todo line 46-47 and 97 point to `2026-12-17-phase-99-finished-list-survives-an-upgrade.md`; the orphan-channels, presence-hooks and live-checks todos name 98.2/98.3/98.5 owners; `pnpm planning-gates` 13/13 pass |
| 8 | Handlers are real, not stubs | VERIFIED | `lock`/`unlock` call `wake_lock_start`/`wake_lock_stop`; `notify` calls `notification_show::show_notification`; `relaunchApp` calls `app_lifecycle::rpc_app_relaunch`; clipboard calls `clipboard::*`; store embed calls `store_embed_native::run_op`; no `todo!`/`unimplemented!` in the new modules; no TBD/FIXME/XXX/TODO/HACK/PLACEHOLDER added anywhere in the phase diff outside `.planning` (578 files, base `33fcc2f863`) |

**Score:** 8/8 truths verified (0 present, behavior-unverified; the live behaviour is listed as human verification because the operator deferred the live gate to 98.5 by D-11)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src-tauri/crates/gamelib-app` | New crate with connectivity, files, game, store_embed and goldens | VERIFIED | Substantive (connectivity 446, files 544, store_embed 576, game 1464 lines), wired from `connectivity_native.rs`, `files_native.rs`, `game_native.rs`, `store_embed_native.rs` |
| `src-tauri/src/app_shell_native.rs` | clipboard, app management, open-page, notify, lock, relaunch, dialogs | VERIFIED | Wired in `native_router.rs` |
| `src-tauri/src/sidecar_served_ledger.rs` | 57-row ledger with equality test | VERIFIED | Test-only module, 6 tests pass |
| `src/backend/online_monitor.ts` | read-only mirror | VERIFIED | See truth 6 |
| `src/backend/__tests__/phase98RowCensus.test.ts`, `rustInvokeOrphanCensus.test.ts` | closing gates | VERIFIED | Both pass |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| renderer channel | Rust router | `nativeChannels.json` and `NATIVE_INVOKE_CHANNELS`/`NATIVE_SEND_CHANNELS` in `ipc_contract.rs` (generated, check green) | WIRED |
| router arm | OS effect | `NativeHost::app_call(AppOp, args)` real impl at `native_router.rs:405` | WIRED |
| connectivity owner | sign-in owner and renderer | in-process hand-off and `connectivity-changed` push | WIRED (code); live offline test is human |
| connectivity owner | sidecar mirror | `connectivityMirror` frame plus seed `RUST_CONNECTIVITY_STATUS` | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `connectivity_native` | status | reqwest HEAD race over `PROBE_URLS` | yes | FLOWING |
| `game_native` | game info, install info, launch options | Rust info, engine and runner crates (goldens pin the shapes) | yes | FLOWING |
| `files_native` | pathExists, disk space | real fs and OS calls | yes | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Ledger equals contract | `cargo test --bin gamelib-shell sidecar_served` | 6 passed | PASS |
| Goldens replay | `cargo test -p gamelib-app` | all suites ok | PASS |
| Full shell tests | `cargo test --bin gamelib-shell` | 1935 pass, 1 known fail | PASS (known) |
| Contract generated | `pnpm check:ipc-contract` | up to date | PASS |
| Schedules and census | 16 jest suites | 763 pass | PASS |
| Backend jest | 4 trees | 7798 pass | PASS |
| TS types | `tsc --noEmit` | clean | PASS |
| Sidecar boots and exits | `pnpm smoke:sidecar` | PASS | PASS |
| Planning gates | `pnpm planning-gates` | 13/13 | PASS |
| Dead code ratchet | `pnpm find-deadcode` | PASS | PASS |

### Probe Execution

None declared by the phase plans. Step skipped.

### Requirements Coverage

| Requirement | Description | Status | Evidence |
|-------------|-------------|--------|----------|
| RET-01 (98's share) | Sidecar families move to Rust | SATISFIED for 98's families; remainder owned by 98.1 to 98.5 | 57 channels carry an owner on the ledger. RET-01 as a whole is not complete, as expected |
| RET-04 | Shared with 98.1 to 98.5 | Not judged here | No 98-only share beyond the shell-state work above |

No orphaned requirement ids.

### Anti-Patterns Found

| File | Pattern | Severity | Impact |
|------|---------|----------|--------|
| `src/backend/sidecar/openPolicy.ts` | `classifyFolderTarget`, `isLaunchableBundle`, `OPEN_PATH_BUNDLE_EXTENSIONS` have no production caller (only `openPolicy.test.ts` and the `filesOracle` harness use them) | Info | Known deliberate leftover (deletion blocked, operator decision pending). Knip baselined. Goldens depend on the oracle |
| `meta/backendDiCeilings/sidecar-tests-flows-2.json` | one counted `jest.doMock` for `testUtils/filesOracle/harness.ts` | Info | Known; the ceiling is counted, not hidden |
| `src/frontend/screens/WebView/components/__tests__/WebviewUnavailablePanel.test.tsx:613` | comment still says `getWebviewPreloadPath` lives in `appShellFlowRegistration.ts` | Info | Stale test comment, no behaviour |
| `src-tauri` | `cargo fmt --all --check` red on `ipc_contract.rs`, `main.rs`, `downloads_dispatch.rs` | Info | Pre-existing, ignored per brief |
| `src-tauri/src/steamlaunch_dispatch.rs` | delete-route test fails on macOS | Info | Pre-existing, ignored per brief |
| `src/backend/steam/bridge/__tests__/helperIntegration.test.ts` | load-sensitive timing test | Info | Pre-existing; it did not fail in the run above |

No debt markers, stubs or placeholders were introduced.

### Human Verification Required

The operator's decision D-11 puts the live gate after 98.5 (Mac, `pnpm tauri:dev` plus one local packaged build). The items in the frontmatter are the 98 share of that gate. None is a gap; each is OS behaviour a test cannot see:

1. Real notification (macOS UserNotifications, authorization prompt, no title or body in the log).
2. Wake lock held while playing and released after unlock.
3. Relaunch restarts the app.
4. OS file picker and in-app dialogs, including raising a window GameLib hid to tray.
5. Ko-fi, login, Wine FAQ, SID info and webview pages open in the default browser.
6. Store embed geometry and navigation, with frameless titlebar ON and OFF.
7. Finder open and reveal, pathExists, disk space.
8. Connectivity offline, countdown and recovery (network off only for the action).
9. Game page, install dialog, launch options, Move and pin end to end in the renderer.
10. A full `pnpm tauri:dev` boot with the sidecar still serving the 57 channels.

### Gaps Summary

No gaps. All four ROADMAP success criteria for sub-phase 98 hold in the code, the 57-channel ledger matches the generated contract and the TS registrations, no schedule row is dated 98, the goldens exist (recorded before the ports, per git order) and replay, and the Rust connectivity owner has replaced the sidecar sniff. Status is `human_needed` solely because the live behaviours above cannot be proved without the running app.

---

_Verified: 2026-12-18_
_Verifier: Claude (gsd-verifier)_
