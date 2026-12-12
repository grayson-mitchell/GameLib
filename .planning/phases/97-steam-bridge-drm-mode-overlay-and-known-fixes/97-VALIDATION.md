---
phase: "97"
slug: "steam-bridge-drm-mode-overlay-and-known-fixes"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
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

Filled by the planner from the PLAN.md task IDs. Phase 97 requirement-to-test map:

| Req / SC | Behavior | Test Type | Automated Command | File Exists |
|---|---|---|---|---|
| STM-05 / 97 SC1 | Four verdict writers | replay the 10 deferred steps already recorded | `cargo test -p gamelib-steambridge --test golden_verdict` (drop `DEFERRED_OPS`, `DEFERRED_STEPS = 10`) | goldens exist |
| 97 SC1 | D-10/D-12/D-16 route, install-route and direct-launch changes | documented deltas in `golden_route.rs`, `golden_install_route.rs`, `golden_direct_launch.rs`; `bottled_no_widening.rs` updated in the same plan | `cargo test -p gamelib-steamlaunch --test golden_route --test golden_install_route --test golden_direct_launch --test bottled_no_widening` | goldens exist; deltas ❌ W0 |
| 97 SC2 | Per-game known fixes (tier-1 env/verbs/runInPrefix/args/override, tier-2 registry/dllOverrides/overlays/shimFeatures, DLL table, GameMaker default) | golden family `known_fixes` recorded from `applySteamBridgeKnownFixes` | `cargo test -p gamelib-steambridge --test golden_known_fixes` | ❌ W0 |
| 97 SC3 | Head arms (TCP plain, no-steam-api, withheld, without-Steam, shim error, CEG refusal, exe unresolved, bottle absent) | golden family `launch_head`: the `LaunchInput` and ordered effects, recorded from the TS `launchBridgeGameBody` | `cargo test -p gamelib-steambridge --test golden_launch_head` | ❌ W0 |
| 97 SC3 | D-11: path confined, `O_NOFOLLOW`, planted symlink refused, foreign bottle refused | Rust unit tests | `cargo test -p gamelib-steambridge --lib prod::` | ❌ W0 |
| Shutdown contract | New in-flight work holds a Registrant; spawns are Helper | extend `tests/shutdown*.rs` | `cargo test -p gamelib-steambridge --test shutdown` | exists; edited |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] TS oracle recorders for this sub-phase: `launch_head`, `known_fixes`, `direct_bridge_verdict`, `notices` copy. Each family needs `MANIFEST.json {count, floor}` and a floor in the test itself (82 D-05).
- [ ] Before any rig deletion, move the `GATE_TAGS` literal off `harness.ts` (Pitfall 7). The deletion itself is 97.3's, but the move may land early.
- [ ] Worktree prep for real-CrossOver tests: copy `build/steamclient-layer/` from the main checkout and add a `GAMELIB_REQUIRE_REAL_CROSSOVER=1` guard. 97.1 needs it first; 97 may seed it.

---

## Manual-Only Verifications

All 97 behaviors have automated verification. The manual and live items belong to 97.3: the Shift+Tab overlay and the DRM titles live.

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 60s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
