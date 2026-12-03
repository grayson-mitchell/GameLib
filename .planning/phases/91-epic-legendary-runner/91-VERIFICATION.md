---
phase: 91-epic-legendary-runner
verified: 2026-12-03T12:00:00Z
status: human_needed
score: 5/5 in-scope must-haves verified (SC1 scoped, SC2 offline, SC3, plus the two re-verified gap truths); SC4 and the sign-in/launch halves deferred to Phase 91.1
covered_files: [".github/workflows/rust-test.yml",".planning/phases/91-epic-legendary-runner/91-01-PLAN.md",".planning/phases/91-epic-legendary-runner/91-01-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-02-PLAN.md",".planning/phases/91-epic-legendary-runner/91-02-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-03-PLAN.md",".planning/phases/91-epic-legendary-runner/91-03-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-04-PLAN.md",".planning/phases/91-epic-legendary-runner/91-04-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-05-PLAN.md",".planning/phases/91-epic-legendary-runner/91-05-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-06-PLAN.md",".planning/phases/91-epic-legendary-runner/91-06-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-07-PLAN.md",".planning/phases/91-epic-legendary-runner/91-07-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-08-PLAN.md",".planning/phases/91-epic-legendary-runner/91-08-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-09-PLAN.md",".planning/phases/91-epic-legendary-runner/91-09-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-10-PLAN.md",".planning/phases/91-epic-legendary-runner/91-10-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-11-PLAN.md",".planning/phases/91-epic-legendary-runner/91-11-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-12-PLAN.md",".planning/phases/91-epic-legendary-runner/91-12-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-13-PLAN.md",".planning/phases/91-epic-legendary-runner/91-13-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-14-PLAN.md",".planning/phases/91-epic-legendary-runner/91-14-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-15-PLAN.md",".planning/phases/91-epic-legendary-runner/91-15-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-16-PLAN.md",".planning/phases/91-epic-legendary-runner/91-16-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-17-PLAN.md",".planning/phases/91-epic-legendary-runner/91-17-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-18-PLAN.md",".planning/phases/91-epic-legendary-runner/91-18-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-19-PLAN.md",".planning/phases/91-epic-legendary-runner/91-19-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-20-PLAN.md",".planning/phases/91-epic-legendary-runner/91-20-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-21-PLAN.md",".planning/phases/91-epic-legendary-runner/91-21-SUMMARY.md",".planning/phases/91-epic-legendary-runner/91-22-PLAN.md",".planning/phases/91-epic-legendary-runner/91-22-SUMMARY.md","knip.jsonc","meta/__tests__/legendaryRedact.test.ts","meta/__tests__/rustTestWorkflow.test.ts","meta/captureLegendaryTranscripts.ts","meta/legendaryRedact.ts","package.json","src-tauri/Cargo.lock","src-tauri/Cargo.toml","src-tauri/crates/README.md","src-tauri/crates/gamelib-launch/Cargo.toml","src-tauri/crates/gamelib-launch/src/lib.rs","src-tauri/crates/gamelib-launch/src/move_install.rs","src-tauri/crates/gamelib-launch/src/prepare/epic.rs","src-tauri/crates/gamelib-launch/tests/move_install_real.rs","src-tauri/crates/gamelib-launch/tests/utils_pieces.rs","src-tauri/crates/gamelib-legendary-cli/Cargo.toml","src-tauri/crates/gamelib-legendary-cli/src/main.rs","src-tauri/crates/gamelib-legendary-cli/tests/cli.rs","src-tauri/crates/gamelib-legendary/Cargo.toml","src-tauri/crates/gamelib-legendary/src/bin/legendary_stub.rs","src-tauri/crates/gamelib-legendary/src/command.rs","src-tauri/crates/gamelib-legendary/src/ctx.rs","src-tauri/crates/gamelib-legendary/src/disk/assets.rs","src-tauri/crates/gamelib-legendary/src/disk/installed.rs","src-tauri/crates/gamelib-legendary/src/disk/metadata.rs","src-tauri/crates/gamelib-legendary/src/disk/mod.rs","src-tauri/crates/gamelib-legendary/src/disk/third_party.rs","src-tauri/crates/gamelib-legendary/src/disk/user.rs","src-tauri/crates/gamelib-legendary/src/eos.rs","src-tauri/crates/gamelib-legendary/src/extra.rs","src-tauri/crates/gamelib-legendary/src/game/egl_sync.rs","src-tauri/crates/gamelib-legendary/src/game/import.rs","src-tauri/crates/gamelib-legendary/src/game/install.rs","src-tauri/crates/gamelib-legendary/src/game/mod.rs","src-tauri/crates/gamelib-legendary/src/game/move_install.rs","src-tauri/crates/gamelib-legendary/src/game/repair.rs","src-tauri/crates/gamelib-legendary/src/game/sync_saves.rs","src-tauri/crates/gamelib-legendary/src/game/uninstall.rs","src-tauri/crates/gamelib-legendary/src/game/update.rs","src-tauri/crates/gamelib-legendary/src/lib.rs","src-tauri/crates/gamelib-legendary/src/library.rs","src-tauri/crates/gamelib-legendary/src/parse/classify.rs","src-tauri/crates/gamelib-legendary/src/parse/js.rs","src-tauri/crates/gamelib-legendary/src/parse/mod.rs","src-tauri/crates/gamelib-legendary/src/parse/output.rs","src-tauri/crates/gamelib-legendary/src/parse/progress.rs","src-tauri/crates/gamelib-legendary/src/progress_sink.rs","src-tauri/crates/gamelib-legendary/src/runner.rs","src-tauri/crates/gamelib-legendary/src/stores.rs","src-tauri/crates/gamelib-legendary/src/testing.rs","src-tauri/crates/gamelib-legendary/tests/common/mod.rs","src-tauri/crates/gamelib-legendary/tests/eos_stub.rs","src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--enable--linux-invalid-prefix-answers-not-enabled.json","src-tauri/crates/gamelib-legendary/tests/flows_stub.rs","src-tauri/crates/gamelib-legendary/tests/golden_argv.rs","src-tauri/crates/gamelib-legendary/tests/golden_classify.rs","src-tauri/crates/gamelib-legendary/tests/golden_eos.rs","src-tauri/crates/gamelib-legendary/tests/golden_extra.rs","src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs","src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs","src-tauri/crates/gamelib-legendary/tests/golden_library.rs","src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs","src-tauri/crates/gamelib-legendary/tests/golden_move.rs","src-tauri/crates/gamelib-legendary/tests/golden_progress.rs","src-tauri/crates/gamelib-legendary/tests/runner_stub.rs","src-tauri/crates/gamelib-legendary/tests/scaffold.rs","src-tauri/crates/gamelib-legendary/tests/shutdown_install_stub.rs","src-tauri/crates/gamelib-legendary/tests/shutdown_stub.rs","src-tauri/crates/gamelib-legendary/tests/transcripts.rs","src-tauri/src/ipc_contract.rs","src-tauri/src/launch_dispatch.rs","src-tauri/src/legendary_dispatch.rs","src-tauri/src/main.rs","src-tauri/src/rust_dispatch.rs","src/backend/__tests__/cargoFeatures.test.ts","src/backend/__tests__/dialogOptionForwarding.test.ts","src/backend/__tests__/legendaryChannelParity.test.ts","src/backend/__tests__/legendaryFixtureRedaction.test.ts","src/backend/__tests__/legendaryShimSchedule.test.ts","src/backend/__tests__/oracle/oracleCommon.ts","src/backend/__tests__/tauriShellSource.test.ts","src/backend/legendaryrust/__tests__/flows.shims.test.ts","src/backend/legendaryrust/flows.ts","src/backend/legendaryrust/progressFrames.ts","src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts","src/backend/sidecar/__tests__/rendererAllowList.test.ts","src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts","src/backend/sidecar/handlers.ts","src/backend/sidecar/sidecarRpc.ts","src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/argv.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/extra.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/library.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/libraryRunner.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/move.oracle.test.ts","src/backend/storeManagers/legendary/__tests__/oracle/progress.oracle.test.ts","src/backend/storeManagers/legendary/games.ts","src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts","src/backend/testUtils/legendaryOracle/harness.ts","src/backend/testUtils/legendaryOracle/libraryRig.ts","src/backend/testUtils/legendaryOracle/scriptedRunner.ts","src/common/types/ipc/rustInvoke.ts","src/common/types/ipc/sidecarInternal.ts","src/common/types/sidecarTransport.ts"]
covered_digest: "v4:sha256:8da8eedefcc953dd3d3b40433c8d57916329498f9c9fcb9be2017cc9b3740820"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: gaps_found
  previous_score: 3/3 in-scope must-haves verified (SC4 deferred to Phase 91.1)
  gaps_closed:
    - "The phase leaves the repo's CI gates green (VALIDATION 'Before verify-work: pnpm find-deadcode ratchet'; lint.yml and .husky/pre-push both run it)"
    - "No unreferenced debt marker (TBD/FIXME/XXX) is left in a file this phase modified"
  gaps_remaining: []
  regressions: []
