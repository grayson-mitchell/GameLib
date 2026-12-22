---
phase: 98-shell-cutover
verified: 2026-12-18T08:03:25Z
status: human_needed
score: 8/8 must-haves verified
covered_files:
  - .planning/phases/98-shell-cutover/98-01-PLAN.md
  - .planning/phases/98-shell-cutover/98-01-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-02-PLAN.md
  - .planning/phases/98-shell-cutover/98-02-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-03-PLAN.md
  - .planning/phases/98-shell-cutover/98-03-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-04-PLAN.md
  - .planning/phases/98-shell-cutover/98-04-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-05-PLAN.md
  - .planning/phases/98-shell-cutover/98-05-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-06-PLAN.md
  - .planning/phases/98-shell-cutover/98-06-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-07-PLAN.md
  - .planning/phases/98-shell-cutover/98-07-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-08-PLAN.md
  - .planning/phases/98-shell-cutover/98-08-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-09-PLAN.md
  - .planning/phases/98-shell-cutover/98-09-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-10-PLAN.md
  - .planning/phases/98-shell-cutover/98-10-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-11-PLAN.md
  - .planning/phases/98-shell-cutover/98-11-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-12-PLAN.md
  - .planning/phases/98-shell-cutover/98-12-SUMMARY.md
  - .planning/phases/98-shell-cutover/98-13-PLAN.md
  - .planning/phases/98-shell-cutover/98-13-SUMMARY.md
  - src-tauri/crates/gamelib-app/src/lib.rs
  - src-tauri/src/app_shell_native.rs
  - src-tauri/src/connectivity_native.rs
  - src-tauri/src/files_native.rs
  - src-tauri/src/game_native.rs
  - src-tauri/src/sidecar_served_ledger.rs
  - src-tauri/src/store_embed_native.rs
  - src/backend/online_monitor.ts
covered_digest: "v4:sha256:2a41b8ad21442bdade1af18978582fc810476128787aaa2d826bff6a59ad0b0b"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 8/8
  gaps_closed: []
  gaps_remaining: []
  regressions: []
