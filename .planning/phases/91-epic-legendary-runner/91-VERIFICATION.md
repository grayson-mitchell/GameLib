---
phase: 91-epic-legendary-runner
verified: 2026-12-02T12:00:00Z
status: gaps_found
score: 3/3 in-scope must-haves verified (SC4 deferred to Phase 91.1)
covered_files: [".github/workflows/rust-test.yml",".planning/phases/91-epic-legendary-runner/91-01-PLAN.md",".planning/phases/91-epic-legendary-runner/91-01-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-02-PLAN.md",".planning/phases/91-epic-legendary-runner/91-02-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-03-PLAN.md",".planning/phases/91-epic-legendary-runner/91-03-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-04-PLAN.md",".planning/phases/91-epic-legendary-runner/91-04-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-05-PLAN.md",".planning/phases/91-epic-legendary-runner/91-05-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-06-PLAN.md",".planning/phases/91-epic-legendary-runner/91-06-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-07-PLAN.md",".planning/phases/91-epic-legendary-runner/91-07-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-08-PLAN.md",".planning/phases/91-epic-legendary-runner/91-08-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-09-PLAN.md",".planning/phases/91-epic-legendary-runner/91-09-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-10-PLAN.md",".planning/phases/91-epic-legendary-runner/91-10-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-11-PLAN.md",".planning/phases/91-epic-legendary-runner/91-11-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-12-PLAN.md",".planning/phases/91-epic-legendary-runner/91-12-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-13-PLAN.md",".planning/phases/91-epic-legendary-runner/91-13-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-14-PLAN.md",".planning/phases/91-epic-legendary-runner/91-14-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-15-PLAN.md",".planning/phases/91-epic-legendary-runner/91-15-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-16-PLAN.md",".planning/phases/91-epic-legendary-runner/91-16-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-17-PLAN.md",".planning/phases/91-epic-legendary-runner/91-17-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-18-PLAN.md",".planning/phases/91-epic-legendary-runner/91-18-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-19-PLAN.md",".planning/phases/91-epic-legendary-runner/91-19-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-20-PLAN.md",".planning/phases/91-epic-legendary-runner/91-20-SUMMARY.md","meta/__tests__/legendaryRedact.test.ts","meta/__tests__/rustTestWorkflow.test.ts","meta/captureLegendaryTranscripts.ts","meta/legendaryRedact.ts","package.json","src-tauri/Cargo.lock","src-tauri/Cargo.toml","src-tauri/crates/README.md","src-tauri/crates/gamelib-launch/Cargo.toml","src-tauri/crates/gamelib-launch/src/lib.rs","src-tauri/crates/gamelib-launch/src/move_install.rs","src-tauri/crates/gamelib-launch/src/prepare/epic.rs","src-tauri/crates/gamelib-launch/tests/move_install_real.rs","src-tauri/crates/gamelib-launch/tests/utils_pieces.rs","src-tauri/crates/gamelib-legendary-cli/Cargo.toml","src-tauri/crates/gamelib-legendary-cli/src/main.rs","src-tauri/crates/gamelib-legendary-cli/tests/cli.rs","src-tauri/crates/gamelib-legendary/Cargo.toml","src-tauri/crates/gamelib-legendary/src/bin/legendary_stub.rs","src-tauri/crates/gamelib-legendary/src/command.rs","src-tauri/crates/gamelib-legendary/src/ctx.rs","src-tauri/crates/gamelib-legendary/src/disk/assets.rs","src-tauri/crates/gamelib-legendary/src/disk/installed.rs","src-tauri/crates/gamelib-legendary/src/disk/metadata.rs","src-tauri/crates/gamelib-legendary/src/disk/mod.rs","src-tauri/crates/gamelib-legendary/src/disk/third_party.rs","src-tauri/crates/gamelib-legendary/src/disk/user.rs","src-tauri/crates/gamelib-legendary/src/eos.rs","src-tauri/crates/gamelib-legendary/src/extra.rs","src-tauri/crates/gamelib-legendary/src/game/egl_sync.rs","src-tauri/crates/gamelib-legendary/src/game/import.rs","src-tauri/crates/gamelib-legendary/src/game/install.rs","src-tauri/crates/gamelib-legendary/src/game/mod.rs","src-tauri/crates/gamelib-legendary/src/game/move_install.rs","src-tauri/crates/gamelib-legendary/src/game/repair.rs","src-tauri/crates/gamelib-legendary/src/game/sync_saves.rs","src-tauri/crates/gamelib-legendary/src/game/uninstall.rs","src-tauri/crates/gamelib-legendary/src/game/update.rs","src-tauri/crates/gamelib-legendary/src/lib.rs","src-tauri/crates/gamelib-legendary/src/library.rs","src-tauri/crates/gamelib-legendary/src/parse/classify.rs","src-tauri/crates/gamelib-legendary/src/parse/js.rs","src-tauri/crates/gamelib-legendary/src/parse/mod.rs","src-tauri/crates/gamelib-legendary/src/parse/output.rs","src-tauri/crates/gamelib-legendary/src/parse/progress.rs","src-tauri/crates/gamelib-legendary/src/progress_sink.rs","src-tauri/crates/gamelib-legendary/src/runner.rs","src-tauri/crates/gamelib-legendary/src/stores.rs","src-tauri/crates/gamelib-legendary/src/testing.rs","src-tauri/crates/gamelib-legendary/tests/common/mod.rs","src-tauri/crates/gamelib-legendary/tests/eos_stub.rs","src-tauri/crates/gamelib-legendary/tests/flows_stub.rs","src-tauri/crates/gamelib-legendary/tests/golden_argv.rs","src-tauri/crates/gamelib-legendary/tests/golden_classify.rs","src-tauri/crates/gamelib-legendary/tests/golden_eos.rs","src-tauri/crates/gamelib-legendary/tests/golden_extra.rs","src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs","src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs","src-tauri/crates/gamelib-legendary/tests/golden_library.rs","src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs","src-tauri/crates/gamelib-legendary/tests/golden_move.rs","src-tauri/crates/gamelib-legendary/tests/golden_progress.rs","src-tauri/crates/gamelib-legendary/tests/runner_stub.rs","src-tauri/crates/gamelib-legendary/tests/scaffold.rs","src-tauri/crates/gamelib-legendary/tests/shutdown_install_stub.rs","src-tauri/crates/gamelib-legendary/tests/shutdown_stub.rs","src-tauri/crates/gamelib-legendary/tests/transcripts.rs","src-tauri/src/ipc_contract.rs","src-tauri/src/launch_dispatch.rs","src-tauri/src/legendary_dispatch.rs","src-tauri/src/main.rs","src-tauri/src/rust_dispatch.rs","src/backend/__tests__/cargoFeatures.test.ts","src/backend/__tests__/dialogOptionForwarding.test.ts","src/backend/__tests__/legendaryChannelParity.test.ts","src/backend/__tests__/legendaryFixtureRedaction.test.ts","src/backend/__tests__/legendaryShimSchedule.test.ts","src/backend/__tests__/oracle/oracleCommon.ts","src/backend/__tests__/tauriShellSource.test.ts","src/backend/legendaryrust/__tests__/flows.shims.test.ts","src/backend/legendaryrust/flows.ts","src/backend/legendaryrust/progressFrames.ts","src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts","src/backend/sidecar/__tests__/rendererAllowList.test.ts","src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts","src/backend/sidecar/handlers.ts","src/backend/sidecar/sidecarRpc.ts","src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/argv.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/extra.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/library.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/libraryRunner.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/move.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/progress.oracle.test.ts","src/backend/storeManagers/legendary/games.ts","src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts","src/backend/testUtils/legendaryOracle/harness.ts","src/backend/testUtils/legendaryOracle/libraryRig.ts","src/backend/testUtils/legendaryOracle/scriptedRunner.ts","src/common/types/ipc/rustInvoke.ts","src/common/types/ipc/sidecarInternal.ts","src/common/types/sidecarTransport.ts"]
covered_digest: "v4:sha256:0cd3f7cb0085f9091245cdc01154c7bb74f7ee639009de76a98c4b3f9933a8cf"
behavior_unverified: 0
overrides_applied: 0
gaps:
  - truth: "The phase leaves the repo's CI gates green (VALIDATION 'Before verify-work: pnpm find-deadcode ratchet'; lint.yml and .husky/pre-push both run it)"
    status: failed
    reason: "pnpm find-deadcode exits 1 with six NEW knip findings, all in files Phase 91 added. Plan 91-06 logged the first five in deferred-items.md as '91-03's findings' and nothing fixed them; 91-19/91-20 added the sixth."
    artifacts:
      - path: "meta/legendaryRedact.ts"
        issue: "exports joinPipe, redactText and types PlaceholderName, ReplaceCounts reported unused"
      - path: "meta/captureLegendaryTranscripts.ts"
        issue: "reported as an unused file (runs through `pnpm capture:legendary`, not registered as a knip entry)"
      - path: "src/common/types/ipc/sidecarInternal.ts"
        issue: "type LegendaryProgressFrame (line 479) reported unused"
    missing:
      - "Tag the justified exports `@public` or make them module-private; register meta/captureLegendaryTranscripts.ts as a knip entry; drop or use LegendaryProgressFrame"
  - truth: "No unreferenced debt marker (TBD/FIXME/XXX) is left in a file this phase modified"
    status: failed
    reason: "Step 7 debt-marker gate: one literal FIXME comment with no issue/PR/DEF reference in a phase-created file. It is a verbatim carry of the TS comment (D-15 parity), but the robocopy bytes/ETA limitation has no matching todo. Trivially fixable."
    artifacts:
      - path: "src-tauri/crates/gamelib-launch/src/move_install.rs"
        issue: "line 557: `// FIXME carried from the TS: robocopy does not report bytes moved or an ETA, so those stay blank.`"
      - path: "src-tauri/crates/gamelib-legendary/src/eos.rs"
        issue: "lines 25 and 383 quote 'the TS FIXME' in prose (the quirk is filed as todo 2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws); reword so the gate's grep does not match. Line 258 'HACK (TS)' is warning-level only."
    missing:
      - "Reword the comment (drop the FIXME word) or file a three-key todo and reference it on the line; reword the two eos.rs prose mentions"