deferred:
  - truth: "SC4: The legendary TypeScript and its sidecar registrations are deleted"
    addressed_in: "Phase 91.1"
    evidence: "ROADMAP Phase 91.1 goal: 'the legendary TypeScript is deleted and the Phase 91 live gate is run'; its Success Criteria: '91's SC1 sign-in half, SC2 launch half and SC4 (deletions) are proven here'. Re-checked 2026-12-03: src/backend/storeManagers/legendary/{games,library,user,setup,...}.ts, sidecar/eosOverlayFlowRegistration.ts and installedJsonWatcher are still present."
  - truth: "SC1 sign-in half and SC2 launch half (Rust sign-in/sign-out, launch hooks, native channels for the non-install/update ops)"
    addressed_in: "Phase 91.1"
    evidence: "ROADMAP 91.1 goal and Success Criteria; 91-CONTEXT D-21/D-22. The 91.1 entry now also carries a 'Carried from 91' line naming the legendary_launch_options uncached-title todo and the STO-01 traceability rule (91-22)."
human_verification:
  - test: "Run the live macOS gate 91-HUMAN-UAT.md items 1-6 on the signed 91.1 build (upgrade survival, install/launch/uninstall through the queue, update/repair/move/import, sign-out/in + EOS overlay lifecycle, network-down capture, capture-title confirmation)"
    expected: "Every item reads pass; no Keychain prompt; installed state and per-game settings survive; EOS overlay installs, update-checks and removes live on macOS"
    why_human: "Needs the operator's real Epic account, a signed build, CrossOver, and a network toggle. The contract was authored by 91-01 and runs at the end of 91.1 (D-09). Re-checked 2026-12-03: all six items still read pending."
  - test: "Run `pnpm exec jest src/backend/__tests__/legendaryFixtureRedaction.test.ts` on the capture machine with the display-name / email / account-id literals supplied in the environment"
    expected: "The literal-scan arm runs (files > 0) and finds nothing. In this re-verification it again printed 'literals are not supplied, so only the pattern and hash rules ran'."
    why_human: "The identifiers only exist on the capture machine. 91-VALIDATION.md now lists this as a Manual-Only row."
  - test: "Push the branch and confirm the three-OS CI legs of rust-test.yml (gamelib-legendary and gamelib-legendary-cli are in the cargo test line) are green"
    expected: "macOS, Linux and Windows all green, including the Windows path-rewrite and robocopy replays"
    why_human: "Nothing has been pushed (D-32b; the branch has no upstream). The pre-push find-deadcode hook no longer blocks the push now that gap 1 is closed."
  - test: "Confirm or overturn the overnight decisions D-21..D-32 (notably the 91 / 91.1 split that moves SC1-sign-in, SC2-launch and SC4 out of this phase)"
    expected: "Operator accepts the split, or re-scopes"
    why_human: "91-CONTEXT.md line 173 still reads 'set by the orchestrator, operator to confirm'; no confirmation is recorded."
  - test: "Windows host check of the Rust install/update/move/EOS paths (robocopy move, Windows registry per-game overlay toggle, Windows Game Job kill) against real legendary"
    expected: "Matches the goldens"
    why_human: "Windows legendary output and process-tree behaviour is replayed from Mac captures with rewritten paths (D-05); real Windows/Linux output is Phase 99. 91-VALIDATION.md now lists this as a Manual-Only row."
