---
phase: "97"
slug: "steam-bridge-drm-mode-overlay-and-known-fixes"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-13"
---

# Phase 97 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.
> Source: `97-RESEARCH.md` § Validation Architecture. Phase 97 was split (D-13). This file covers
> **97 only**: the head, the verdict and known fixes, all built dark. The DRM, overlay, deletion and
> live-gate rows of the research map belong to 97.1, 97.2 and 97.3, which seed their own VALIDATION.md.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (per-crate integration tests, golden loader `tests/common/mod.rs::load_family_in`); jest for schedules, port-complete gates and the TS oracle recorders |
| **Config file** | `src-tauri/crates/gamelib-steambridge/Cargo.toml`; `jest.config.js` |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-steambridge --test <family> 2>&1 \| tail -40` (narrowest family), or one jest file via `pnpm exec jest --runTestsByPath <file> 2>&1 \| tail -40` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-steambridge -p gamelib-steamlaunch -p gamelib-steaminstall -p gamelib-steamsvc -p gamelib-engine -p gamelib-proc -p gamelib-knownfix 2>&1 \| grep -E "test result\|FAILED\|panicked" \| tail -40`, then `pnpm check:ipc-contract && pnpm codecheck && pnpm lint && pnpm planning-gates && pnpm find-deadcode 2>&1 \| tail -40`, then `pnpm test 2>&1 \| tail -40` |
| **Estimated runtime** | ~60 seconds per task family; the full suite runs several minutes |

Known noise (96.4-VALIDATION):
- The host-dependent `cargo test --bin gamelib-shell` failure `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`.
- Two `clippy::type_complexity` warnings in `steambridge_dispatch.rs`.
- The flaky `session::launch::tail_tests::the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record`.

After any channel change, run `pnpm gen:ipc-contract`, never bare `cargo fmt`.

---

## Sampling Rate

- **After every task commit:**
  - Run the narrowest `cargo test -p <crate> --test <family>`, or the one jest file touched.
  - Run `npx prettier --check` over the exact paths written. Check `--file-info` first. `.planning/**` is prettier-ignored: say so and omit the check there.
- **After every plan wave:** run the schedule and port-complete jest set, `pnpm check:ipc-contract`, `pnpm find-deadcode`, and the Rust crates the wave touched.
- **Before `/gsd-verify-work`:** the full suite and `pnpm planning-gates` must be green. 97 has no live gate (D-13 puts it in 97.3).
- **Max feedback latency:** 60 seconds.

---

## Per-Task Verification Map

Filled by 97-11 from the PLAN.md task IDs of 97-01 to 97-11 (28 tasks, every one with an `<automated>` command; all serve STM-05).
Each command is the task's own, shortened to the tests it runs; a `cd src-tauri &&` prefix is implied for `cargo`. The full
`<verify>` block of each task, with the `clippy -D warnings`, `cargo fmt --check`, `pnpm codecheck` and scoped
`npx prettier --check` steps that task carried, is in its PLAN file.

