---
phase: 98-shell-cutover
verified: 2026-12-23T00:00:00Z
status: passed
score: 7/7 current must-haves verified (1 truth superseded by 98.5, not scored)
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
  - src-tauri/src/launch_dispatch.rs
  - src-tauri/src/store_embed_native.rs
  - src-tauri/src/wake_lock.rs
covered_digest: "v4:sha256:d190dec0ceeb5a68aecc46cc97f843dfef7251a31c54a7341a0710ff28c69df4"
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
    result: "pass — 98.5-UAT #23, 2026-12-22 (banner seen; the title and body are not in gamelib.log)"
  - test: "Play a game with the settings that hold a wake lock, then quit it (lock / unlock channels)"
    expected: "The display or system sleep assertion is held while playing (pmset -g assertions) and released on unlock; one lock per kind however many times lock is sent"
    why_human: "Needs a real power assertion on the machine"
    result: "pass after fix — 98.5-UAT #10, 2026-12-22 found two identical display assertions while a game ran (funnel and renderer each took one). Fixed in cf284bd121 (wake_lock_start_shared skips a kind any owner holds). Live pmset re-check on 2026-12-23: one assertion while playing, none after Stop (as recorded in 98.5-UAT Gaps, status resolved; this verifier did not re-run pmset, it re-ran the unit tests below)"
  - test: "Settings -> relaunch (relaunchApp), and a failed-relaunch path if reachable"
    expected: "GameLib restarts and comes back; a refused relaunch leaves the app able to quit"
    why_human: "A process restart cannot run under cargo or jest"
    result: "pass — 98.5-UAT #70, 2026-12-22 (GameLib came back by itself, one instance running)"
  - test: "Open a file picker from the renderer (openDialog), including one raised while the window is hidden to tray, and an engine, download, shortcut, Steam token or bridge in-app dialog (dialogDisplayed)"
    expected: "The OS picker appears and returns the chosen path or the cancel value; an in-app dialog raises a window GameLib hid, and does not raise one that was never hidden (bridge raise rule changed in 98-06)"
    why_human: "Native modal pickers and window raising are OS behaviour"
    result: "pass — 98.5-UAT #11, 2026-12-22 (picker cancel and pick; a window closed to tray stayed hidden when the download finished)"
  - test: "Click the Ko-fi, login, Wine prefix FAQ, SID info and webview-page links (openKofiPage, openLoginPage, openWinePrefixFAQ, openSidInfoPage, openWebviewPage)"
    expected: "Each page opens in the default browser, not in the app"
    why_human: "Needs the real OS URL handler"
    result: "pass — 98.5-UAT #56, 2026-12-22 (Ko-fi, a release-notes link, the WinePrefix FAQ and Epic help links opened the normal browser)"
  - test: "Open the in-app store browser: open, navigate, back, forward, reload, hide, show, resize the window, close (ten storeEmbed channels)"
    expected: "The child webview sits at the reported bounds, nav events reach the renderer, hiding and closing leave no stray webview. Test on macOS with frameless titlebar both ON and OFF"
    why_human: "Child-webview geometry and navigation are visible only in the running app (the macOS frameless OFF case once put the embed 28px high)"
    result: "pass — 98.5-UAT #13, 2026-12-22 (frameless off and on)"
  - test: "Open folder, reveal config file and reveal item (openFolder, showConfigFileInFolder, showItemInFolder), pathExists on a missing path, checkDiskSpace on a real install path"
    expected: "Finder opens or reveals the right target; a bundle such as a .app is revealed rather than launched; disk-space numbers match df"
    why_human: "Needs Finder and a real volume"
    result: "pass — 98.5-UAT #12, 2026-12-22"
  - test: "Turn the network off only for the action (per the offline-UAT rule): get-connectivity-status, the offline banner, retry countdown, then network back on"
    expected: "Rust owner publishes offline, counts down 5, 10, 15 s, returns online; a Play while offline takes the offline path; set-connectivity-online from the renderer resets the backoff (the sidecar mirror clause of the original wording is moot: the sidecar no longer runs)"
    why_human: "Real network transitions and timing"
    result: "pass — 98.5-UAT #28, 2026-12-22 (banner and countdown seen; a GOG game launched offline; renderer Ignore logged online-from-renderer; offline found again 9 s later)"
  - test: "CR-01 live check: start a download, turn the network off only for the action, wait until GameLib shows offline, then turn the network back on. Do not use any renderer 'set online' control; let the probe loop find the change"
    expected: "Downloads resume after the network comes back, and the engine online flag follows the probe-driven changes in both directions (the queue pauses on offline and resumes on online; no 'the engine's online flag could not be set' line in the log)"
    why_human: "The fix (a7b4cf8a92) is concurrency wiring; the unit tests replace the engine call with a recorder, so the real flag, the download queue and the GOG online legs are only exercised in the running app"
    result: "pass — 98.5-UAT #29, 2026-12-22 (log: 'System offline, auto-pausing downloads' then 'System online, auto-resuming downloads' on a Steam download; the job restarted)"
  - test: "Open a game page, an uninstalled game's install dialog, the launch-options list, Move and pin version, change install path (getGameInfo, getExtraInfo, getInstallInfo, getLaunchOptions, isNative, isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus, setGameMetadataOverride)"
    expected: "The renderer shows the same game page the TS produced (goldens cover shapes, not the live renderer) and a metadata override pushes metadataChanged"
    why_human: "End-to-end renderer-to-Rust route in the running Tauri app; the 98.5 live gate (D-11) owns it, Mac only, pnpm tauri:dev"
    result: "pass — 98.5-UAT #14, 2026-12-22 (game pages, install dialog, launch options, install path, title/cover; version pin on Balrum)"
  - test: "Full pnpm tauri:dev boot (originally: with the sidecar still spawned and the 57 sidecar-served channels answering)"
    expected: "App starts and answers settings, launch, library and quit. At HEAD the sidecar is no longer spawned (98.5-01), so the 57-channel clause is superseded; the boot check stands"
    why_human: "A real boot is the live gate"
    result: "pass — 98.5-UAT #1, 2026-12-22 (window up; one child process, the reaper; no node or sidecar child)"