---

# Phase 91: Epic (legendary) runner Verification Report

**Phase Goal:** Epic sign-in, library and game management run from Rust over the bundled legendary binary.
**Verified:** 2026-12-03
**Status:** human_needed
**Re-verification:** Yes, after gap closure (91-21, 91-22)

Both gaps from the 2026-12-02 report are closed, and I confirmed that from the code and from commands I ran myself, not from the SUMMARYs. `pnpm find-deadcode` exits 0. `meta/knip-baseline.txt` is unchanged since the gap report, and no `@public` tag was added outside `.planning/`. None of the 941 non-planning files Phase 91 changed matches the debt-marker regex. No previously verified truth regressed. The status is `human_needed` because the five human items from the previous report still apply. All of them are live, capture-machine, three-OS-CI or operator-decision checks, and the 91 / 91.1 split schedules them for later.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | A user can see the Epic library and install, update, repair, move and uninstall a game (91's half; the sign-in half is 91.1) | VERIFIED (scoped; regression check) | Crate goldens all green in this run: golden_flows_install 11, golden_flows_other 14, golden_move 9, golden_library 12, golden_library_runner 6, flows_stub 4. The install/update cut-over is unchanged since the prior report (`git diff c57d548f9 HEAD` touches no dispatch, `games.ts` or shim file). `cargo test --bin gamelib-shell legendary`: 10 passed. |
| SC2 | EOS overlay: eight ops on macOS/Windows/Linux, with per-game enable and the overlay launch env matching goldens (launch half and live macOS lifecycle are 91.1 / human) | VERIFIED (offline; regression check) | golden_eos 8 and eos_stub 4 green. The eos oracle passed in compare mode and wrote no fixture (`git status --porcelain` over fixtures is empty). The `eos.rs` diff is comment lines only. |
| SC3 | Output parsers pass against real captured legendary transcripts | VERIFIED (regression check) | transcripts 3, golden_progress 3, golden_classify 2, golden_argv 2 green. Redaction jest green (pattern and hash arms; the literal arm is still human). |
| SC4 | The legendary TypeScript and sidecar registrations are deleted | DEFERRED to 91.1 | Still present by design (re-checked). Covered by the ROADMAP 91.1 goal and Success Criteria. |
| G1 | The phase leaves the repo's CI gates green (`pnpm find-deadcode` ratchet; `lint.yml` and `.husky/pre-push` both run it) | VERIFIED (gap closed) | Run here: `pnpm find-deadcode` exit 0, `PASS (308 baselined knip findings; ...)`. `git log c57d548f9..HEAD -- meta/knip-baseline.txt` is empty. Fixed at the source: `knip.jsonc` gains the `meta/captureLegendaryTranscripts.ts` entry (`package.json` `capture:legendary` runs it through `runTs.cjs`, which knip's script parser cannot see); `PlaceholderName` lost its `export`; the unused `LegendaryProgressFrame` alias was deleted. The `legendaryProgressFrame` zod schema (sidecarInternal.ts:261), the send-args tuple (:449) and the `'shell'` owner row (:468) remain. `git grep LegendaryProgressFrame -- src meta` finds nothing. `pnpm check:ipc-contract` reports both artifacts up to date. No `@public` was added outside `.planning/`. |
| G2 | No unreferenced debt marker is left in a file this phase modified | VERIFIED (gap closed) | I scanned every non-planning file in `git diff --name-only $(git merge-base main HEAD) HEAD` (941 files, including fixtures) for the three markers and found 0 matches. `move_install.rs:557-558` now reads "Carried from the TS for parity (D-15) ... Todo: 2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta". That todo exists with `severity: minor` / `platform: windows` / `ready: live-gate`. Both `eos.rs` prose mentions are reworded, and :383-384 names the existing declined-prefix todo, which exists with all three keys. The old hack tag at :258 is reworded. The Rust diff is comment-only. Exactly one golden note was re-recorded, and the oracle replays it in compare mode. |

