---
phase: 91-epic-legendary-runner
verified: 2026-12-12T12:00:00Z
status: passed
score: 4/4 roadmap success criteria verified at HEAD (SC1, SC2, SC3, SC4), plus the 4 gap-closure truths (G1, G2, G-91-1 CI, STO-01 traceability)
covered_files: [".github/workflows/rust-test.yml",".planning/phases/91-epic-legendary-runner/91-01-PLAN.md",".planning/phases/91-epic-legendary-runner/91-01-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-02-PLAN.md",".planning/phases/91-epic-legendary-runner/91-02-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-03-PLAN.md",".planning/phases/91-epic-legendary-runner/91-03-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-04-PLAN.md",".planning/phases/91-epic-legendary-runner/91-04-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-05-PLAN.md",".planning/phases/91-epic-legendary-runner/91-05-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-06-PLAN.md",".planning/phases/91-epic-legendary-runner/91-06-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-07-PLAN.md",".planning/phases/91-epic-legendary-runner/91-07-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-08-PLAN.md",".planning/phases/91-epic-legendary-runner/91-08-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-09-PLAN.md",".planning/phases/91-epic-legendary-runner/91-09-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-10-PLAN.md",".planning/phases/91-epic-legendary-runner/91-10-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-11-PLAN.md",".planning/phases/91-epic-legendary-runner/91-11-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-12-PLAN.md",".planning/phases/91-epic-legendary-runner/91-12-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-13-PLAN.md",".planning/phases/91-epic-legendary-runner/91-13-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-14-PLAN.md",".planning/phases/91-epic-legendary-runner/91-14-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-15-PLAN.md",".planning/phases/91-epic-legendary-runner/91-15-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-16-PLAN.md",".planning/phases/91-epic-legendary-runner/91-16-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-17-PLAN.md",".planning/phases/91-epic-legendary-runner/91-17-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-18-PLAN.md",".planning/phases/91-epic-legendary-runner/91-18-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-19-PLAN.md",".planning/phases/91-epic-legendary-runner/91-19-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-20-PLAN.md",".planning/phases/91-epic-legendary-runner/91-20-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-21-PLAN.md",".planning/phases/91-epic-legendary-runner/91-21-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-22-PLAN.md",".planning/phases/91-epic-legendary-runner/91-22-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-23-PLAN.md",".planning/phases/91-epic-legendary-runner/91-23-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-24-PLAN.md",".planning/phases/91-epic-legendary-runner/91-24-SUMMARY.md","knip.jsonc","meta/__tests__/legendaryRedact.test.ts","meta/__tests__/rustTestWorkflow.test.ts","meta/captureLegendaryTranscripts.ts","meta/legendaryRedact.ts","package.json","src-tauri/Cargo.lock","src-tauri/Cargo.toml","src-tauri/crates/README.md","src-tauri/crates/gamelib-launch/Cargo.toml","src-tauri/crates/gamelib-launch/src/lib.rs","src-tauri/crates/gamelib-launch/src/move_install.rs","src-tauri/crates/gamelib-launch/src/prepare/epic.rs","src-tauri/crates/gamelib-launch/src/runner/call_runner.rs","src-tauri/crates/gamelib-launch/tests/move_install_real.rs","src-tauri/crates/gamelib-launch/tests/utils_pieces.rs","src-tauri/crates/gamelib-legendary-cli/Cargo.toml","src-tauri/crates/gamelib-legendary-cli/src/main.rs","src-tauri/crates/gamelib-legendary-cli/tests/cli.rs","src-tauri/crates/gamelib-legendary/Cargo.toml","src-tauri/crates/gamelib-legendary/src/bin/legendary_stub.rs","src-tauri/crates/gamelib-legendary/src/command.rs","src-tauri/crates/gamelib-legendary/src/ctx.rs","src-tauri/crates/gamelib-legendary/src/disk/assets.rs","src-tauri/crates/gamelib-legendary/src/disk/installed.rs","src-tauri/crates/gamelib-legendary/src/disk/metadata.rs","src-tauri/crates/gamelib-legendary/src/disk/mod.rs","src-tauri/crates/gamelib-legendary/src/disk/third_party.rs","src-tauri/crates/gamelib-legendary/src/disk/user.rs","src-tauri/crates/gamelib-legendary/src/eos.rs","src-tauri/crates/gamelib-legendary/src/extra.rs","src-tauri/crates/gamelib-legendary/src/game/egl_sync.rs","src-tauri/crates/gamelib-legendary/src/game/import.rs","src-tauri/crates/gamelib-legendary/src/game/install.rs","src-tauri/crates/gamelib-legendary/src/game/mod.rs","src-tauri/crates/gamelib-legendary/src/game/move_install.rs","src-tauri/crates/gamelib-legendary/src/game/repair.rs","src-tauri/crates/gamelib-legendary/src/game/save_path.rs","src-tauri/crates/gamelib-legendary/src/game/sync_saves.rs","src-tauri/crates/gamelib-legendary/src/game/uninstall.rs","src-tauri/crates/gamelib-legendary/src/game/update.rs","src-tauri/crates/gamelib-legendary/src/lib.rs","src-tauri/crates/gamelib-legendary/src/library.rs","src-tauri/crates/gamelib-legendary/src/parse/classify.rs","src-tauri/crates/gamelib-legendary/src/parse/js.rs","src-tauri/crates/gamelib-legendary/src/parse/mod.rs","src-tauri/crates/gamelib-legendary/src/parse/output.rs","src-tauri/crates/gamelib-legendary/src/parse/progress.rs","src-tauri/crates/gamelib-legendary/src/progress_sink.rs","src-tauri/crates/gamelib-legendary/src/runner.rs","src-tauri/crates/gamelib-legendary/src/stores.rs","src-tauri/crates/gamelib-legendary/src/testing.rs","src-tauri/crates/gamelib-legendary/tests/common/mod.rs","src-tauri/crates/gamelib-legendary/tests/eos_stub.rs","src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--enable--linux-invalid-prefix-answers-not-enabled.json","src-tauri/crates/gamelib-legendary/tests/flows_stub.rs","src-tauri/crates/gamelib-legendary/tests/golden_argv.rs","src-tauri/crates/gamelib-legendary/tests/golden_classify.rs","src-tauri/crates/gamelib-legendary/tests/golden_eos.rs","src-tauri/crates/gamelib-legendary/tests/golden_extra.rs","src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs","src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs","src-tauri/crates/gamelib-legendary/tests/golden_library.rs","src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs","src-tauri/crates/gamelib-legendary/tests/golden_move.rs","src-tauri/crates/gamelib-legendary/tests/golden_progress.rs","src-tauri/crates/gamelib-legendary/tests/runner_stub.rs","src-tauri/crates/gamelib-legendary/tests/scaffold.rs","src-tauri/crates/gamelib-legendary/tests/shutdown_install_stub.rs","src-tauri/crates/gamelib-legendary/tests/shutdown_stub.rs","src-tauri/crates/gamelib-legendary/tests/transcripts.rs","src-tauri/crates/gamelib-proc/src/spec.rs","src-tauri/src/ipc_contract.rs","src-tauri/src/launch_dispatch.rs","src-tauri/src/legendary_dispatch.rs","src-tauri/src/main.rs","src-tauri/src/rust_dispatch.rs","src/backend/__tests__/cargoFeatures.test.ts","src/backend/__tests__/dialogOptionForwarding.test.ts","src/backend/__tests__/legendaryChannelParity.test.ts","src/backend/__tests__/legendaryFixtureRedaction.test.ts","src/backend/__tests__/legendaryShimSchedule.test.ts","src/backend/__tests__/tauriShellSource.test.ts","src/backend/legendaryrust/__tests__/flows.shims.test.ts","src/backend/legendaryrust/auth.ts","src/backend/legendaryrust/cacheShims.ts","src/backend/legendaryrust/flows.ts","src/backend/legendaryrust/libraryShims.ts","src/backend/legendaryrust/progressFrames.ts","src/backend/legendaryrust/saveShims.ts","src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts","src/backend/sidecar/__tests__/rendererAllowList.test.ts","src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts","src/backend/sidecar/handlers.ts","src/backend/sidecar/sidecarRpc.ts","src/backend/storeManagers/legendary/legendaryRuntime.ts","src/backend/storeManagers/legendary/mirror/LegendaryLibraryMirror.ts","src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts","src/backend/testUtils/legendaryOracle/harness.ts","src/backend/testUtils/legendaryOracle/scriptedRunner.ts","src/common/types/ipc/rustInvoke.ts","src/common/types/ipc/sidecarInternal.ts","src/common/types/sidecarTransport.ts"]
covered_digest: "v4:sha256:6b5ede20a2271e8a6e5665c6a404847f934232ad10ec428171d202180571a46d"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 5/5 in-scope must-haves verified (SC4 and the sign-in/launch halves deferred to 91.1)
  gaps_closed:
    - "SC4 (deferred last time): the legendary TypeScript and its sidecar registrations are deleted — delivered by 91.2-14 (292424bafc)"
    - "SC1 sign-in half and SC2 launch half (deferred last time): delivered by 91.1 (golden_login, golden_logout, golden_launch) and proven live on the signed build"
    - "All five human_verification items from the 2026-12-03 report: now recorded pass in 91-UAT.md (5/5, complete)"
  gaps_remaining: []
  regressions: []