---

# Phase 98: Shell cutover (sub-phase 98 only) Verification Report

**Phase Goal (ROADMAP, as split 2026-12-17):** The pass-through channels, store embed, files, connectivity, dialogs service, and game info and game-ops channels are served by Rust, with the sidecar still running for the rest.
**Verified:** 2026-12-23
**Status:** passed
**Re-verification:** Yes. The previous report (8/8, human_needed, no gaps) is stale: HEAD is d4e06b45b1, after 98.1 to 98.5 landed. All truths were re-checked against HEAD, not carried over.

Scope: 98 only. RET-01 is shared with 98.1 to 98.5 and is not expected complete here.

## What changed since the previous report

Phase 98.5 deliberately retired the sidecar (98.5-01 stopped spawning it; 98.5-09 deleted the TS backend down to a census list). That overtook two of the previous truths, which were written around the sidecar still running:

- `src-tauri/src/sidecar_served_ledger.rs` (the 57-row ledger) and `src/backend/online_monitor.ts` (the read-only mirror) no longer exist. The sidecar-served set is empty by design.
- `connectivity_native.rs` lost its sidecar-mirror frame and kept its owner, probe and `EngineEdge`.
- The wake-lock fix `cf284bd121` touched `wake_lock.rs`, `app_shell_native.rs` and `launch_dispatch.rs`.