deferred:
  - truth: "SC4: The legendary TypeScript and its sidecar registrations are deleted"
    addressed_in: "Phase 91.1"
    evidence: "ROADMAP Phase 91.1 goal: 'the legendary TypeScript is deleted and the Phase 91 live gate is run'; 91's Plans line: 'SC1's sign-in half, SC2's launch half and SC4 are proven in 91.1' (91-CONTEXT D-09/D-21). Verified still present here: src/backend/storeManagers/legendary/{games,library,user,...}.ts, sidecar/eosOverlayFlowRegistration.ts, installedJsonWatcher.ts."
  - truth: "SC1 sign-in half and SC2 launch half (Rust sign-in/sign-out, launch hooks, native channels for the non-install/update ops)"
    addressed_in: "Phase 91.1"
    evidence: "ROADMAP 91.1 goal; 91-CONTEXT D-21/D-22. Only legendary_install and legendary_update are wired to the app today (crate OPS const; rust_dispatch.rs:350-351); the other 25 crate ops are exercised by goldens/stub binary and by gamelib-legendary-cli only."
human_verification:
  - test: "Run the live macOS gate 91-HUMAN-UAT.md items 1-6 on the signed 91.1 build (upgrade survival, install/launch/uninstall through the queue, update/repair/move/import, sign-out/in + EOS overlay lifecycle, network-down capture, capture-title confirmation)"
    expected: "Every item reads pass; no Keychain prompt; installed state and per-game settings survive; EOS overlay installs, update-checks and removes live on macOS"
    why_human: "Needs the operator's real Epic account, a signed build, CrossOver, and a network toggle. The contract was authored by 91-01 and is run at the end of 91.1 (D-09). All six items are still `result: pending`."
  - test: "Run `pnpm exec jest src/backend/__tests__/legendaryFixtureRedaction.test.ts` on the capture machine with the display-name / email / account-id literals supplied in the environment"
    expected: "The literal-scan arm runs (files > 0) and finds nothing. In this verification it printed 'literals are not supplied, so only the pattern and hash rules ran', so that arm was skipped."
    why_human: "The identifiers only exist on the capture machine. (Independent grep of the committed fixtures for the operator's user name, gmail and email patterns found only GameLib's public repo slug in a User-Agent string.)"
  - test: "Push the branch and confirm the three-OS CI legs of rust-test.yml (gamelib-legendary and gamelib-legendary-cli are in the cargo test line) are green"
    expected: "macOS, Linux and Windows all green, including the Windows path-rewrite and robocopy replays"
    why_human: "Nothing has been pushed (D-32b); only macOS ran locally."
  - test: "Confirm or overturn the overnight decisions D-21..D-32 (notably the 91 / 91.1 split that moves SC1-sign-in, SC2-launch and SC4 out of this phase)"
    expected: "Operator accepts the split, or re-scopes"
    why_human: "91-CONTEXT records them as 'set by the orchestrator, operator to confirm'. The ROADMAP already reflects the split, but no operator confirmation is recorded."
  - test: "Windows host check of the Rust install/update/move/EOS paths (robocopy move, Windows registry per-game overlay toggle, Windows Game Job kill) against real legendary"
    expected: "Matches the goldens"
    why_human: "Windows legendary output and process-tree behaviour is replayed from Mac captures with rewritten paths (D-05); real Windows/Linux output is Phase 99."