deferred: []
advisory:
  - finding: "WR-01 (91-REVIEW.md round 3, open): join_path(true, ..) lets `..` pop a Windows drive root and answers a path on the current drive"
    category: other
    reason: "Re-read call_runner.rs:229-284 at HEAD: only the UNC root is protected; there is no drive_root handling, so the finding still holds. Not a must-have failure: no must-have names drive-root `..` handling, and a user-chosen move folder containing `..` is unlikely. Recorded in 91-REVIEW-DISPOSITION.md as open."
    evidence_status: "reproduced by the reviewer with a scratch compile; not reproduced here"
  - finding: "WR-02 (91-REVIEW.md round 3, open): the derived Windows move progress (bytes, ETA) follows one file, not the tree"
    category: other
    reason: "robocopy_bytes_and_eta still present at move_install.rs:342 and used at the observer. No must-have requires cumulative progress; the 91.2 live gate scored move on macOS only. Windows live progress is Phase 99. Recorded open in the disposition ledger."
    evidence_status: "code reading plus the delta text acknowledging the limit"
  - finding: "A FIXME comment with no follow-up reference sits at gamelib-legendary/src/game/save_path.rs:189 (ported from the TS: 'this isn't really that safe')"
    category: other
    reason: "The debt-marker gate (TBD/FIXME/XXX with no issue/PR/DEF- reference) is scoped to files the phase modified. save_path.rs was created by 91.2-07 and edited by 91.2-09, never by a Phase 91 plan (git log --follow shows only 91.2 commits), so it does not block Phase 91. Phase 91.2's verifier or the next touch should reword it or point it at a todo. The eos/deltas.json fixture also quotes the word FIXME in prose (a 91.1-22/91.2-04 file); that is a quote, not a marker."
    evidence_status: "grep over the phase-owned trees"