| Task | SC | Automated command | File it creates or edits | Status |
|------|----|-------------------|--------------------------|--------|
| 97-01-T1 | SC3 | `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1 pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts` then the same without the flag, plus `fakeHomeIsolation.test.ts`; `cargo test -p gamelib-steambridge --test gate_tags` | `testUtils/steamBridgeOracle/headRig.ts`, `steamBridgeLaunchHead.oracle.test.ts`, `launch_head/MANIFEST.json` | ✅ |
| 97-01-T2 | SC3 | the same oracle test plus `cargo test -p gamelib-steambridge --test gate_tags` | `steamBridgeLaunchHead.oracle.test.ts`, `headRig.ts`, `launch_head/` goldens | ✅ |
| 97-01-T3 | SC2, SC3 | the same oracle test plus `fakeHomeIsolation.test.ts` and `gate_tags` | `steamBridgeLaunchHead.oracle.test.ts`, `headRig.ts`, `launch_head/` goldens (49 cases) | ✅ |
| 97-02-T1 | SC2 | `jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeKnownFixes.oracle.test.ts` (record, then verify) | `steamBridgeKnownFixes.oracle.test.ts`, `known_fixes/` goldens | ✅ |
| 97-02-T2 | SC3 | `jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeNotices.oracle.test.ts`; `cargo test -p gamelib-steambridge --test gate_tags` | `steamBridgeNotices.oracle.test.ts`, `notices/` goldens | ✅ |
| 97-02-T3 | SC1 | `jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeDirectVerdict.oracle.test.ts`; `cargo test -p gamelib-steambridge --test gate_tags` | `steamBridgeDirectVerdict.oracle.test.ts`, `direct_bridge_verdict/` goldens | ✅ |
| 97-03-T1 | SC1 | `cargo test -p gamelib-steambridge --test golden_verdict` and `--lib verdict::` | `src/verdict.rs`, `tests/golden_verdict.rs` | ✅ |
| 97-03-T2 | SC1 | `cargo test -p gamelib-steambridge --test golden_verdict`; `cargo test -p gamelib-steamlaunch --test golden_route` | `src/verdict.rs`, `tests/golden_verdict.rs`, `verdict/deltas.json` | ✅ |
| 97-04-T1 | SC1 | `cargo test -p gamelib-steamlaunch --test golden_route --test golden_install_route --test bottled_no_widening` and `--lib route::` | `gamelib-steamlaunch/src/route.rs`, `tests/golden_route.rs`, `tests/golden_install_route.rs` | ✅ |
| 97-04-T2 | SC1 | the same three tests plus `--test golden_launch --test golden_direct_launch` and `--lib` | `route.rs`, `tests/golden_route.rs`, `tests/golden_install_route.rs` | ✅ |
| 97-05-T1 | SC3 | `cargo test -p gamelib-steambridge --lib head::wine_log` and `--lib prod::`; `--test golden_launch_flow` | `src/head/wine_log.rs`, `src/head/mod.rs`, `Cargo.toml` | ✅ |
| 97-05-T2 | SC3 | `--lib head::wine_log`, `--lib prod::`, `--lib session::launch`; `--test golden_launch_flow --test two_sessions` | `src/prod.rs`, `src/session/launch.rs`, `src/head/wine_log.rs` | ✅ |
| 97-06-T1 | SC1 | `cargo test -p gamelib-steamlaunch --test golden_direct_bridge_verdict --test golden_direct_launch` | `gamelib-steamlaunch/src/direct.rs`, `tests/golden_direct_bridge_verdict.rs` | ✅ |
| 97-06-T2 | SC1 | `cargo test -p gamelib-steamlaunch --test golden_direct_bridge_verdict --test golden_direct_launch --test golden_route` and `--lib direct::` | `direct.rs`, `gamelib-steamlaunch/src/prod.rs`, `tests/golden_direct_bridge_verdict.rs` | ✅ |
| 97-07-T1 | SC2 | `cargo test -p gamelib-steambridge --test golden_known_fixes` and `--lib head::` | `src/head/known_fixes.rs`, `src/head/ports.rs`, `tests/golden_known_fixes.rs` | ✅ |
| 97-07-T2 | SC2 | the same plus `cargo test -p gamelib-knownfix` | `known_fixes.rs`, `ports.rs`, `prod.rs`, `tests/head_ports/mod.rs` | ✅ |
| 97-08-T1 | SC3 | `cargo test -p gamelib-steambridge --test golden_notices` | `src/head/notices.rs`, `src/head/ports.rs`, `tests/golden_notices.rs` | ✅ |
| 97-08-T2 | SC3 | `--test golden_notices`, `--lib head::notices`, `pnpm lint-translations` | `notices.rs`, `ports.rs`, `prod.rs` | ✅ |
| 97-08-T3 | SC3 | `cargo test -p gamelib-steambridge --lib head::connectivity` | `src/head/connectivity.rs` | ✅ |
| 97-09-T1 | SC3 | `cargo test -p gamelib-steambridge --test head_engine` | `src/head/engine.rs`, `tests/head_engine.rs` | ✅ |
| 97-09-T2 | SC3 | `--test head_engine`, `--lib head::engine`, `cargo test -p gamelib-engine` | `engine.rs`, `prod.rs`, `tests/head_engine.rs` | ✅ |
| 97-09-T3 | SC3 | `--test head_engine`, `--lib head::`, `--test golden_known_fixes --test golden_notices` | `src/head/settings.rs` | ✅ |
| 97-10-T1 | SC3 | `cargo test -p gamelib-steambridge --test golden_launch_head --test golden_launch_flow` | `src/head/run.rs`, `src/head/input.rs`, `tests/golden_launch_head.rs` | ✅ |
| 97-10-T2 | SC3 | `--test golden_launch_head` and `--lib head::` | `run.rs`, `ports.rs`, `tests/golden_launch_head.rs`, `tests/head_ports/mod.rs` | ✅ |
| 97-10-T3 | SC2, SC3 | `--test golden_launch_head --test golden_known_fixes --test golden_notices --test head_engine --test golden_verdict --test golden_launch_flow`, `--lib head::` | `run.rs`, `prod.rs`, `tests/golden_launch_head.rs` | ✅ |
| 97-11-T1 | SC3, shutdown | `cargo test -p gamelib-steambridge --test shutdown_head --test head_log_hygiene`; `--test golden_launch_head --test shutdown_session`; `cargo test -p gamelib-proc` | `src/head/run.rs`, `tests/shutdown_head.rs`, `tests/head_log_hygiene.rs`, `tests/head_rig/mod.rs` | ✅ |
| 97-11-T2 | SC3 (D-14) | `pnpm exec jest --runTestsByPath` the four schedule files plus `steamLaunchPortComplete` and `steamLibShimSchedule`; `pnpm codecheck`; `npx prettier --check` | `steamLaunchShimSchedule`, `steamServicesShimSchedule`, `engineWineShimSchedule`, `launchPortComplete` tests | ✅ |
| 97-11-T3 | all | the full suite below; the frontmatter's Wave 0 flag counts 1 under `grep -c` (`.planning/**` is prettier-ignored: no prettier check) | `97-VALIDATION.md` | ✅ |