---

# Phase 91: Epic (legendary) runner Verification Report

**Phase Goal:** Epic sign-in, library and game management run from Rust over the bundled legendary binary.
**Verified:** 2026-12-02
**Status:** gaps_found
**Re-verification:** No, initial verification

The phase is the first half of the D-21 split (91 and 91.1). Its substantive deliverables (the `gamelib-legendary` crate, the real-transcript parsers, the flows, the EOS ops, the install/update cutover) exist, are wired where the plans said they would be, and pass every offline check I could run. Two small mechanical gaps (a failing `pnpm find-deadcode` ratchet and one unreferenced FIXME) keep the status at `gaps_found` under the Step 9 decision tree. Neither touches behaviour.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | A user can see the Epic library and install, update, repair, move and uninstall a game (91's half; sign-in half is 91.1) | VERIFIED (scoped) | Crate dispatch (`lib.rs` ops list) has `legendary_refresh`, `_library_init`, `_games_list`, `_install`, `_update`, `_repair`, `_uninstall`, `_force_uninstall`, `_move_install`, `_import`, `_sync_saves`, `_egl_sync`, `_change_install_path`, `_list_updateable`. `cargo test -p gamelib-legendary --features harness` all green (golden_flows_install 11, golden_flows_other 14, golden_move 9, golden_library 12, golden_library_runner 6, flows_stub 4). Install and update are really cut over: `games.ts` diff removes the TS bodies and calls `legendaryInstall/legendaryUpdate` -> `requestRustInvoke` -> `rust_dispatch.rs:350-351` -> `legendary_dispatch.rs`; no TS fallback. Repair/uninstall/move/import are in the crate and golden-pinned but not yet reachable from the app (91.1, D-22). |
| SC2 | EOS overlay: eight ops on macOS/Windows/Linux, per-game enable and overlay launch env match goldens; launch half and live macOS lifecycle (91.1 / human) | VERIFIED (offline) / live macOS is human | `eos.rs` 461 lines; `golden_eos` 8 tests plus `eos_stub` 4 green over 53 golden cases including `eos--enable/disable--{linux,windows,macos}-*`; JS oracle `eos.oracle.test.ts` green. The eight `legendary_eos_*` ops are in the crate OPS list. Live install/update/remove on macOS is gate item 4 (pending). |
| SC3 | Output parsers pass against real captured legendary transcripts | VERIFIED | 44 transcripts committed (34 `source: real`, 10 `source: synthetic` and labelled, all legendary 0.21.0). `tests/transcripts.rs` (3 tests) passes: floor 44 = MANIFEST, 22 parserMatchCounts keys per pipe, four fragmentations plus CRLF, both classifiers, vacuous-pass guard. `golden_progress`, `golden_classify`, `golden_argv` green. Redaction jest green (pattern and hash arms; literal arm skipped here, see Human Verification). |
| SC4 | The legendary TypeScript and sidecar registrations are deleted | DEFERRED to 91.1 | Not met in 91 by design: `src/backend/storeManagers/legendary/*`, `eosOverlayFlowRegistration.ts`, `installedJsonWatcher.ts` all still exist (only `games.ts` install/update bodies were replaced). Covered by 91.1's roadmap goal (Step 9b). |

**Score:** 3/3 in-scope truths verified; 1 deferred (SC4). 0 behavior-unverified: the behavior-dependent truths (cancel, shutdown, MemoryError retry, abort, Registrant) have passing tests (`shutdown_stub`, `shutdown_install_stub`, `flows_stub`, `golden_flows_install`).

### Plan-level must-haves spot-checked

| Must-have | Status | Evidence |
|-----------|--------|----------|
| D-27 `major_outage` counts offline (91-05) | VERIFIED | `gamelib-launch/src/prepare/epic.rs:210` matches `"major_outage" | "major"`; `epic_status` golden has `deltas.json`; `cargo test -p gamelib-launch` all green |
| D-30 move's old-folder delete goes through `gamelib-safety` (91-16) | VERIFIED | `gamelib-launch/src/move_install.rs:39` imports `check_removal, remove_tree`; `golden_move` 9 green; `move_install_real` green |
| D-12 shims scheduled and typed, no fallback (91-19/20) | VERIFIED | `legendaryShimSchedule.test.ts`, `flows.shims.test.ts`, `installShimCutover.test.ts`, `legendaryChannelParity.test.ts` pass; `cargo test --bin gamelib-shell legendary` 10 green |
| Goldens recorded from the TS and replayed (D-13) | VERIFIED | 9 golden families with `MANIFEST.json` floors (509 json files); all 9 JS oracle suites under `storeManagers/legendary/__tests__/oracle/` pass (916 jest tests in the 17 phase suites) |
| IPC contract regenerated, no drift | VERIFIED | `pnpm check:ipc-contract`: ipc_contract.rs and ipcSchemaSnapshot.json up to date |
| Planning gates | VERIFIED | `pnpm planning-gates`: 12/12 |
| Live gate contract authored before code (91-01) | VERIFIED | `91-HUMAN-UAT.md` exists: 6 `### N.` items with inline `expected:` and `result: pending`, Structural Reachability Review present |
| New crates in the three-OS CI cargo line | VERIFIED (not run) | `.github/workflows/rust-test.yml:143` includes `-p gamelib-legendary -p gamelib-legendary-cli`; `rustTestWorkflow.test.ts` and `cargoFeatures.test.ts` green |
| Type check | VERIFIED | `pnpm codecheck` (main and meta tsc) clean |
| Clippy on the new crates | VERIFIED | `cargo clippy -p gamelib-legendary -p gamelib-legendary-cli --all-targets --features gamelib-legendary/harness -- -D warnings` clean |

### Deferred Items

| # | Item | Addressed In | Evidence |
|---|------|-------------|----------|
| 1 | SC4 TS and registrations deleted | Phase 91.1 | ROADMAP 91.1 goal: "the legendary TypeScript is deleted" |
| 2 | SC1 sign-in half; SC2 launch half; native channels for repair/uninstall/move/import/EOS/library | Phase 91.1 | ROADMAP 91.1 goal; 91-CONTEXT D-21, D-22 |

Caution: Phase 91.1 currently has "0 plans / TBD". The deferral is real in ROADMAP text, but nothing is planned yet. Two carried items are tracked only in SUMMARYs and should be handed to 91.1 planning: (a) `legendary_launch_options` answers `install-info-not-cached` for an uncached title (recorded in 91-12/13/14/16/17 SUMMARYs, no todo file and not in the ROADMAP, so it can be lost); (b) the REQUIREMENTS traceability row still reads "STO-01 | Phase 91 | Pending" with no mention of 91.1.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src-tauri/crates/gamelib-legendary/` (src 8.3k lines, 19 test files) | Epic crate | VERIFIED | substantive, wired into shell through `legendary_dispatch.rs` |
| `src-tauri/crates/gamelib-legendary-cli/` | CLI over the crate | VERIFIED | `cargo test -p gamelib-legendary-cli` green |
| `tests/fixtures/transcripts` (44), `golden/*` (9 families), `recorded/extra` | Real captures and TS-recorded goldens | VERIFIED | counts above |
| `src-tauri/src/legendary_dispatch.rs` (559 lines) | Shell context and the two arms | VERIFIED | `install()` called at `main.rs:1967`; arms at `rust_dispatch.rs:350-351` |
| `src/backend/legendaryrust/flows.ts`, `progressFrames.ts` | TS end of the shims | VERIFIED | one typed call each |
| `gamelib-launch/src/move_install.rs` | Shared move-install | VERIFIED | see debt marker below |
| `meta/captureLegendaryTranscripts.ts`, `meta/legendaryRedact.ts` | Capture and redaction tooling | VERIFIED but flagged by knip | see gap 1 |
| `91-HUMAN-UAT.md` | Live gate | VERIFIED (pending run) | |
| `91-VALIDATION.md` | Validation contract | STALE | still `status: draft`, `nyquist_compliant: false`, every row pending; not updated after execution (warning) |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `LegendaryGame.install/update` (games.ts) | `legendary_dispatch::rpc_legendary_install/update` | `legendaryInstall/Update` -> `requestRustInvoke(RUST_LEGENDARY_*)` -> `RustInvokeChannel::LegendaryInstall/Update` | WIRED |
| `legendary_dispatch::install()` | launch ctx | `main.rs:1967`, over the 88 launch context; answers `:not-ready` before | WIRED (tests) |
| Queue cancel | Rust run abort | `withAbortRegistered` holds the registry entry; `callAbortController` forwards to `launch_runner_abort` | WIRED (shutdown/abort stub tests) |
| `gamelib-legendary` move/refresh/uninstall ops | the running app | none yet | NOT WIRED by design (91.1) |
| rust-test.yml | new crates | cargo test line | WIRED |

### Data-Flow Trace (Level 4)

Install progress: legendary stderr chunks -> `parse/progress.rs` -> `progress_sink` -> `legendaryProgress` frame -> sidecar stdin -> `progressFrames.ts` (golden_progress, `shutdown_install_stub`, `flows_stub` exercise the chain over real transcripts and the stub binary). FLOWING. Library: disk readers (`disk/*`) read legendary's own files, equal to the TS (golden_library 12). FLOWING.

### Behavioral Spot-Checks (run in this verification)

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Crate goldens, stub flows, SC3 replay | `cargo test -p gamelib-legendary --features harness` | 46 lib + 18 integration binaries, 0 failed | PASS |
| CLI | `cargo test -p gamelib-legendary-cli` | pass | PASS |
| Epic status delta, move_install | `cargo test -p gamelib-launch` | all pass | PASS |
| Shell arms | `cargo test --bin gamelib-shell legendary` | 10 passed | PASS |
| Phase JS suites (oracles, shims, parity, redaction, schedule, source gates) | `pnpm exec jest <17 suites>` | 916 passed | PASS |
| IPC contract | `pnpm check:ipc-contract` | up to date | PASS |
| Planning gates | `pnpm planning-gates` | 12/12 | PASS |
| Typecheck | `pnpm codecheck` | clean | PASS |
| Clippy (new crates, -D warnings) | cargo clippy | clean | PASS |
| Dead-code ratchet | `pnpm find-deadcode` | 6 new findings, exit 1 | FAIL |
| Full `pnpm test` (reported by the caller, not re-run) | 26,706 pass, 2 suites fail | `iconGeometry.oracle`, `valveClient` both pre-existing, logged in deferred-items.md | not phase 91 |

### Probe Execution

No `scripts/*/tests/probe-*.sh` declared by any 91 plan. SKIPPED.

### Requirements Coverage

`.planning/REQUIREMENTS.md` does not exist in this worktree; the live requirements file is `.planning/REQUIREMENTS-v0.11.md`.

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|--------------|-------------|--------|----------|
| STO-01 | all 20 plans (91-01..91-20 frontmatter `requirements: [STO-01]`) | Epic (legendary): sign-in, library, install/update/repair/move/uninstall, launch and the EOS overlay work as before | PARTIAL (91's half satisfied offline; not closable until 91.1 and the live gate) | See truths SC1-SC4. Traceability line 82 `STO-01 | Phase 91 | Pending` is correct to leave Pending. |

All IDs accounted for. No orphaned requirements: STO-01 is the only ID mapped to Phase 91 in REQUIREMENTS-v0.11.md.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `src-tauri/crates/gamelib-launch/src/move_install.rs` | 557 | `FIXME carried from the TS`, no issue/todo reference | Blocker per the debt-marker gate (trivial) | See gap 2 |
| `src-tauri/crates/gamelib-legendary/src/eos.rs` | 25, 383 | prose "the TS `FIXME`" matches the gate regex | Blocker per the gate (quoted, quirk is filed as a todo) | reword |
| `src-tauri/crates/gamelib-legendary/src/eos.rs` | 258 | `HACK (TS)` | Warning | parity comment |
| `meta/legendaryRedact.ts`, `meta/captureLegendaryTranscripts.ts`, `sidecarInternal.ts:479` | n/a | knip: unused exports / file / type | Blocker for CI (`lint.yml`, `.husky/pre-push`) | See gap 1 |
| `91-VALIDATION.md` | frontmatter | status draft, rows pending | Warning | stale sign-off |

No stubs, `todo!()`, `unimplemented!()` or empty handlers found in the crate or the shell arms. Fixture scan: no home path, token or JWT shapes; the only "grayson-mitchell" hits are GameLib's public GitHub slug inside a User-Agent string, not an identity leak.

### Human Verification Required

1. **Live macOS gate (`91-HUMAN-UAT.md` items 1-6).** Run at the end of 91.1 on the signed build. Expected: all pass, no Keychain prompt, state survives, EOS overlay installs/updates/removes. Why human: real Epic account, signed build, CrossOver, network toggle. All six items are `result: pending`.
2. **Redaction literal arm.** Re-run `legendaryFixtureRedaction.test.ts` on the capture machine with the display name, email and account id in the environment. Here it skipped that arm.
3. **Three-OS CI.** Push and confirm macOS/Linux/Windows legs of `rust-test.yml` are green (D-32b: nothing pushed).
4. **Operator confirmation of D-21..D-32** (the 91 / 91.1 split and the other overnight decisions).
5. **Windows host check** of robocopy move, registry per-game overlay toggle and Game Job kill against real legendary (Phase 99 per D-05/D-19).

### Gaps Summary

Two gaps, both mechanical, neither behavioural:

1. `pnpm find-deadcode` fails with six new knip findings in files Phase 91 added (the capture/redaction tooling, and the `LegendaryProgressFrame` type). 91-06 recorded the first five in `deferred-items.md` as someone else's finding, and no later plan closed them. They fail `lint.yml` and the pre-push hook.
2. One unreferenced `FIXME` comment (`move_install.rs:557`), plus two prose mentions in `eos.rs` that match the gate grep. Parity-carried comments from the TS; fix is rewording or a todo reference.

Everything the phase claims about the crate, parsers, goldens, EOS ops, status delta, safety delete and install/update cutover checked out against the code and against tests I ran myself. SC4 and the sign-in/launch halves of SC1/SC2 are not in this phase: they sit in 91.1 (currently 0 plans), so make sure 91.1 planning picks up the `legendary_launch_options` open item and the stale VALIDATION sign-off.

---

_Verified: 2026-12-02_
_Verifier: Claude (gsd-verifier)_