**Score:** 5/5 in-scope truths verified (SC1 scoped, SC2 offline, SC3, G1, G2). SC4 is deferred. 0 behavior-unverified: the behavior-dependent truths (cancel, shutdown, MemoryError retry, abort, Registrant) still have passing tests in this run (`shutdown_stub` 1, `shutdown_install_stub` 1, `flows_stub` 4, `golden_flows_install` 11).

### Plan-level must-haves (91-21, 91-22)

| Must-have | Status | Evidence |
|-----------|--------|----------|
| 91-21: find-deadcode PASS with the baseline byte-identical, nothing baselined or tagged `@public` | VERIFIED | see G1 |
| 91-21: capture tool is a knip entry; `PlaceholderName` module-private | VERIFIED | `knip.jsonc` diff (+1 line in the alphabetical meta block); `legendaryRedact.ts:33` reads `type PlaceholderName = ...` |
| 91-21: unused frame type gone; schema, tuple, owner row and the `progressFrames.ts` listener unchanged | VERIFIED | sidecarInternal.ts diff is -2 lines (doc comment and alias); `progressFrames.ts` not in the diff; `flows.shims.test.ts` and `sidecarInternal.test.ts` pass |
| 91-21: no debt-marker match in the phase's source trees | VERIFIED | see G2 (I checked the whole phase file set, wider than the plan's eight paths) |
| 91-21: robocopy bytes/ETA todo filed with the three keys and named on the source line | VERIFIED | todo file present; keys consecutive and in order; `pnpm planning-gates` 12/12 |
| 91-21: only comment and note text changed; exactly one fixture differs | VERIFIED | `git diff c57d548f9 HEAD --stat`: one golden JSON (+1/-1); golden_eos, golden_move, move_install_real and the eos oracle all green |
| 91-22: launch-options item is a todo (medium/any/code) and the 91.1 ROADMAP entry names it | VERIFIED | todo present with all three keys; the `**Carried from 91**` line sits directly under `**Success Criteria**:` in `### Phase 91.1:` |
| 91-22: STO-01 row stays `Phase 91 \| Pending`; REQUIREMENTS-v0.11.md unchanged | VERIFIED | `git diff --quiet c57d548f9 HEAD -- .planning/REQUIREMENTS-v0.11.md` exits 0; line 82 reads `\| STO-01 \| Phase 91 \| Pending \|` |
| 91-22: VALIDATION rows name real targets with run statuses; (91.1) and Manual-Only rows still pending | VERIFIED | 11 Phase 91 rows read `✅ green`; 5 `(91.1)` rows read `⬜ pending`; the Manual-Only rows include the capture-machine and Phase 99 rows. I re-ran every named target in this verification (see Spot-Checks) and they agree with the rows |
| 91-22: frontmatter flipped to validated only when earned | VERIFIED | `status: validated`, `nyquist_compliant: true`, `wave_0_complete: true`; Validation Audit shows `Gaps found 0`; Approval is scoped to the Phase 91 rows. My own runs of the row targets are all green, so the flip is consistent with the evidence |