Phase 97 requirement-to-test map (what each success criterion rests on):

| Req / SC | Behavior | Test Type | Automated Command | File Exists |
|---|---|---|---|---|
| STM-05 / 97 SC1 | Four verdict writers | replay the 10 deferred steps already recorded | `cargo test -p gamelib-steambridge --test golden_verdict` (drop `DEFERRED_OPS`, `DEFERRED_STEPS = 10`) | goldens exist |
| 97 SC1 | D-10/D-12/D-16 route, install-route and direct-launch changes | documented deltas in `golden_route.rs`, `golden_install_route.rs`, `golden_direct_launch.rs`; `bottled_no_widening.rs` updated in the same plan | `cargo test -p gamelib-steamlaunch --test golden_route --test golden_install_route --test golden_direct_launch --test bottled_no_widening` | goldens exist; deltas ❌ W0 |
| 97 SC2 | Per-game known fixes (tier-1 env/verbs/runInPrefix/args/override, tier-2 registry/dllOverrides/overlays/shimFeatures, DLL table, GameMaker default) | golden family `known_fixes` recorded from `applySteamBridgeKnownFixes` | `cargo test -p gamelib-steambridge --test golden_known_fixes` | ❌ W0 |
| 97 SC3 | Head arms (TCP plain, no-steam-api, withheld, without-Steam, shim error, CEG refusal, exe unresolved, bottle absent) | golden family `launch_head`: the `LaunchInput` and ordered effects, recorded from the TS `launchBridgeGameBody` | `cargo test -p gamelib-steambridge --test golden_launch_head` | ❌ W0 |
| 97 SC3 | D-11: path confined, `O_NOFOLLOW`, planted symlink refused, foreign bottle refused | Rust unit tests | `cargo test -p gamelib-steambridge --lib prod::` | ❌ W0 |
| Shutdown contract | New in-flight work holds a Registrant; spawns are Helper | `tests/shutdown_head.rs` (one test per binary: a cancelled `global()` token cannot reset) | `cargo test -p gamelib-steambridge --test shutdown_head` | exists (97-11) |
| T-28-04 | The head's log lines carry appIds and fixed words, never a path, setting or HOME | `tests/head_log_hygiene.rs` over every `launch_head` case | `cargo test -p gamelib-steambridge --test head_log_hygiene` | exists (97-11) |
| 97 SC3 (D-14) | The update-gate rows are dated 93 | the schedule gates | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts` | exists (97-11) |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] TS oracle recorders for this sub-phase: `launch_head`, `known_fixes`, `direct_bridge_verdict`, `notices` copy. Each family needs `MANIFEST.json {count, floor}` and a floor in the test itself (82 D-05). Delivered by 97-01 and 97-02; the Rust replays hold each family to its floor.
- [x] Before any rig deletion, move the `GATE_TAGS` literal off `harness.ts` (Pitfall 7). Not 97's: the literal is still in `harness.ts` and `gate_tags.rs` reads it there. The move belongs to 97.3, whose cutover deletes the rig; nothing in 97 deletes it. Closed for 97 by being handed over, not by being done.
- [x] Worktree prep for real-CrossOver tests: copy `build/steamclient-layer/` from the main checkout and add a `GAMELIB_REQUIRE_REAL_CROSSOVER=1` guard. Not 97's: no 97 test needs a real CrossOver, and `build/steamclient-layer/` is absent here. 97.1 needs it first and seeds it. Closed for 97 by being handed over, not by being done.

---

## Manual-Only Verifications

All 97 behaviors have automated verification. The manual and live items belong to 97.3: the Shift+Tab overlay and the DRM titles live.

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies (28 of 28 carry an `<automated>` command)
- [x] Sampling continuity: no 3 consecutive tasks without automated verify (none lacks one)
- [x] Wave 0 covers all MISSING references (the recorders are delivered; the `GATE_TAGS` move and the real-CrossOver prep are handed to 97.3 and 97.1)
- [x] No watch-mode flags
- [ ] Feedback latency < 60s: not met for the full battery. The cargo battery builds and runs about 150 test binaries (about 5 minutes to build, then a long serial run), and `pnpm test` takes about 4 minutes. A task's own command is under 60 s warm; the 60 s bound holds per task, not for the battery
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** 97-11 closed sub-phase 97 on 2026-12-13; `status` stays `draft` for `/gsd-validate-phase` to set.

## Validation Audit 2026-12-13

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