---

# Phase 91: Epic (legendary) runner Verification Report

**Phase Goal:** Epic sign-in, library and game management run from Rust over the bundled legendary binary.
**Verified:** 2026-12-12
**Status:** passed
**Re-verification:** Yes. The 2026-12-03 report (human_needed) went stale because Phases 91.1 and 91.2 changed or deleted 13 of its covered files. This run checks the current tree at HEAD (`953114567b`).

The 2026-12-03 report scoped Phase 91 to its D-21 half (the crate, parsers, flows, EOS ops and download-manager shims) and deferred three halves to 91.1/91.2. Those halves are now delivered and proven, and the five human items it left open are recorded as passed in `91-UAT.md` (5/5). I did not take the UAT file's word for the code: I re-ran the crate, CLI, shell and JS targets myself and spot-checked the deletions and wiring. All of them are green.

## Goal Achievement

### Observable Truths (ROADMAP Phase 91 Success Criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | A user can sign in to Epic, see their library, and install, update, repair, move and uninstall a game | VERIFIED | Library/install/update/repair/move/uninstall (91's half): `golden_library` 26, `golden_library_runner` 8, `golden_flows_install` 16, `golden_flows_other` 24, `golden_move` 15, `flows_stub` 8, `mirror` 15 all pass in this run. Sign-in half (91.1): `golden_login` 12, `golden_logout` 6 pass. Shell dispatch: `cargo test --bin gamelib-shell legendary` 76 passed. Live: `91-HUMAN-UAT.md` items 1-4 pass on signed v0.15.5 (sign-out/in with cookie census, install, Verify, Move, Import, uninstall through the queue, no Keychain prompt, state survives upgrade); `91-UAT.md` item 1 pass. |
| SC2 | An Epic game launches; the EOS overlay installs, updates and is removed live on macOS; per-game enable and the overlay launch env match goldens on Windows and Linux; the in-game overlay is Phase 99 | VERIFIED | Launch (91.1): `golden_launch` 11, `mac_post_steps` 8 pass. EOS: `golden_eos` 12, `eos_stub` 4, `golden_extra` 20 pass. Live macOS: HUMAN-UAT item 2 launched SOMA (native) and Trash Goblin (CrossOver) from GameLib, item 4 installed and removed the EOS overlay (`EOS Overlay removed`). Windows live: `91-UAT.md` item 5 pass on a Windows 11 host against real legendary 0.21.0 (every runner argv matched its golden; HKCU `OverlayPath` written and cleared). In-game overlay stays Phase 99 by the criterion's own text. |
| SC3 | Output parsers pass against real captured legendary transcripts | VERIFIED | `transcripts` 3, `golden_progress` 6, `golden_classify` 2, `golden_argv` 3 pass. `legendaryFixtureRedaction` jest passes; `91-UAT.md` item 2 records the literal-scan arm passing on the capture machine. The network-down transcript is a real capture (HUMAN-UAT item 5, `source: real`, `owedLive: false`). |
| SC4 | The legendary TypeScript and its sidecar registrations are deleted | VERIFIED (delivered by 91.2) | `git log --diff-filter=D` shows `src/backend/storeManagers/legendary/games.ts`, `libraryRig.ts`, `installShimCutover.test.ts` and the nine `__tests__/oracle/*.oracle.test.ts` deleted by `292424bafc refactor(91.2-14): delete the Epic TypeScript (D-42)`. `git ls-files` finds no `eosOverlayFlowRegistration`, `installedJsonWatcher` or legendary `user/library/setup/games/eos` TS. What remains under `src/backend/storeManagers/legendary/` is `legendaryRuntime.ts`, `stores.ts`, `mirror/` and `router/` (the Rust-backed runtime, the mirror and the router, none of them legendary logic). `legendaryPortComplete.test.ts` passes. |
| G1 | The phase leaves the repo's CI gates green (`pnpm find-deadcode` ratchet) | VERIFIED | `pnpm find-deadcode`: `PASS (307 baselined knip findings; ...)` (one fewer than 308 last time, so nothing was added). `pnpm check:ipc-contract` up to date. `pnpm planning-gates` 12/12. |
| G2 | No unreferenced debt marker is left in a file this phase modified | VERIFIED (with an out-of-scope advisory) | No TBD/FIXME/XXX in any file a Phase 91 plan touched. The one hit, `save_path.rs:189`, was created by 91.2 (see Advisory). |
| G3 | Three-OS CI is green (UAT gap G-91-1) | VERIFIED | `91-UAT.md` item 3: `rust-test.yml` run 47884680847 on `a18343968` green on macOS, Linux and Windows (attempt 2; attempt 1 hit only the pre-existing G4 PowerShell timeout). `meta/__tests__/rustTestWorkflow.test.ts` passes here. |
| G4 | STO-01 traceability: the requirement is marked complete only after the live gate | VERIFIED | `REQUIREMENTS-v0.11.md` line 41 reads `[x] **STO-01**` and line 82 reads `\| STO-01 \| Phase 91 \| Complete \|`. Flipped by 91.2 after the live gate passed 6/6, as the ROADMAP 91.1 "Carried from 91" rule required. |