human_verification:
  - test: "A game finishes downloading or a Steam token notice appears (notify channel)"
    expected: "A real macOS notification is shown through the Rust UserNotifications path; the title and body are not written to the log"
    why_human: "OS notification centre and authorization prompt cannot be exercised by a unit test"
    result: "pass — 98.5-UAT #23, 2026-12-22"
  - test: "Play a game with the settings that hold a wake lock, then quit it (lock / unlock channels)"
    expected: "The display or system sleep assertion is held while playing (pmset -g assertions) and released on unlock; one lock per kind however many times lock is sent"
    why_human: "Needs a real power assertion on the machine"
    result: "issue — 98.5-UAT #10, 2026-12-22: the display-sleep assertion is also held while no game runs (two assertions seen); see its Gaps. Fix cf284bd121 (one shared assertion); live pmset re-check passed 2026-12-23 (one assertion while playing, none after Stop)"
  - test: "Settings -> relaunch (relaunchApp), and a failed-relaunch path if reachable"
    expected: "GameLib restarts and comes back; a refused relaunch leaves the app able to quit"
    why_human: "A process restart cannot run under cargo or jest"
    result: "pass — 98.5-UAT #70, 2026-12-22"
  - test: "Open a file picker from the renderer (openDialog), including one raised while the window is hidden to tray, and an engine, download, shortcut, Steam token or bridge in-app dialog (dialogDisplayed)"
    expected: "The OS picker appears and returns the chosen path or the cancel value; an in-app dialog raises a window GameLib hid, and does not raise one that was never hidden (bridge raise rule changed in 98-06)"
    why_human: "Native modal pickers and window raising are OS behaviour"
    result: "pass — 98.5-UAT #11, 2026-12-22"
  - test: "Click the Ko-fi, login, Wine prefix FAQ, SID info and webview-page links (openKofiPage, openLoginPage, openWinePrefixFAQ, openSidInfoPage, openWebviewPage)"
    expected: "Each page opens in the default browser, not in the app"
    why_human: "Needs the real OS URL handler"
    result: "pass — 98.5-UAT #56, 2026-12-22"
  - test: "Open the in-app store browser: open, navigate, back, forward, reload, hide, show, resize the window, close (ten storeEmbed channels)"
    expected: "The child webview sits at the reported bounds, nav events reach the renderer, hiding and closing leave no stray webview. Test on macOS with frameless titlebar both ON and OFF"
    why_human: "Child-webview geometry and navigation are visible only in the running app (the macOS frameless OFF case once put the embed 28px high)"
    result: "pass — 98.5-UAT #13, 2026-12-22"
  - test: "Open folder, reveal config file and reveal item (openFolder, showConfigFileInFolder, showItemInFolder), pathExists on a missing path, checkDiskSpace on a real install path"
    expected: "Finder opens or reveals the right target; a bundle such as a .app is revealed rather than launched; disk-space numbers match df"
    why_human: "Needs Finder and a real volume"
    result: "pass — 98.5-UAT #12, 2026-12-22"
  - test: "Turn the network off only for the action (per the offline-UAT rule): get-connectivity-status, the offline banner, retry countdown, then network back on"
    expected: "Rust owner publishes offline, counts down 5, 10, 15 s, returns online; the sidecar mirror follows and a Play while offline takes the offline path; set-connectivity-online from the renderer resets the backoff"
    why_human: "Real network transitions and timing"
    result: "pass — 98.5-UAT #28, 2026-12-22"
  - test: "CR-01 live check: start a download, turn the network off only for the action, wait until GameLib shows offline, then turn the network back on. Do not use any renderer 'set online' control; let the probe loop find the change"
    expected: "Downloads resume after the network comes back, and the engine online flag follows the probe-driven changes in both directions (the queue pauses on offline and resumes on online; no 'the engine's online flag could not be set' line in the log)"
    why_human: "The fix (a7b4cf8a92) is concurrency wiring; the unit tests replace the engine call with a recorder, so the real flag, the download queue and the GOG online legs are only exercised in the running app"
    result: "pass — 98.5-UAT #29, 2026-12-22"
  - test: "Open a game page, an uninstalled game's install dialog, the launch-options list, Move and pin version, change install path (getGameInfo, getExtraInfo, getInstallInfo, getLaunchOptions, isNative, isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus, setGameMetadataOverride)"
    expected: "The renderer shows the same game page the TS produced (goldens cover shapes, not the live renderer) and a metadata override pushes metadataChanged"
    why_human: "End-to-end renderer-to-Rust route in the running Tauri app; the 98.5 live gate (D-11) owns it, Mac only, pnpm tauri:dev"
    result: "pass — 98.5-UAT #14, 2026-12-22"
  - test: "Full pnpm tauri:dev boot with the sidecar still spawned"
    expected: "App starts, the sidecar reports ready, the 57 sidecar-served channels still answer (settings, launch, library, quit)"
    why_human: "SC4 is proved in code by smoke:sidecar and the jest and cargo suites; a real boot is the live gate"
    result: "pass — 98.5-UAT #1, 2026-12-22"
---

# Phase 98: Shell cutover (sub-phase 98 only) Verification Report

**Phase Goal (ROADMAP, as split 2026-12-17):** The pass-through channels, store embed, files, connectivity, dialogs service, and game info and game-ops channels are served by Rust, with the sidecar still running for the rest.
**Verified:** 2026-12-18T08:03:25Z
**Status:** human_needed
**Re-verification:** Yes. The previous report (8/8, human_needed, no gaps) went stale when `src-tauri/src/connectivity_native.rs` changed for the CR-01 fix (a7b4cf8a92). It had no `gaps:` section; all 8 truths were checked again against HEAD (70e54fea6e).