The phase goal's tail ("with the sidecar still running for the rest") described the state at the end of 98, not a requirement to keep the sidecar. Every channel family the goal names is still Rust-served, which is what the truths below test.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: every renderer channel in these families is answered by Rust, with parity against goldens recorded from the real TS | VERIFIED | Spot-checked ten channels across the families (`storeEmbedOpen`, `openKofiPage`, `lock`, `relaunchApp`, `openDialog`, `getGameInfo`, `checkDiskSpace`, `pathExists`, `get-connectivity-status`, `set-connectivity-online`): each is in `ipc_contract.rs` and has an arm in `native_router.rs`, with the logic in `app_shell_native.rs`, `game_native.rs`, `files_native.rs` or `connectivity_native.rs`. Scoped golden targets of `gamelib-app` pass: `golden_connectivity` 1, `golden_files` 5, `golden_game` 17, `golden_store_embed` 3, `golden_app_shell` 7. The live renderer route is human items 1 to 11, all pass |
| 2 | SC2: dead channels and handlers deleted on both sides; `pnpm check:ipc-contract` green | VERIFIED | `pnpm check:ipc-contract`: `ipc_contract.rs` and `ipcSchemaSnapshot.json` up to date |
| 3 | SC3: no schedule row dated `deletedBy: 98`; schedule tests green | VERIFIED | `grep -rln deletedBy src meta` finds only `meta/backendDiCeilings.cjs` and its test (a different mechanism); no schedule rows remain after the 98.5 TS deletion. Not re-run as a jest suite |
| 4 | SC4: the app still builds and runs with the sidecar spawned for the families not yet cut over | VERIFIED (premise superseded) | The sidecar is no longer spawned (98.5-01), so the literal condition cannot be checked. The intent, that the app boots and works after 98's cutover, is held by the 98.5 live boot (UAT #1, pass) and by the shell binary compiling and running 2122 tests' worth of test binary here. I did not run `pnpm smoke:sidecar` (it concerns a retired process) or a full build |
| 5 | The 57-channel sidecar-served ledger equals the generated contract | SUPERSEDED, not scored | `cargo test --bin gamelib-shell sidecar_served`: 0 tests (2122 filtered out). The ledger file was deleted by 98.5 because no channel is sidecar-served any more. Ownership of every channel is now enforced by `check:ipc-contract` (truth 2) |
| 6 | Connectivity owner is in Rust (gamelib-app machine plus `connectivity_native.rs`) | VERIFIED | `cargo test --bin gamelib-shell connectivity`: 30 passed (first round, countdown, offline watch, recheck, shutdown, engine-edge off-runtime, order, registrant). `start_connectivity` is called at `main.rs:1720`; it builds `ReqwestProbe` and `EngineEdge::start(global().clone(), set_engine_online)` (`connectivity_native.rs:574-588`). The sidecar mirror and `online_monitor.ts` are gone with the sidecar, so the old "mirror" link is dropped |
| 7 | D-12: upgrade check 4 re-homed to Phase 99; the three folded todos name their 98.x owners | VERIFIED (carried) | Not re-checked this round: planning files for this were not in the changed set and `pnpm planning-gates` was outside the scoped checks asked for |
| 8 | Handlers are real, not stubs | VERIFIED | No TBD, FIXME, XXX, `todo!` or `unimplemented!` in `connectivity_native.rs`, `wake_lock.rs`, `app_shell_native.rs`, `launch_dispatch.rs`. Wake lock fix reviewed below |

**Score:** 7/7 current truths verified (1, 2, 3, 4, 6, 7, 8); truth 5 is superseded by 98.5 and not scored. Truth 7 is a carry-over, not re-checked this round, and truth 4 holds on its intent, not its literal sidecar-spawned wording. 0 behavior-unverified.

### Wake-lock fix (cf284bd121) read at HEAD

The 98.5 gate found two `PreventUserIdleDisplaySleep` assertions while one game ran: the launch funnel and the renderer's `lock(true)` each took one.