**Score:** 4/4 roadmap success criteria, 8/8 truths including the gap-closure rows. Behavior-unverified: 0.

Behavior-dependent truths (cancel, shutdown, MemoryError retry, abort, Registrant) all have a passing test in this run: `shutdown_stub` 1, `shutdown_install_stub` 1, `flows_stub` 8, `idle_bound` 9, `golden_flows_install` 16. No truth rests on symbol presence alone, so there is no PRESENT_BEHAVIOR_UNVERIFIED item.

### Deferred Items

None. Last time's two deferred rows (SC4; SC1 sign-in/SC2 launch) are now delivered by 91.1/91.2 and verified above.

### Superseded Phase 91 Artifacts (not scored missing)

13 of the 152 files covered by the 2026-12-03 report no longer exist. Each is accounted for:

| Gone file(s) | Why | Evidence |
|---|---|---|
| `src/backend/storeManagers/legendary/games.ts` | Deleted with the Epic TS (SC4) | `292424bafc` (91.2-14) |
| `src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts`, the nine `__tests__/oracle/*.oracle.test.ts` files | They tested the TS side; the same expectations now live in the Rust `golden_*` tests over the same `tests/fixtures/golden/**` JSON | `292424bafc`; `golden_*` tests pass here |
| `src/backend/testUtils/legendaryOracle/libraryRig.ts` | TS oracle rig, deleted with the TS | `292424bafc` |
| `src/backend/__tests__/oracle/oracleCommon.ts` | Retired by Phase 90.1 | `dd9c355ceb` (90.1-26) |