Scope: 98 only. RET-01 and RET-04 are shared with 98.1 to 98.5 and are not expected complete. The family's original SC1 (links, single-instance) and SC2 (quit) belong to 98.4/98.5, SC3 (dev vault) and SC4 (deletions) to 98.5; the four success criteria judged here are the sub-phase 98 ROADMAP criteria.

Since the previous report the only source file changed is `connectivity_native.rs` (`git diff --stat ea1f7e0b77..HEAD`: that file plus `98-REVIEW.md` and `98-REVIEW-FIX.md`).

## CR-01 fix: confirmed

`rpc_engine_set_online` drives `gamelib_engine::dispatch_sync`, which answers `wrong-thread` and does nothing under a tokio runtime context (`crates/gamelib-engine/src/lib.rs:1463-1466`). Probe-driven transitions reach the sink from runtime tasks, so the flag was not updated.

At HEAD:

- `ShellSinks::status_changed` keeps `signin_dispatch::observe_connectivity` inline and sends the status to `EngineEdge`; it no longer calls the engine inline.
- `EngineEdge` is one dedicated plain `std` thread (`connectivity-engine-edge`) fed by an `mpsc` channel. A single consumer keeps order, and `ConnectivityOwner::handle` runs effects under the owner's lock, so sends are in transition order. It holds a shutdown registrant only while applying an item and drops items after cancel.
- Production wiring: `start_connectivity` builds `EngineEdge::start(global().clone(), set_engine_online)`, and `set_engine_online` calls `rpc_engine_set_online`.
- The hooks behind the engine call are safe on a thread with no runtime: `downloads_dispatch::on_online_changed` uses `try_send`, `gog_dispatch::on_online_transition` uses `tauri::async_runtime::spawn`.
- Three new tests pass: off-runtime for a probe-driven change, order kept from a task, registrant held only while applying and nothing applied after cancel.

Limit of the tests: they replace `set_engine_online` with a recorder, so no test drives the real engine flag from the owner. The live check added to human verification covers that.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: every renderer channel in these families is answered by Rust, with parity against goldens recorded from the real TS | VERIFIED | `cargo test -p gamelib-app` passes (49 unit plus 26 in the other test targets). `cargo test --bin gamelib-shell`: 1938 passed, 1 known failure, 2 ignored. The router, host and golden files are unchanged since the previous run, which traced the 43 native channels to real arms and confirmed no TS registration remains. "In the running app" is the live gate (human items) |
| 2 | SC2: dead channels and handlers deleted on both sides; `pnpm check:ipc-contract` green | VERIFIED | `pnpm check:ipc-contract`: `ipc_contract.rs` and `ipcSchemaSnapshot.json` up to date. `rustInvokeOrphanCensus.test.ts` passes. `pnpm find-deadcode` PASS against the baseline. One open dead-wiring item from review (WR-01) is outside these channel families' renderer surface |
| 3 | SC3: no schedule row dated `deletedBy: 98`; schedule tests green | VERIFIED | Grep of `src` and `meta` finds no schedule row property equal to 98; the hits are JSDoc comments (see Anti-Patterns), test self-test strings and the planted fixture. Schedule and census suites pass within the jest run |
| 4 | SC4: the app still builds and runs with the sidecar spawned for the families not yet cut over | VERIFIED | `tsc --noEmit` clean; `pnpm build:sidecar` then `pnpm smoke:sidecar`: PASS (READY marker, exit 0 on stdin EOF); shell tests as above; jest `src/backend/sidecar`, `src/backend/__tests__`, `gamedetails`, `frontend/helpers`: 278 suites passed (1 skipped), 7798 tests passed, 1 skipped, 0 failed |
| 5 | The 57-channel sidecar-served ledger equals the generated contract | VERIFIED | `cargo test --bin gamelib-shell sidecar_served`: 6 passed (equality plus plant and drop self-tests) |
| 6 | Connectivity owner is in Rust (gamelib-app machine plus `connectivity_native.rs`), replacing the sidecar.rs sniff | VERIFIED | `cargo test --bin gamelib-shell connectivity`: 26 passed, covering first round, countdown, offline watch, recheck, shutdown and the CR-01 hand-off. Real `ReqwestProbe` started from `main.rs:2116`. `online_monitor.ts` (unchanged) is a read-only mirror. Engine flag edge: see CR-01 section |
| 7 | D-12: upgrade check 4 re-homed to Phase 99; the three folded todos name their 98.x owners | VERIFIED | No todo changed since the previous run; `pnpm planning-gates` 13/13 pass |
| 8 | Handlers are real, not stubs | VERIFIED | The only source change since the previous run adds a real thread and channel; no TBD/FIXME/XXX/TODO/HACK/PLACEHOLDER, `todo!` or `unimplemented!` in its added lines; other modules unchanged |