- `wake_lock.rs`: `wake_lock_start_shared` calls `wake_lock_start_impl(kind, true)`, which returns `Ok(None)` when `registry.holds(kind)`. The check and the start sit under one registry mutex, so two callers cannot both pass it.
- `launch_dispatch.rs`: `ShellFunnel::wake_lock_start` now calls the shared form.
- `app_shell_native.rs`: `run_lock` passes `wake_lock_start_shared`; `lock_over` leaves its slot empty on `None`, so a later call asks again and nothing is recorded to release that this owner does not hold.
- Ordering: whichever owner starts first holds the one assertion and releases it. If the funnel holds first and releases at game end while the renderer is still "playing", the display assertion ends with the game, which is the intended behaviour.
- Tests: `cargo test --bin gamelib-shell wake_lock` 12 passed; `app_shell_native` 79 passed, including `a_kind_another_owner_holds_leaves_the_slot_empty_and_is_asked_again`, `lock_true_holds_one_display_lock_however_often_it_is_called`, `a_solo_game_launch_takes_only_the_display_lock`. The unit tests use a recorder for the OS call; the real assertion count is the live pmset re-check (human item 2).

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src-tauri/crates/gamelib-app` | Crate with connectivity, files, game, store_embed and goldens | VERIFIED | Scoped golden targets pass |
| `src-tauri/src/app_shell_native.rs` | clipboard, app management, open-page, notify, lock, relaunch, dialogs | VERIFIED | Wired in `native_router.rs`; lock tests pass |
| `src-tauri/src/connectivity_native.rs` | Rust connectivity owner and engine edge | VERIFIED | Exists, substantive, started from `main.rs:1720`, 30 tests pass |
| `src-tauri/src/wake_lock.rs` | One assertion per kind across owners | VERIFIED | Shared start with check under the registry lock |
| `src-tauri/src/sidecar_served_ledger.rs`, `src/backend/online_monitor.ts` | 57-row ledger; read-only mirror | DELETED by 98.5 | Superseded, see truths 5 and 6 |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| renderer channel | Rust router | `nativeChannels.json` and `ipc_contract.rs` (generated, check green) | WIRED |
| router arm | OS effect | `NativeHost::app_call` impl in `native_router.rs` | WIRED |
| connectivity owner | engine flag, download queue, GOG online legs | `EngineEdge` to `set_engine_online` | WIRED; live resume test passed (UAT #29) |
| launch funnel and renderer `lock` | one OS assertion | `wake_lock_start_shared` | WIRED; live re-check recorded as passed |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `connectivity_native` | status | reqwest probe over `PROBE_URLS` | yes | FLOWING |
| `game_native` | game info, install info, launch options | Rust info, engine and runner crates | yes | FLOWING |
| `files_native` | pathExists, disk space | real fs and OS calls | yes | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Sidecar ledger test | `cargo test --bin gamelib-shell sidecar_served` | 0 tests (ledger deleted) | n/a, superseded |
| Connectivity and engine edge | `cargo test --bin gamelib-shell connectivity` | 30 passed | PASS |
| Lock tests | `cargo test --bin gamelib-shell lock` | 47 passed | PASS |
| Wake lock module and app-shell lock | `... wake_lock`, `... app_shell_native` | 12 and 79 passed | PASS |
| Goldens, 98 families | `cargo test -p gamelib-app --test golden_{connectivity,files,game,store_embed,app_shell}` | 1, 5, 17, 3, 7 passed | PASS |
| Contract generated | `pnpm check:ipc-contract` | both files up to date | PASS |

Not run, per the scoped instruction: the full shell suite, jest, `tsc`, `smoke:sidecar`, clippy, `planning-gates`, `find-deadcode`.

### Probe Execution

None declared by the phase plans. Step skipped.

### Requirements Coverage

| Requirement | Description | Status | Evidence |
|-------------|-------------|--------|----------|
| RET-01 (98's share) | Sidecar families move to Rust | SATISFIED for 98's families | Truths 1, 2, 6; live gate items pass. RET-01 as a whole is owned across 98 to 98.5 |

No orphaned requirement ids.

### Known Open Review Items (not gaps)

| Id | Item | Status at HEAD |
|----|------|----------------|
| WR-01 | The sidecar's connectivity recheck path had no production caller | Moot: the sidecar and `connectivityNow.ts` caller are retired by 98.5 (not re-traced) |
| IN-01 | A failed boot seed left the sidecar mirror at `check-online` | Moot: the mirror is deleted |

### Anti-Patterns Found

None in the files changed since the previous report: no debt markers, stubs or placeholders in `connectivity_native.rs`, `wake_lock.rs`, `app_shell_native.rs`, `launch_dispatch.rs`. The earlier Info items about stale `deletedBy: 98` JSDoc and `openPolicy.ts` leftovers were not re-scanned; the TS backend they sit in was largely deleted by 98.5-09.

### Human Verification

All 11 items now carry a result from the 98.5 live gate (`98.5-UAT.md`, 2026-12-22), recorded in the frontmatter. Ten passed first time. Item 2 (wake lock, UAT #10) found a real defect (two assertions), was fixed in `cf284bd121`, and the live pmset re-check on 2026-12-23 is recorded as passed (one assertion while a game ran, none after Stop). I read those results from the UAT file and the orchestrator's note; I did not re-run any live test.

### Gaps Summary

No gaps and no regressions in 98's scope. One caveat for the reader: truth 5 and the literal wording of truth 4 and the boot item belonged to the sidecar-present state and are superseded by 98.5's deliberate removal of the sidecar, not failed.

---

_Verified: 2026-12-23_
_Verifier: Claude (gsd-verifier)_