`src/backend/testUtils/legendaryOracle/harness.ts` and `scriptedRunner.ts` survive, and `harness.test.ts` passes.

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `src-tauri/crates/gamelib-legendary/` | Epic crate: argv, parsers, runner seam, disk readers, library, install/update/repair/move/uninstall/import, EOS ops, extra info | VERIFIED | lib 119 tests + 28 integration binaries, 0 failed. Substantive and wired (shell dispatch tests pass). |
| `src-tauri/crates/gamelib-legendary-cli/` | CLI over the crate | VERIFIED | `main.rs` 4, `tests/cli.rs` 10, 0 failed |
| `src-tauri/crates/gamelib-launch/src/move_install.rs` | Shared move-install; the old-folder delete goes through `gamelib-safety` | VERIFIED | `use gamelib_safety::remove::{check_removal, remove_tree}` at :46; `move_install_real` is covered by the three-OS CI run |
| `src-tauri/crates/gamelib-launch/src/prepare/epic.rs` | Epic status counts `major_outage` as offline (D-27) | VERIFIED | `OFFLINE_STATUSES = ["major_outage", "major"]` at :40 |
| `src-tauri/src/legendary_dispatch.rs` | Shell dispatch for the legendary ops | VERIFIED | 76 shell tests pass, including bad-args, not-ready and scripted-runner replays |
| `src/backend/legendaryrust/*` | Typed shims (flows, auth, library, cache, save, progress frames) | VERIFIED | `flows.shims.test.ts` and `legendaryShimSchedule.test.ts` pass |
| `src-tauri/crates/gamelib-legendary/tests/fixtures/{golden,transcripts,recorded}` | Real captures plus TS-recorded goldens | VERIFIED | present; replayed by every golden test |
| `meta/legendaryRedact.ts`, `meta/captureLegendaryTranscripts.ts`, `knip.jsonc` entry | Capture tooling and redaction | VERIFIED | redaction jests pass; `find-deadcode` PASS |
| `91-HUMAN-UAT.md` | Live gate contract | VERIFIED | `status: complete`, items 1-6 scored pass on signed v0.15.5 |
| `91-VALIDATION.md` | Executed-state contract | VERIFIED | `status: validated` |