### Deferred Items

| # | Item | Addressed In | Evidence |
|---|------|-------------|----------|
| 1 | SC4: TS and registrations deleted | Phase 91.1 | ROADMAP 91.1 goal: "the legendary TypeScript is deleted" |
| 2 | SC1 sign-in half; SC2 launch half; native channels for repair/uninstall/move/import/EOS/library | Phase 91.1 | ROADMAP 91.1 goal and Success Criteria; 91-CONTEXT D-21, D-22 |

The previous report raised a caution that two items were carried only in SUMMARYs. It is resolved. The `legendary_launch_options` uncached-title item is now todo `2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached` (medium/any/code). The 91.1 ROADMAP entry names that todo, the `(91.1)` validation rows and the STO-01 traceability rule. Phase 91.1 still has 0 plans.

### Advisory (New Scope, Unevidenced)

| # | Finding | Category | Why Advisory |
|---|---------|----------|--------------|
| - | None | - | - |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src-tauri/crates/gamelib-legendary/`, `gamelib-legendary-cli/` | Epic crate and CLI | VERIFIED (regression) | 46 lib + 18 integration binaries + CLI 6, 0 failed; clippy `-D warnings` clean |
| `knip.jsonc` | capture tool as a knip entry | VERIFIED | contains `"meta/captureLegendaryTranscripts.ts"` (not commented out) |
| `meta/legendaryRedact.ts` | `PlaceholderName` module-private | VERIFIED | |
| `src/common/types/ipc/sidecarInternal.ts` | schema without the unused alias | VERIFIED | |
| `.planning/todos/pending/2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta.md` | D-15 todo | VERIFIED | three keys, in order |
| `.planning/todos/pending/2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached.md` | carried item | VERIFIED | three keys, in order |
| `.planning/ROADMAP.md` 91.1 entry | Carried from 91 line | VERIFIED | |
| `91-VALIDATION.md` | executed-state contract | VERIFIED | the previous STALE warning is resolved |
| `91-HUMAN-UAT.md` | live gate | VERIFIED (pending run) | six items, all pending |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `knip.jsonc` | `meta/captureLegendaryTranscripts.ts` | `entry` array; knip follows its import of `legendaryRedact.ts` | WIRED (find-deadcode PASS) |
| `package.json` `capture:legendary` | `meta/captureLegendaryTranscripts.ts` | `node meta/runTs.cjs ...` | WIRED |
| `move_install.rs` robocopy observer | robocopy bytes/ETA todo | the comment names the todo stem | WIRED |
| `ROADMAP.md` 91.1 entry | launch-options todo | the Carried from 91 line | WIRED |
| `LegendaryGame.install/update` | `legendary_dispatch` | `requestRustInvoke` -> `RustInvokeChannel::LegendaryInstall/Update` | WIRED (unchanged; shell legendary tests 10 green) |
| `gamelib-legendary` move/refresh/uninstall ops | the running app | none yet | NOT WIRED by design (91.1, deferred) |

### Data-Flow Trace (Level 4)

Unchanged since the previous report: no flow-carrying code changed in the gap closure. Install progress runs legendary stderr -> `parse/progress.rs` -> `progress_sink` -> `legendaryProgress` frame -> `progressFrames.ts`, and is FLOWING (golden_progress, shutdown_install_stub and flows_stub are green in this run). The frame's zod schema and send-args tuple are intact; only the unused `z.infer` alias was removed.

### Behavioral Spot-Checks (run in this re-verification)

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Dead-code ratchet (gap 1) | `pnpm find-deadcode` | exit 0, `PASS (308 baselined knip findings; ...)` | PASS |
| Baseline untouched | `git log c57d548f9..HEAD -- meta/knip-baseline.txt` | empty | PASS |
| Debt-marker gate (gap 2) | grep of the three markers over all 941 phase-changed non-planning files | 0 matches | PASS |
| Crate, CLI, goldens, stubs, SC3 replay | `cargo test -p gamelib-legendary -p gamelib-legendary-cli --features gamelib-legendary/harness --no-fail-fast` | every binary `0 failed` (lib 46; eos_stub 4; flows_stub 4; golden_argv 2; golden_classify 2; golden_eos 8; golden_extra 15; golden_flows_install 11; golden_flows_other 14; golden_library 12; golden_library_runner 6; golden_move 9; golden_progress 3; runner_stub 5; scaffold 14; shutdown_install_stub 1; shutdown_stub 1; transcripts 3; cli 6) | PASS |
| Epic status, move_install | `cargo test -p gamelib-launch --test utils_pieces --test move_install_real` | 8 + 5 passed | PASS |
| Shell arms | `cargo test --bin gamelib-shell legendary` | 10 passed | PASS |
| Phase JS suites touched by the gap closure, plus the shim/parity/redaction suites | `pnpm exec jest --runTestsByPath` (8 suites incl. the eos oracle in compare mode) | `Tests: 314 passed, 314 total`; no fixture written | PASS |
| IPC contract | `pnpm check:ipc-contract` | both up to date | PASS |
| Typecheck | `pnpm codecheck` | exit 0 | PASS |
| Planning gates | `pnpm planning-gates` | 12/12 | PASS |
| Formatter / lint (Rust) | `cargo fmt --check -p gamelib-legendary -p gamelib-launch`; `cargo clippy -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-launch --all-targets --features gamelib-legendary/harness -- -D warnings` | clean | PASS |

### Non-phase-91 observations (regression gate, reported by the caller; not gaps)

The orchestrator's full `pnpm test` run had 3 failing suites. I checked each one against Phase 91's diff:

| Suite | Evidence it is not Phase 91 | Classification |
|-------|-----------------------------|----------------|
| `src/backend/__tests__/nativeSeamPortComplete.test.ts` | Last changed in `076bf44c0` (88.1-18), an ancestor of the phase base `37bd97629`. Phase 91 changed neither it nor `meta/runTs*`. In isolation it passes here: `116 passed, 116 total`. The full-run failure fits the reported race on the transient `meta/runTs.__probe__.cjs`, which several `*PortComplete` suites use | pre-existing flake |
| `src/backend/testUtils/shortcutsIconGeometry/__tests__/iconGeometry.oracle.test.ts` | Last changed in `92ab71110` (94-24), which predates the phase base. The `icon_geometry` golden `MANIFEST.json` is not tracked in git (`git ls-files` count is 0), so a fresh worktree lacks it | environment, pre-existing |
| `src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts` ('rejects a symlink entry') | Last changed in `9e84ff04f` (2026-11-14), which predates the phase base. Phase 91 touched no Steam/DRM or unzip file | environment (unzip), pre-existing |

None of these files or their subjects appears in Phase 91's changed-file set.

### Probe Execution

No 91 plan declares a `scripts/*/tests/probe-*.sh`. SKIPPED.

### Requirements Coverage

The requirements file is `.planning/REQUIREMENTS-v0.11.md`. `.planning/REQUIREMENTS.md` does not exist in this worktree.

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|--------------|-------------|--------|----------|
| STO-01 | all 22 plans (91-01..91-22, `requirements: [STO-01]`) | Epic (legendary): sign-in, library, install/update/repair/move/uninstall, launch and the EOS overlay work as before | PARTIAL by design: 91's half is satisfied offline; it closes at 91.1's live gate | Traceability line 82 `\| STO-01 \| Phase 91 \| Pending \|` is unchanged and correct. The ROADMAP 91.1 entry now records that completing Phase 91 does not complete STO-01 |

All IDs are accounted for. No orphaned requirements: STO-01 is the only ID mapped to Phase 91.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `src-tauri/crates/gamelib-launch/src/move_install.rs`, `src-tauri/crates/gamelib-legendary/src/eos.rs` | 558, 384 | The two todo references are worded differently (code review IN-01, open in 91-REVIEW-DISPOSITION.md) | Info | cosmetic; neither line matches the gate |
| `meta/legendaryRedact.ts`, `meta/__tests__/legendaryRedact.test.ts` | various | `PLACEHOLDERS` identifier matches the warning-level grep | Info | identifier, not a marker |
| `.github/workflows/rust-test.yml` | 171 | prose word "PLACEHOLDER" in a comment | Info | explanatory comment, not a marker |

No blocker. The previous blocker rows (the unreferenced marker comment, the two quoted marker mentions, the knip findings) and the warning rows (the old hack tag, the stale VALIDATION sign-off) are all resolved.

### Human Verification Required

1. **Live macOS gate (`91-HUMAN-UAT.md` items 1-6).** Run at the end of 91.1 on the signed build. Expected: all pass, no Keychain prompt, state survives, the EOS overlay installs/updates/removes. Why human: needs the real Epic account, a signed build, CrossOver and a network toggle. All six items read pending.
2. **Redaction literal arm.** Re-run `legendaryFixtureRedaction.test.ts` on the capture machine with the display name, email and account id in the environment. It skipped that arm again in this run.
3. **Three-OS CI.** Push and confirm the macOS/Linux/Windows legs of `rust-test.yml` are green. Nothing is pushed yet (D-32b; no upstream). The pre-push dead-code hook no longer blocks the push.
4. **Operator confirmation of D-21..D-32.** This covers the 91 / 91.1 split and the other overnight decisions. 91-CONTEXT still reads "operator to confirm".
5. **Windows host check** of the robocopy move, the registry per-game overlay toggle and the Game Job kill against real legendary (Phase 99 per D-05/D-19).

### Gaps Summary

No gaps remain. Both earlier gaps are closed at the source, with no shortcuts:

1. The dead-code ratchet is green. The capture tool is now a knip entry, one type is now module-private, and one unused alias is deleted. The baseline did not change and no `@public` tag was added.
2. None of Phase 91's changed files matches the debt-marker gate. The robocopy limitation now has its own three-key todo, which the source line names.

The 91-22 carried-item work, the ROADMAP line and the todo, means 91.1 planning cannot lose the launch-options parity gap or the STO-01 traceability rule. The status is `human_needed`, not `passed`: the live gate, the capture-machine literal arm, three-OS CI, the Windows host check and the operator's confirmation of the split are all still owed, and none of them can be checked from this machine.

---

_Verified: 2026-12-03_
_Verifier: Claude (gsd-verifier)_