**Score:** 8/8 truths verified (0 present, behavior-unverified; live behaviour is listed as human verification because the operator deferred the live gate to 98.5 by D-11)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src-tauri/crates/gamelib-app` | Crate with connectivity, files, game, store_embed and goldens | VERIFIED | Unchanged; tests pass |
| `src-tauri/src/app_shell_native.rs` | clipboard, app management, open-page, notify, lock, relaunch, dialogs | VERIFIED | Unchanged; wired in `native_router.rs` |
| `src-tauri/src/connectivity_native.rs` | Rust connectivity owner and engine edge | VERIFIED | Changed by a7b4cf8a92; exists, substantive, wired from `main.rs` |
| `src-tauri/src/sidecar_served_ledger.rs` | 57-row ledger with equality test | VERIFIED | 6 tests pass |
| `src/backend/online_monitor.ts` | read-only mirror | VERIFIED | Unchanged |
| `src/backend/__tests__/phase98RowCensus.test.ts`, `rustInvokeOrphanCensus.test.ts` | closing gates | VERIFIED | Both pass |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| renderer channel | Rust router | `nativeChannels.json` and `NATIVE_INVOKE_CHANNELS`/`NATIVE_SEND_CHANNELS` in `ipc_contract.rs` (generated, check green) | WIRED |
| router arm | OS effect | `NativeHost::app_call(AppOp, args)` real impl in `native_router.rs` | WIRED |
| connectivity owner | sign-in owner and renderer | inline `observe_connectivity` and `connectivity-changed` push | WIRED (code); live offline test is human |
| connectivity owner | engine flag, download queue, GOG online legs | `EngineEdge` channel to `set_engine_online` to `rpc_engine_set_online` | WIRED (code); live resume test is human |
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
| Connectivity and engine edge | `cargo test --bin gamelib-shell connectivity` | 26 passed | PASS |
| Goldens replay | `cargo test -p gamelib-app` | all ok | PASS |
| Full shell tests | `cargo test --bin gamelib-shell` | 1938 pass, 1 known fail | PASS (known) |
| Contract generated | `pnpm check:ipc-contract` | up to date | PASS |
| Backend jest, incl. schedules and censuses | 4 trees | 7798 pass | PASS |
| TS types | `tsc --noEmit` | clean | PASS |
| Sidecar boots and exits | `pnpm smoke:sidecar` | PASS | PASS |
| Planning gates | `pnpm planning-gates` | 13/13 | PASS |
| Dead code ratchet | `pnpm find-deadcode` | PASS | PASS |
| Rust format | `cargo fmt --all --check` | diffs only in `ipc_contract.rs`, `main.rs`, `downloads_dispatch.rs` | known, pre-existing |

Clippy was not re-run here; the review-fix report records the ratchet passing after a7b4cf8a92.

### Probe Execution

None declared by the phase plans. Step skipped.

### Requirements Coverage

| Requirement | Description | Status | Evidence |
|-------------|-------------|--------|----------|
| RET-01 (98's share) | Sidecar families move to Rust | SATISFIED for 98's families; remainder owned by 98.1 to 98.5 | 57 channels carry an owner on the ledger. RET-01 as a whole is not complete, as expected |
| RET-04 | Owned by Phase 98.5 in `REQUIREMENTS-v0.11.md` | Not judged here | No 98-only share |

No orphaned requirement ids.

### Known Open Review Items (not gaps)

The CR-01 fix run was scoped to CR-01; these stay open in `98-REVIEW.md`.

| Id | Item | Why not a gap |
|----|------|---------------|
| WR-01 | The sidecar's connectivity recheck path (`connectivityNow.ts` to `rpc_connectivity_recheck`) has no production caller (confirmed: `checkConnectivityNow` is only defined, not called), and its length bound differs across TS (UTF-16 units) and Rust (bytes) | Unreached code; no success criterion depends on it |
| IN-01 | A failed boot seed leaves the sidecar connectivity mirror at `check-online` until the next publish | Failure-path robustness of the mirror; the Rust owner is unaffected |

### Anti-Patterns Found

| File | Pattern | Severity | Impact |
|------|---------|----------|--------|
| `src/backend/storeManagers/*/router/*.ts` and a few other `src/backend` files | JSDoc comments still say a schedule test dates them `deletedBy: 98`; the rows were re-dated (for example `GogRouterLibrary` is 98.5) | Info | Stale comments; SC3 concerns the rows, which are correct |
| `src/backend/sidecar/openPolicy.ts` | `classifyFolderTarget`, `isLaunchableBundle`, `OPEN_PATH_BUNDLE_EXTENSIONS` have no production caller | Info | Known deliberate leftover; goldens depend on the oracle |
| `meta/backendDiCeilings/sidecar-tests-flows-2.json` | one counted `jest.doMock` for `testUtils/filesOracle/harness.ts` | Info | Known; the ceiling is counted, not hidden |
| `src/frontend/screens/WebView/components/__tests__/WebviewUnavailablePanel.test.tsx` | comment still says `getWebviewPreloadPath` lives in `appShellFlowRegistration.ts` (file unchanged) | Info | Stale test comment |
| `src-tauri` | `cargo fmt --all --check` red on `ipc_contract.rs`, `main.rs`, `downloads_dispatch.rs` | Info | Pre-existing |
| `src-tauri/src/steamlaunch_dispatch.rs` | delete-route test fails on macOS | Info | Pre-existing; seen in this run |
| `src/backend/steam/bridge/__tests__/helperIntegration.test.ts` | timing test sensitive to full-suite load | Info | Pre-existing; not part of this run's four trees |

No debt markers, stubs or placeholders were introduced by the change since the previous run.

### Human Verification Required

The operator's decision D-11 puts the live gate after 98.5 (Mac, `pnpm tauri:dev` plus one local packaged build). The 11 items in the frontmatter are the 98 share of that gate. None is a gap; each is behaviour a test cannot see:

1. Real notification (macOS UserNotifications, authorization prompt, no title or body in the log).
2. Wake lock held while playing and released after unlock.
3. Relaunch restarts the app.
4. OS file picker and in-app dialogs, including raising a window GameLib hid to tray.
5. Ko-fi, login, Wine FAQ, SID info and webview pages open in the default browser.
6. Store embed geometry and navigation, with frameless titlebar ON and OFF.
7. Finder open and reveal, pathExists, disk space.
8. Connectivity offline, countdown and recovery (network off only for the action).
9. CR-01: downloads resume after the network comes back, and the engine online flag follows probe-driven changes.
10. Game page, install dialog, launch options, Move and pin end to end in the renderer.
11. A full `pnpm tauri:dev` boot with the sidecar still serving the 57 channels.

### Gaps Summary

No gaps and no regressions. All four ROADMAP success criteria for sub-phase 98 hold in the code, the 57-channel ledger matches the generated contract, and the CR-01 fix moves the engine online call onto a dedicated plain thread with tests. Status is `human_needed` solely because the live behaviours above cannot be proved without the running app.

---

_Verified: 2026-12-18T08:03:25Z_
_Verifier: Claude (gsd-verifier)_