### Key Link Verification

| From | To | Via | Status |
|---|---|---|---|
| Renderer/sidecar legendary calls | Rust ops | `rustInvoke` legendary channels (`legendaryrust/*` shims, `legendary_dispatch.rs`) | WIRED (`legendaryChannelParity` jest, shell legendary tests) |
| Rust install/update progress | renderer | legendary stderr -> `parse/progress.rs` -> `progress_sink` -> `legendaryProgress` frame -> `progressFrames.ts` (registered in `sidecar/handlers.ts:101`) | WIRED (`golden_progress`, `shutdown_install_stub`, `flows_stub`) |
| Library mirror | sidecar | `registerLegendaryLibraryMirror` (`handlers.ts:99`) | WIRED (`mirror` 15, `LegendaryLibraryMirror` tests) |
| Move (Windows robocopy) | `gamelib-safety` | `check_removal` then `remove_tree` | WIRED (`move_install.rs:46`) |
| `package.json capture:legendary` | `meta/captureLegendaryTranscripts.ts` | knip entry | WIRED (`find-deadcode` PASS) |
| Legendary TS | sidecar registrations | (deleted) | ABSENT by design (SC4) |

### Data-Flow Trace (Level 4)

Library: `legendary` runner output -> `library.rs` -> in-memory library -> mirror full frame -> renderer. FLOWING in the live gate (`Game list updated, got 20 games & DLCs`, operator saw Epic titles, `legendary library mirror: full frame sent` once per launch). Install progress: FLOWING (HUMAN-UAT item 2: 11 progress lines to `100%/138.60MB`; item 1: 19 progress lines before the kill, auto-resume at `0.16%`). No hollow props or static fallbacks found.

### Behavioral Spot-Checks (run in this verification)

| Behavior | Command | Result | Status |
|---|---|---|---|
| Crate goldens, stubs, SC3 replay, shutdown/cancel | `cargo test -p gamelib-legendary --features gamelib-legendary/harness --no-fail-fast` | lib 119; bits32_frame 11; bundled_bin 1; cache_ops 11; eos_stub 4; flows_stub 8; golden_argv 3; golden_classify 2; golden_eos 12; golden_extra 20; golden_flows_install 16; golden_flows_other 24; golden_launch 11; golden_library 26; golden_library_runner 8; golden_login 12; golden_logout 6; golden_move 15; golden_progress 6; idle_bound 9; mac_post_steps 8; mirror 15; runner_stub 5; scaffold 16; shutdown_install_stub 1; shutdown_stub 1; third_party 11; transcripts 3; watcher 7; every binary `0 failed`. The first run hit my own 900 s wrapper timeout while compiling the CLI, so the CLI ran separately | PASS |
| CLI | `cargo test -p gamelib-legendary-cli --features gamelib-legendary/harness` | main.rs 4, cli.rs 10, 0 failed | PASS |
| Shell dispatch | `cargo test --bin gamelib-shell legendary` | `76 passed; 0 failed` | PASS |
| Phase JS suites | `pnpm exec jest --runTestsByPath` over 8 files (redaction x2, rustTestWorkflow, flows.shims, channelParity, fixtureRedaction, harness, portComplete, shimSchedule) | `Test Suites: 8 passed; Tests: 267 passed` | PASS |
| Dead-code ratchet | `pnpm find-deadcode` | `PASS (307 baselined knip findings; ...)` | PASS |
| IPC contract | `pnpm check:ipc-contract` | both artifacts up to date | PASS |
| Planning gates | `pnpm planning-gates` | 12/12 | PASS |

I did not run the full jest or cargo suites. The orchestrator's 4 jest failures come from Phase 92-06's in-flight gog oracle files and are not counted against Phase 91. `legendaryShimSchedule.test.ts` passes here.

### Probe Execution

No Phase 91 plan declares a `scripts/*/tests/probe-*.sh`. SKIPPED.

### Requirements Coverage

The requirements file is `.planning/REQUIREMENTS-v0.11.md` (there is no `.planning/REQUIREMENTS.md` in this tree).

| Requirement | Source Plans | Description | Status | Evidence |
|---|---|---|---|---|
| STO-01 | all 24 plans (91-01..91-24 each carry `requirements: [STO-01]`; I checked every PLAN file, none lacks it) | Epic (legendary): sign-in, library, install/update/repair/move/uninstall, launch and the EOS overlay work as before | SATISFIED | SC1-SC4 above; live gate 6/6 on signed v0.15.5 (`91-HUMAN-UAT.md`), 5/5 UAT. `[x]` and `Complete` in `REQUIREMENTS-v0.11.md` (lines 41, 82) |

All IDs are accounted for. STO-01 is the only requirement mapped to Phase 91, so there are no orphaned requirements.

One scoped caveat, recorded by the live gate and not a gap: item 3's Update half was blocked by D-36 (the operator had no title with a pending update, a named input gap), so the live update flow was never exercised on macOS. The update path is covered by `golden_flows_install`/`golden_flows_other`/`flows_stub` and the Windows host run (`91-UAT.md` item 5: `list_updateable` then `update` answered as expected). I treat that as an accepted, operator-recorded limit that does not hold STO-01.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|---|---|---|---|---|
| `src-tauri/crates/gamelib-legendary/src/game/save_path.rs` | 189 | `FIXME (the TS)` with no issue/PR/DEF- reference | Warning (not a Phase 91-modified file; a 91.2 file) | Fails the debt-marker gate if the gate is ever pointed at 91.2's file set. Reword or reference a todo. |
| `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` | 229-284 | WR-01: `join_path(true, ..)` drops the drive on `..` | Warning (open in the disposition ledger) | Wrong path only for a configured folder containing `..` on Windows |
| `src-tauri/crates/gamelib-launch/src/move_install.rs` | 315-342 | WR-02: Windows move bytes/ETA follow one file | Warning (open in the disposition ledger) | Misleading progress figure on Windows moves; blank would be honest |
| `91-REVIEW-DISPOSITION.md` | - | IN-01..IN-04 open | Info | cosmetic |

No blocker. None of the three warnings is named by a must-have, so they are advisory per the orchestrator's instruction.

### Human Verification Required

None open. Every item from the 2026-12-03 report is recorded pass in `91-UAT.md` (5/5, `status: complete`), and `91-HUMAN-UAT.md` items 1-6 are `status: complete`. `91-SECURITY.md` reads `threats_open: 0` (ASVS L1, against HEAD on 2026-12-12).

### Bookkeeping Observations (not gaps)

- `.planning/ROADMAP.md` line 202 still reads `- [ ] **Phase 91: ...** ... human UAT owed (test 1 on the signed 91.2 build, test 5 on a Windows host)`. Both are now done, so the checkbox and the trailing text are stale. The orchestrator should flip it on completion; I did not edit ROADMAP.
- `91-REVIEW.md` round 3 has WR-01 and WR-02 still `open` in `91-REVIEW-DISPOSITION.md`. They have not been triaged to `fixed` or `deferred`.
- Windows host evidence in `91-UAT.md` item 5 notes the Windows Game Job kill was not covered (launch is 91.1) and one unreproduced `eos_is_enabled` true answer. Both are recorded there; neither is a Phase 91 must-have.

### Gaps Summary

No gaps. The phase goal holds at HEAD: Epic sign-in, library and game management run from Rust over the bundled legendary binary, the legendary TypeScript is gone, the output parsers pass against real transcripts, and the live gate passed on a signed build. Status is `passed` because the human-verification section is empty. The three advisory warnings above should be triaged, but they do not block the phase.

---

_Verified: 2026-12-12_
_Verifier: Claude (gsd-verifier)_
