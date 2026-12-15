---
phase: "92"
slug: "gog-amazon-and-sideloaded-runners"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: true) (#2117)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-03"
---

# Phase 92 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.
> Source: `92-RESEARCH.md` § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | jest (projects `src/backend`, `src/common`, `src/frontend`, `src/preload`, `meta`, `relay`) and `cargo test` |
| **Config file** | `jest.config.js`; `src-tauri/Cargo.toml` workspace; `.github/workflows/rust-test.yml` |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-gog` and `npx jest src/backend/testUtils/gogOracle` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch && cargo test --bin gamelib-shell`, then `pnpm codecheck && npx jest src/backend src/common meta && pnpm planning-gates` |
| **Estimated runtime** | ~300 seconds (full); ~30 seconds (quick) |

---

## Sampling Rate

- **After every task commit:** the crate's affected `--test golden_*` plus the jest file the task touched, plus `npx prettier --check <exact non-ignored paths>`
- **After every plan wave:** `cargo test -p gamelib-gog -p gamelib-launch`, `cargo test --bin gamelib-shell`, `pnpm codecheck`, all schedule tests, `pnpm planning-gates`
- **Before `/gsd-verify-work`:** full suite green on the three-OS CI matrix; no signed build in 92 (D-02)
- **Max feedback latency:** 300 seconds

---

## Per-Task Verification Map

Requirement → test map, corrected at 92 end to the test binaries that exist (92-25). The per-task rows are `## Per-task map (92 end)` below:

| Req ID | Behavior | Test Type | Automated Command | File Exists | Status |
|--------|----------|-----------|-------------------|-------------|--------|
| STO-02 | gogdl output parsers match real captures | unit/golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_parsers --test output_transcripts` | ✅ | ✅ green |
| STO-02 | runner argv/env/redacted line/stream per command | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_runner --test golden_argv` | ✅ | ✅ green |
| STO-02 | sign-in, credentials TTL + single-flight, probe verdict, sign-out order | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_auth --test login_stub --test logout_paths` | ✅ | ✅ green |
| STO-02 | library refresh, overlay, D-09 reconcile delta | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_library --test golden_library_init --test golden_library_reads` | ✅ | ✅ green |
| STO-02 | install/update/repair/move/import/uninstall | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_install --test golden_setup` | ✅ | ✅ green |
| STO-02 | Windows elevation statements, batching, retry; quoting vectors | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_elevation` | ✅ | ✅ green |
| STO-02 | launch argv, wine flags, comet start/skip/kill, REDmod, known-fix precedence | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_launch --test launch_stub` | ✅ | ✅ green |
| STO-02 | save-path resolution and save-sync loop | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_saves --test saves_stub` | ✅ | ✅ green |
| STO-02 | presence keep-alive / quit DELETE; playtime post and queue drain | golden/unit | `cd src-tauri && cargo test -p gamelib-gog --test golden_presence_playtime --test presence_keepalive` | ✅ | ✅ green |
| STO-02 | `GogHooks` answers every gog hook at golden/hooks parity | golden | `cd src-tauri && cargo test -p gamelib-gog --test golden_hooks` | ✅ | ✅ green |
| STO-02 | composite ManagerHooks routes gog to Rust | unit | `cd src-tauri && cargo test --bin gamelib-shell hooks` | ❌ 92.1 | 92.1 |
| STO-02 | native GOG-only channels, router keys equal `nativeChannels.json` | unit | `cd src-tauri && cargo test --bin gamelib-shell native_router` + `pnpm -s check:ipc-contract` | ❌ 92.1 | 92.1 |
| STO-02 | D-10 sanitizer at any depth | golden | `cd src-tauri && cargo test -p gamelib-launch --test golden_redaction` | ✅ | ✅ green |
| STO-02 | fixtures carry no capture-machine identifier | unit | `npx jest src/backend/__tests__/gogFixtureRedaction.test.ts` | ✅ | ✅ green |
| STO-02 (SC3) | gog TS, `save_sync`, GOG-only registrations deleted | gate | `npx jest src/backend/__tests__/gogPortComplete.test.ts` | ❌ 92.1 | 92.1 |
| STO-02 | survivors scheduled with valid `deletedBy` (incl. 92.1) | gate | `npx jest src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/humbleShortcutsShimSchedule.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` and the other schedule tests | ✅ | ✅ green |
| SC2 | Discord client dependency or toggle cannot return | gate | `npx jest src/backend/__tests__/discordPresenceAbsent.test.ts` | ✅ | ✅ green |
| CI | new crate in the multi-crate step | gate | `npx jest meta/__tests__/rustTestWorkflow.test.ts` | ✅ | ✅ green |

The three `92.1` rows are deferred, not red: the shell hooks arm, the native router and the port-complete gate test are built by 92.1 (the cut-over); `92-HANDOFF.md` lists them.

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky · 92.1 deferred to the cut-over*

---

## Wave 0 Requirements

- [x] `.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md` — eight items, written before any code (D-02, D-20)
- [x] Re-schedule table for the 51 `deletedBy: 92` rows + 92.1 support in three tests
- [x] `82-STATE-OWNERSHIP.md` amendment + `storeMirrorSchedule.test.ts`
- [x] `src/backend/testUtils/gogOracle/harness.ts` and the D-05 capture arm with redaction + identifier-leak test
- [x] `src-tauri/crates/gamelib-gog` (+cli) skeleton, `rust-test.yml` entry, `rustTestWorkflow.test.ts` literal
- [x] Shared `gamelib-launch` additions if 91 has not landed: public `powershell_literal`, `wine_flags`, composite hooks helper, save-path module
- [x] `discordPresenceAbsent.test.ts` with a planted-violation self-test

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Operator round trip: sign in, library, install/update/repair/move/uninstall, launch, cloud saves | STO-02 | Live GOG account + signed build; the live proof is the 92.2 gate (D-02, D-20) | `92.2-HUMAN-UAT.md` items 1-5, 8 |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [ ] Feedback latency < 300s (not met: the full gog suite is ~88 minutes wall on this Mac, `## Local proof (92 end)`; the per-task quick run stays under 300 s)
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-13 (Feedback-latency item stays unchecked: the full gog suite is ~88 min on this Mac, quick runs under 300 s)

## Per-task map (92 end)

One row per task of 92-01..92-26 (78). `green`: the plan's SUMMARY ends `## Self-Check: PASSED` and its test targets are inside the full local run below; `manual`: a checkpoint; `pending`: 92-25 Task 4 (the push, not run); `blocked`: 92-25 Task 2, whose pre-push scan found one hit (below), so the plan stopped before the push. The Automated command column is the test target of that task's `<verify>`, shortened.

| Task | Plan | Wave | Type | Automated command (test target) | Status |
|------|------|------|------|---------------------------------|--------|
| 92-01-T1 | 01 | 1 | tracer | && node -e 'const u=require(process.env.HOME+"/.claude/gsd-core/bin/lib/uat.cjs");const r=u.parseUatItemsWithS | green |
| 92-01-T2 | 01 | 1 | auto | node -e 'const u=require(process.env.HOME+"/.claude/gsd-core/bin/lib/uat.cjs");const r=u.parseUatItemsWithStat | green |
| 92-01-T3 | 01 | 1 | auto | pnpm planning-gates | green |
| 92-02-T1 | 02 | 2 | tracer | pnpm exec jest --runTestsByPath $T/humbleShortcutsShimSchedule.test.ts $T/infoShimSchedule.test.ts $T/launchPortComplete.test.ts | green |
| 92-02-T2 | 02 | 2 | auto | pnpm exec jest --runTestsByPath $T/engineWineShimSchedule.test.ts $T/humbleShortcutsShimSchedule.test.ts $T/infoShimSchedule.test.ts $T/launchPortComplete.test.ts $T/moduleStateCensus.test.ts $T/diPha | green |
| 92-02-T3 | 02 | 2 | auto | pnpm exec jest --runTestsByPath $S $T/steamServicesShimSchedule.test.ts $T/legendaryPortComplete.test.ts $T/humblePortComplete.test.ts $T/engineWineShimSchedule.test.ts $T/humbleShortcutsShimSchedule. | green |
| 92-03-T1 | 03 | 2 | tracer | cargo test -p gamelib-gog-cli --test cli; pnpm exec jest --runTestsByPath src/backend/__tests__/cargoFeatures.test.ts | green |
| 92-03-T2 | 03 | 2 | auto | cargo test -p gamelib-gog -p gamelib-gog-cli; cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings | green |
| 92-03-T3 | 03 | 2 | auto | pnpm exec jest --runTestsByPath meta/__tests__/rustTestWorkflow.test.ts src/backend/__tests__/cargoFeatures.test.ts | green |
| 92-04-T1 | 04 | 2 | tracer | pnpm exec jest --runTestsByPath $F | green |
| 92-04-T2 | 04 | 2 | auto | cargo test -p gamelib-launch --test powershell_literal --test golden_runner; cargo test -p gamelib-launch --lib call_runner | green |
| 92-04-T3 | 04 | 2 | auto | cargo test -p gamelib-launch --test golden_redaction; cargo test -p gamelib-launch --lib sanitize | green |
| 92-05-T1 | 05 | 3 | tracer | cargo test -p gamelib-gog --test captures; pnpm exec jest --runTestsByPath meta/__tests__/gogRedact.test.ts $B/gogFixtureRedaction.test.ts $B/fakeHomeIsolation.test.ts; pnpm find-deadcode | green |
| 92-05-T2 | 05 | 3 | auto | cargo test -p gamelib-gog --test captures; pnpm exec jest --runTestsByPath meta/__tests__/gogRedact.test.ts src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-05-T3 | 05 | 3 | checkpoint:human-action | manual | manual |
| 92-06-T1 | 06 | 3 | tracer | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-06-T2 | 06 | 3 | auto | npx jest --runTestsByPath $G/__tests__/harness.test.ts | green |
| 92-06-T3 | 06 | 3 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O $G/__tests__/harness.test.ts src/backend/__tests__/gogFixtureRedaction.test.ts; pnpm find-deadcode | green |
| 92-07-T1 | 07 | 4 | checkpoint:human-action | manual | manual |
| 92-07-T2 | 07 | 4 | tracer | cargo test -p gamelib-gog --test captures; pnpm exec jest --runTestsByPath meta/__tests__/captureGogLifecycle.test.ts meta/__tests__/gogRedact.test.ts src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-07-T3 | 07 | 4 | auto | cargo test -p gamelib-gog --test captures; pnpm exec jest --runTestsByPath meta/__tests__/captureGogLifecycle.test.ts meta/__tests__/gogRedact.test.ts src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-08-T1 | 08 | 4 | tracer | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-08-T2 | 08 | 4 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-08-T3 | 08 | 4 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts; pnpm find-deadcode | green |
| 92-09-T1 | 09 | 4 | tracer | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-09-T2 | 09 | 4 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-09-T3 | 09 | 4 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts; pnpm find-deadcode | green |
| 92-10-T1 | 10 | 4 | tracer | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-10-T2 | 10 | 4 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-10-T3 | 10 | 4 | auto | npx jest --runTestsByPath $O $L; npx jest --runTestsByPath $O $L src/backend/__tests__/gogFixtureRedaction.test.ts; pnpm find-deadcode | green |
| 92-11-T1 | 11 | 5 | tracer | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-11-T2 | 11 | 5 | auto | npx jest --runTestsByPath $P $E; npx jest --runTestsByPath $P $E src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-11-T3 | 11 | 5 | auto | npx jest --runTestsByPath $O; npx jest --runTestsByPath $O $D/parsers.oracle.test.ts $D/elevation.oracle.test.ts src/backend/__tests__/gogFixtureRedaction.test.ts; pnpm find-deadcode | green |
| 92-12-T1 | 12 | 5 | tracer | npx jest --runTestsByPath "$@"; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-12-T2 | 12 | 5 | auto | npx jest --runTestsByPath "$@"; npx jest --runTestsByPath $O src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-12-T3 | 12 | 5 | auto | npx jest --runTestsByPath "$@"; npx jest --runTestsByPath $S/__tests__/library.test.ts $S/__tests__/gogPresenceKeepAlive.test.ts src/backend/sidecar/__tests__/runnerMiscFlows.test.ts; npx jest --runTe | green |
| 92-13-T1 | 13 | 6 | tracer | cargo test -p gamelib-gog --lib --test golden_parsers; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-13-T2 | 13 | 6 | auto | cargo test -p gamelib-gog --lib --test golden_argv --test output_transcripts --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-13-T3 | 13 | 6 | auto | cargo test -p gamelib-gog; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings; pnpm exec jest --runTestsByPath src/backend/__tests__/gogFixtureRedaction.test.ts | green |
| 92-14-T1 | 14 | 7 | tracer | cargo test -p gamelib-gog --lib --test runner_stub --test shutdown_stub --test scaffold; cargo build -q -p gamelib-gog --features harness --bin gamelib-gog-stub; cargo clippy -p gamelib-gog --all-targ | green |
| 92-14-T2 | 14 | 7 | auto | cargo test -p gamelib-gog --test golden_runner --test golden_argv --test idle_bound --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-14-T3 | 14 | 7 | auto | cargo test -p gamelib-gog --test http_requests --test stores --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-15-T1 | 15 | 8 | tracer | cargo test -p gamelib-gog --lib --test credentials_stub --test credentials_shutdown --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-15-T2 | 15 | 8 | auto | cargo test -p gamelib-gog --lib --test golden_auth --test credentials_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-15-T3 | 15 | 8 | auto | cargo test -p gamelib-gog --lib --test golden_auth --test credentials_stub; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings; npx jest --runTestsByPath src/backend/sto | green |
| 92-16-T1 | 16 | 8 | tracer | cargo test -p gamelib-gog --test golden_elevation; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-16-T2 | 16 | 8 | auto | cargo test -p gamelib-gog --test golden_elevation --test golden_setup --test scaffold; cargo test -p gamelib-gog elevation; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D war | green |
| 92-16-T3 | 16 | 8 | auto | cargo test -p gamelib-gog -p gamelib-gog-cli; cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings | green |
| 92-17-T1 | 17 | 9 | tracer | cargo test -p gamelib-gog --lib --test login_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-17-T2 | 17 | 9 | auto | cargo test -p gamelib-gog --lib --test golden_auth --test login_stub --test logout_paths --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-17-T3 | 17 | 9 | auto | cargo test -p gamelib-gog --lib --test golden_auth --test login_stub --test logout_paths; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings; npx jest --runTestsByPath s | green |
| 92-18-T1 | 18 | 9 | tracer | cargo test -p gamelib-gog --test golden_library --test mirror --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-18-T2 | 18 | 9 | auto | cargo test -p gamelib-gog --test golden_library --test refresh_flight --test mirror --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-18-T3 | 18 | 9 | auto | cargo test -p gamelib-gog --test golden_library --test mirror --test refresh_flight; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings; pnpm planning-gates | green |
| 92-19-T1 | 19 | 10 | tracer | cargo test -p gamelib-gog --test golden_library_reads --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-19-T2 | 19 | 10 | auto | cargo test -p gamelib-gog --test golden_library_reads --test golden_library --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-19-T3 | 19 | 10 | auto | cargo test -p gamelib-gog --test golden_library_reads --test golden_library; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-20-T1 | 20 | 11 | tracer | cargo test -p gamelib-gog --test presence_keepalive --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-20-T2 | 20 | 11 | auto | cargo test -p gamelib-gog --test golden_presence_playtime --test presence_keepalive --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-20-T3 | 20 | 11 | auto | cargo test -p gamelib-gog --test golden_library_init; cargo test -p gamelib-gog --test golden_library --test golden_library_reads --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-featu | green |
| 92-21-T1 | 21 | 11 | tracer | cargo test -p gamelib-gog --test install_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-21-T2 | 21 | 11 | auto | cargo test -p gamelib-gog --test golden_install --test golden_setup --test install_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-21-T3 | 21 | 11 | auto | cargo test -p gamelib-gog -p gamelib-gog-cli; cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings | green |
| 92-22-T1 | 22 | 11 | tracer | cargo test -p gamelib-gog --test saves_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-22-T2 | 22 | 11 | auto | cargo test -p gamelib-gog --test golden_saves --test saves_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-22-T3 | 22 | 11 | auto | cargo test -p gamelib-gog; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-23-T1 | 23 | 12 | tracer | cargo test -p gamelib-gog --test lifecycle_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-23-T2 | 23 | 12 | auto | cargo test -p gamelib-gog --test lifecycle_stub --test shutdown_repair_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-23-T3 | 23 | 12 | auto | cargo test -p gamelib-gog -p gamelib-gog-cli; cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings | green |
| 92-24-T1 | 24 | 13 | tracer | cargo test -p gamelib-gog --test launch_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-24-T2 | 24 | 13 | auto | cargo test -p gamelib-gog -p gamelib-gog-cli; cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings | green |
| 92-25-T1 | 25 | 15 | tracer | pnpm planning-gates | green |
| 92-25-T2 | 25 | 15 | auto | pnpm planning-gates | green (scan hit accepted by the operator; see Pre-push scan) |
| 92-25-T3 | 25 | 15 | checkpoint:decision | manual | manual |
| 92-25-T4 | 25 | 15 | auto | npx jest meta/__tests__/clippyRatchet.test.ts; pnpm planning-gates | green (pushed fast-forward to `phase-92-gog-rust`, tip `b0f6d4c663`) |
| 92-26-T1 | 26 | 14 | tracer | cargo test -p gamelib-gog --test launch_stub --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-26-T2 | 26 | 14 | auto | cargo test -p gamelib-gog --test golden_hooks --test golden_launch --test scaffold; cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings | green |
| 92-26-T3 | 26 | 14 | auto | cargo test -p gamelib-gog -p gamelib-gog-cli; cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings | green |

## Local proof (92 end)

**Run:** "working tree" run, 2026-12-13, on the Mac (darwin, rustc stable for tests, `+1.99.1` for clippy). The suites ran at `2ab7d0c7e0`; the two `fix(92-25)` commits that follow touch jest test files only (`bc1cd109be`, `a4a4e12bc2`), so the Rust results hold at the head `a4a4e12bc2` before the docs commits.
**Dirty paths** (`git status --porcelain -- src src-tauri meta .github` at the start; none of them 92 or 92-25, none staged or reverted by this plan): `src-tauri/crates/gamelib-i18n/src/lib.rs`, `src-tauri/crates/gamelib-steaminstall/src/errors.rs`, `src-tauri/crates/gamelib-steamlib/tests/persist_window.rs` (another session's phase 91/95 work).

| Command | Result |
|---|---|
| `cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch -- --nocapture` (88 min wall; exec stalls behind a saturated `syspolicyd`, the tests themselves take seconds) | 72 test binaries, 1010 passed, 0 failed, 0 ignored; Doc-tests `gamelib_gog` and `gamelib_launch` ran. The six `panicked` lines are the expected panics of self-tests (`assert_floor` below its floor, `a_panicking_op_answers_panic`, the ps-oracle backtick refusal, the single-flight panicking leader) |
| `cargo test --bin gamelib-shell` | 1272 passed, 2 failed, 2 ignored. The two reds are not from 92 (see **Reds not from 92**) |
| `pnpm codecheck` | exit 0 |
| `npx jest src/backend src/common meta` | first run: 17859 passed, 60 skipped, 5 failed (708 suites passed, 5 failed). Four of the five were 92's and are fixed (below); re-run of those four suites: 723 passed. The fifth is not 92's |
| `pnpm lint` | first run: production PASS, tests FAIL (2 `no-unused-vars` errors in `library.oracle.test.ts`, 92-09's); after the fix commit: `production: PASS \| tests: PASS` |
| `pnpm find-deadcode` (knip) | PASS (307 baselined findings) |
| `pnpm planning-gates` | 13/13 passed (the new `92-coverage-gate.py` is the thirteenth; runner floor 13) |
| `cargo +1.99.1 clippy --workspace --all-targets --message-format=json` then `node ../meta/clippyRatchet.cjs <file> --list` | `PASS (darwin, toolchain 1.99.1)`; 0 warnings (the darwin ceiling map is `{}`, so a single warning would have failed) |
| `cargo +1.99.1 fmt --all --check` | one file differs: `src-tauri/src/ipc_contract.rs` (last touched by `9b33e2adaf`, 91.2-23; no 92 commit touches it; rust-test.yml has no fmt step). Not from 92 |
| `npx jest src/backend/__tests__/gogFixtureRedaction.test.ts`, `meta/__tests__/rustTestWorkflow.test.ts` | green inside the jest run above |

**Reds fixed here (D-13), each its own commit:**

- `bc1cd109be` `fix(92-25): the schedule tests list the GOG oracle files that import survivors`: `humbleShortcutsShimSchedule`, `engineWineShimSchedule` (and through it `launchPortComplete` and `engineWinePortComplete`) failed because the gogOracle harness, scripted runner, launch rig and install rig (92-06, 92-10, 92-11) import survivors the schedules list as callers. 92-02 had verified green before the rigs existed. The oracle files are added to five caller lists (`RUNNER_SHIM_IMPORTERS`, `FUNNEL_HOOK_IMPORTERS`, `LAUNCHER_IMPORTERS`, `LOGIN_SEAM_CALLERS`, `SHORTCUT_RESOLVER_CALLERS`); 92.1 drops them with `gogOracle/` (`92-HANDOFF.md` `## 92.1`).
- `a4a4e12bc2` `fix(92-25): drop two unused constants from the GOG library oracle test`: `REAL_GAMES` and `SEED_AB`, left unused by 92-09.

**Reds not from 92 (recorded, not fixed; the scope boundary):**

- `meta/__tests__/genI18nGateScope.test.ts` A-17 ANTI-ROT: the committed `meta/i18nForkTouchedFiles.json` lacks `src/frontend/screens/Library/storeLibraryVisibility.ts`, added by `e08adf714a` (a non-92 commit among the 21 other commits). The regeneration is the pre-push routine of that session's work. CI is the arbiter (the test only runs where the merge-base is fetched).
- `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` and `steamsvc_dispatch::tests::a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes` (`--bin gamelib-shell`): both reproduce on a re-run of the two alone. No 92 commit touches `steamlaunch_dispatch.rs`, `steamsvc_dispatch.rs` or the steam crates; the first reads the host's system Steam library path and the second a local download, and the working tree carries another session's uncommitted `gamelib-steaminstall/src/errors.rs`. CI's Linux and Windows legs are the arbiter.

**Per-family replays, `compared N floor N`** (from the run; N >= floor in every line; the `scaffold compared 4 floor 5` line is the guard's own below-floor self-test, followed by its expected panic):

| family | compared | floor |
|---|---|---|
| runner | 33 (argv) and 33 (replay) | 33 |
| auth | 49 | 49 |
| library | 32 core + 14 init + 47 reads = 93 | 93 |
| launch | 56 | 56 |
| hooks | 29 | 29 |
| parsers | 105 | 105 |
| elevation | 349 vectors (and 18 `runElevatedSteps`) | 80 vectors; 11 files |
| install | three replays over the 72-case family: 25 install and update, 32 lifecycle, 18 setup and redist (each line is its own floor; a case can be replayed by more than one) | 72 (MANIFEST count) |
| saves | 61 | 61 |
| presence_playtime | 65 | 65 |
| transcripts | 60 (real through `run_gogdl`: 16) | 60 |
| captures | recorded 2, layouts 1, twins 40 | 2, 1, 40 |
| argv sweep (other families) | 216 | 216 |
| `http_requests` | 237 | 237 |

**Floors, history.** The ten `golden/*/MANIFEST.json` files: `count >= floor` in every one (auth 49/49, elevation 11/11, hooks 29/29, install 72/72, launch 56/56, library 93/93, parsers 105/105, presence_playtime 65/65, runner 33/33, saves 61/61), and `git log` of each file shows its `floor` never decreased. `FILES_FLOOR` in `gogFixtureRedaction.test.ts` is 725 and its history never decreased. No floor was lowered by this plan.

**D-19 / D-20.** 92 deleted no GOG TS file: `git ls-files src/backend/storeManagers/gog` lists 36 (>= 26), `git diff --name-status f5f0a6a79c..HEAD -- src/backend/storeManagers/gog src/backend/save_sync.ts` shows 0 deletions, and `src/backend/save_sync.ts` is tracked. `.planning/REQUIREMENTS-v0.11.md` still reads `| STO-02 | Phase 92 | Pending |`. `.github/workflows/rust-test.yml` carries `-p gamelib-gog -p gamelib-gog-cli` in the multi-crate step.

**API coverage.** `92-coverage-gate.py` OK: 14 builders (floor 14), 19 fixture hosts (floor 19, 8 exempt with reasons), all in `92-COVERAGE.md`.

## Pre-push scan (92 end)

Scratchpad script, read-only: every added line of every commit in `git merge-base origin/main HEAD..HEAD` (after `git fetch origin`) against the home path and the OS user name, JWT shapes, the 8+ digit runs whose sha256 is in a crate `tests/fixtures/leak-hashes.json` (2 files), and `leftoverLiterals` plus the token and session values over literals read in memory from the real `gog_store` (read: yes). Labels and counts only.

pre-push scan (5f0bb238a6..HEAD): commits 154, added lines 206365, hits 2 (home 1, jwt 0, leak-hash 0, literals 1, secrets 0)

**STOP.** The two hits are one commit and one line: `0f9ef7ef53` (`docs(debug): resolve gog-install-state-vs-disk as diagnosed, no code change`, 2026-12-12, one of the 21 non-92 commits) adds one line (line 65 of `.planning/debug/resolved/gog-install-state-vs-disk.md`) that holds the operator's home directory path, which carries the OS user name (rules `home` and `literals:userName+home`). No token, no JWT, no account id, no leak-hash match, and none of 92's 133 commits is hit. For scale, not as an excuse: `origin/main` already holds that home path in 915 tracked files. Pushing needs the operator's decision (reword that one commit, which is a history rewrite the go does not cover, or accept the line); the dispatch go covers fast-forward pushes only and does not override a hit. Nothing was pushed, `phase-92-gog-rust` does not exist on origin, and Task 4 did not run.

**Operator decision (2026-12-13, given to the orchestrator in the session's question dialog):** answer `Accept and push`, verbatim, to "How do you want to handle it?" (options: accept and push / redact in a new commit / rewrite `0f9ef7ef53` / hold). Re-scan over `5f0bb238a6..HEAD` (156 commits after the 92-25 commits) shows the same 2 hits, both `0f9ef7ef53`, 0 in any 92 commit. The hit is accepted as is: no redaction commit, no history rewrite. Push target is the branch the operator named up front, `Branch phase-92-gog-rust` (verbatim), fast-forward only, never main, never forced.

## Validation Audit 2026-12-13

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |

## Per-task map (92 gap closure)

One row per task of 92-27..92-36 (25). `green`: the plan's SUMMARY ends `## Self-Check: PASSED` and its test targets are inside the local run in `## Local proof (92 gap closure)` below; `superseded`: 92-28, closed with no code change because 92.1-16 deleted the oracle test its tasks targeted; `pending`: none; 92-36 ran the push and the three-OS runs and stopped at its four-round cap with one Windows red standing.

| Task | Plan | Wave | Type | Automated command (test target) | Status |
|------|------|------|------|---------------------------------|--------|
| 92-27-T1 | 27 | 1 | tracer | cargo test -p gamelib-gog --test host_paths --test golden_runner | green |
| 92-27-T2 | 27 | 1 | auto | cargo test -p gamelib-gog --lib -- runner:: game::keep_saves:: | green |
| 92-27-T3 | 27 | 1 | auto | cargo test -p gamelib-gog --test activity_registry --test idle_bound --test runner_stub --test golden_runner --test login_stub | green |
| 92-28-T1 | 28 | 1 | tracer | jest library.oracle.test.ts (deleted by 92.1-16, 867a79c73e) | superseded |
| 92-28-T2 | 28 | 1 | auto | jest library.oracle.test.ts (deleted by 92.1-16, 867a79c73e) | superseded |
| 92-29-T1 | 29 | 2 | tracer | cargo test -p gamelib-gog --test golden_auth | green |
| 92-29-T2 | 29 | 2 | auto | cargo test -p gamelib-gog --test golden_library --test golden_library_init --test golden_library_reads | green |
| 92-29-T3 | 29 | 2 | auto | cargo test -p gamelib-gog --test golden_presence_playtime | green |
| 92-30-T1 | 30 | 2 | tracer | cargo test -p gamelib-gog --test golden_launch | green |
| 92-30-T2 | 30 | 2 | auto | cargo test -p gamelib-gog --test golden_hooks | green |
| 92-30-T3 | 30 | 2 | auto | cargo test -p gamelib-gog --test golden_saves --test saves_stub | green |
| 92-31-T1 | 31 | 2 | tracer | cargo test -p gamelib-gog --test golden_install | green |
| 92-31-T2 | 31 | 2 | auto | cargo test -p gamelib-gog --test golden_install --test golden_setup | green |
| 92-31-T3 | 31 | 2 | auto | cargo test -p gamelib-gog --test install_stub --test lifecycle_stub | green |
| 92-32-T1 | 32 | 2 | tracer | cargo test -p gamelib-gog --test launch_stub | green |
| 92-32-T2 | 32 | 2 | auto | cargo test -p gamelib-gog --test shutdown_comet_stub (5 runs) | green |
| 92-32-T3 | 32 | 2 | auto | cargo test -p gamelib-gog --test shutdown_comet_stub --test launch_stub --test shutdown_stub --test shutdown_install_stub --test shutdown_repair_stub | green |
| 92-33-T1 | 33 | 3 | tracer | cargo test -p gamelib-gog --test setup_args --test golden_setup | green |
| 92-33-T2 | 33 | 3 | auto | cargo test -p gamelib-gog --test golden_setup --test golden_install | green |
| 92-34-T1 | 34 | 3 | tracer | cargo test -p gamelib-gog --test playtime_drain --test golden_presence_playtime --test presence_keepalive | green |
| 92-34-T2 | 34 | 3 | auto | cargo test -p gamelib-gog --test playtime_drain --test golden_presence_playtime --test presence_keepalive --test golden_library_init | green |
| 92-35-T1 | 35 | 4 | tracer | the full local proof below, then the verify block of 92-35 Task 1 | green |
| 92-35-T2 | 35 | 4 | auto | 92-35 Task 2 verify block (twelve dispositions, three todos, planning-gates) | green |
| 92-36-T1 | 36 | 5 | tracer | scan, push, dispatch rust-test.yml and test.yml, read the reds | red at the four-round cap on Windows `golden_saves` `path--darwin--symlink`; green on the operator-authorised fifth round (run 49421390161, `66ef8127dc`), see `## CI proof (92 end)` |
| 92-36-T2 | 36 | 5 | auto | the CI proof recorded in 92-VALIDATION.md and 92-HANDOFF.md | recorded: round 5 cleared the Windows red; only the todo-tracked carve-outs and 92.1's clippy ratchet remain |

## Local proof (92 gap closure)

**Run:** "working tree" run, 2026-12-14 and 2026-12-15, on the Mac (darwin, rustc stable for tests, `+1.99.1` for clippy), at head `05b0236bb9980fd0317c4c66e57ca4529a58b4cc` (`docs(92-34)`, branch `main`). 92.1 executes on the same branch, so the tree holds 92.1 commits too; the D-19/D-20 checks of 92-25 (GOG TS present, STO-02 Pending) are properties of the 92 head, are not re-run, and 92.1-16 deletes the TS by design. A red caused by a 92.1 commit is marked `92.1-owned` and not fixed here.
**Dirty paths** (`git status --porcelain -- src src-tauri meta .github` at the start; none of them 92 or 92-35, none staged or reverted by this plan): `src-tauri/crates/gamelib-i18n/src/lib.rs`, `src-tauri/crates/gamelib-steaminstall/src/errors.rs`, `src-tauri/crates/gamelib-steamlib/tests/persist_window.rs`.
**Not run:** `cargo test -p gamelib-proc` (92-32's SUMMARY names no gamelib-proc change).

| Command | Result |
|---|---|
| `cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch --no-fail-fast -- --nocapture`, filtered through `tail -120` (about 3 h wall: the runs queued behind a saturated `syspolicyd` and a concurrent clippy and another session's cargo) | 0 FAILED lines and 0 failed in every `test result` line of the 73 binaries the filter's last 120 lines kept (918 passed); the six `panicked` lines are the guard and panic-answer tests' own expected panics. Doc-tests `gamelib_gog` ran. The head of the log (`tail -120` dropped it) was re-run on its own: `gamelib-gog --lib` 120 passed, `activity_registry` 3, `clear_cache` 6, `credentials_shutdown` 1, `credentials_stub` 14, `golden_argv` 6, all 0 failed; `captures` and `output_transcripts` run from their built binaries: 5 and 4 passed, 0 failed |
| `cargo test --bin gamelib-shell` | 1358 passed, 2 failed, 2 ignored. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (`src/steamlaunch_dispatch.rs:2320`) and `steamsvc_dispatch::tests::a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes` (`src/steamsvc_dispatch.rs:2260`). Neither is 92's (see **Reds not from 92**) |
| `cargo +1.99.1 clippy --workspace --all-targets --message-format=json` then `node ../meta/clippyRatchet.cjs <file> --list` | FAIL, two warnings, both `92.1-owned`: `crates/gamelib-gog/src/game/import.rs:47` `clippy::enum_variant_names` (the third `No...` variant of `Failure` came with `6f1f24dfc5`, 92.1-05) and `crates/gamelib-gog/tests/http_requests.rs:164` `dead_code` (`Site.prefix`, unread since `67d32f1182`, 92.1-16 dropped the TS scans that read it). Both are in `deferred-items.md`. No other warning; at 92 end the ratchet was PASS with 0 warnings |
| `cargo fmt --check -p gamelib-gog -p gamelib-gog-cli` | exit 0 |
| `npx jest src/backend src/common meta` | 17566 passed, 43 skipped, 2 failed (701 suites passed, 2 failed, 4 skipped). `src/backend/process/__tests__/runner.test.ts` (66.1, a grandchild-holds-the-pipes timing test) failed under the cargo load and passes on its own run; `meta/__tests__/genI18nGateScope.test.ts` A-17 is not 92's (see below) |
| `pnpm codecheck` | exit 0 |
| `pnpm lint` | exit 0 |
| `pnpm planning-gates` | 13/13 passed |

**Reds not from 92 (recorded, not fixed; the scope boundary):**

- `meta/__tests__/genI18nGateScope.test.ts` A-17 ANTI-ROT: `meta/i18nForkTouchedFiles.json` lacks `src/frontend/screens/Library/storeLibraryVisibility.ts` (`e08adf714a`, not a 92 commit); the same red as at 92 end. `src/backend/process/__tests__/runner.test.ts` passed when run alone.
- `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` and `steamsvc_dispatch::tests::a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes` (`--bin gamelib-shell`): both were red at 92 end too; the first is todo `2026-12-08-steamlaunch-dispatch-delete-route-test-red-on-linux-ci` and is in `deferred-items.md`; it fails on ubuntu and macos CI and will keep the shell crate red for 92-36. No 92 file is in either.
- The two clippy warnings above (`92.1-owned`).

**Per-family replays, `compared N floor N`** (from the run; N >= floor in every line; the `scaffold compared 4 floor 5` line is the guard's own below-floor self-test, followed by its expected panic):

| family | compared | floor |
|---|---|---|
| runner | 33 (argv) and 33 (replay) | 33 |
| auth | 49 | 49 |
| library | 32 core + 14 init + 47 reads = 93 | 93 |
| launch | 56 | 56 |
| hooks | 29 | 29 |
| parsers | 105 | 105 |
| elevation | 349 vectors (and 18 `runElevatedSteps`) | 80 vectors; 11 files |
| install | three replays over the 72-case family: 25 install and update, 32 lifecycle, 18 setup and redist (each line is its own floor) | 72 (MANIFEST count) |
| saves | 61 | 61 |
| presence_playtime | 65 | 65 |
| transcripts | 60 (real through `run_gogdl`: 16) | 60 |
| captures | recorded 2, layouts 1, twins 40 | 2, 1, 40 |
| argv sweep (other families) | 216 | 216 |
| `http_requests` | 237 | 237 |

**Floor gate against `b0f6d4c663`:** every `const ..FLOOR..: usize` in `crates/gamelib-gog/tests/*.rs` at that commit is >= in the tree (19 constants, none lowered). The ten `golden/*/MANIFEST.json` files hold `count >= floor` at auth 49, elevation 11, hooks 29, install 72, launch 56, library 93, parsers 105, presence_playtime 65, runner 33, saves 61. `FILES_FLOOR` in `gogFixtureRedaction.test.ts` is >= 725.
**Strays:** 0 backslash-named entries in `src-tauri/crates/gamelib-gog` (30 at the 92 head before 92-31).

## Pre-push scan (92 gap closure)

Same scratchpad script and rules as `## Pre-push scan (92 end)`, over every added line of every commit in `origin/phase-92-gog-rust..HEAD` after `git fetch origin` (origin at `d3cd1fecfb`, HEAD `91c28327b9`, a fast-forward: `git merge-base --is-ancestor` holds). Real `gog_store` read: yes. Labels and counts only.

pre-push scan (origin/phase-92-gog-rust..HEAD): commits 11 (92: 11, 92.1: 0, other: 0), added lines 1256, hits 0 (home 0, jwt 0, leak-hash 0, literals 0, secrets 0)

## CI proof (92 end)

branch: phase-92-gog-rust

**Authorisation.** The operator authorised, in the session that dispatched 92-36, a fast-forward push of the gap head to `phase-92-gog-rust` (never main, never forced) and the `workflow_dispatch` runs of `rust-test.yml` and `test.yml` on it. Every push below was a fast-forward of that branch from the pre-push hook's green `prettier --check .`; none used `--no-verify` or `--force`. The scan over each range read hits 0 (`## Pre-push scan (92 gap closure)`; the four later ranges 2, 4, 1 and 2 commits, hits 0 each).

**Pushed head:** `66ef8127dc` after the fifth round (the four rounds ended at `cd56ae59d6`, `a2b3d8cc34` carried the record; origin and local main agree at the end of the run). The range from the first run's head `d3cd1fecfb`: 21 commits, 92: 16, 92.1: 4, other: 1 (`3b4b2822b2`, `docs(92.2)`, which landed on main between two of the pushes and rode along as a fast-forward cannot leave it out). Of the 16: 12 are 92-32 to 92-35 and the scan line, 4 are 92-36's own fix and CI commits.

first run: https://github.com/grayson-mitchell/GameLib/actions/runs/49049417490 and https://github.com/grayson-mitchell/GameLib/actions/runs/49049419964 (b0f6d4c663: about 45 gamelib-gog panics)
second run: https://github.com/grayson-mitchell/GameLib/actions/runs/49218031543 (d3cd1fecfb: macOS `shutdown_comet_stub`, fixed by 92-32; the Windows leg hit the 45-minute job limit and its log was lost)
rust-test final: https://github.com/grayson-mitchell/GameLib/actions/runs/49408884035
test final: https://github.com/grayson-mitchell/GameLib/actions/runs/49408940196

**Round 5 (operator-authorised, one push and one dispatch pair, cap kept).** The Windows red below was a rig artifact and is cleared: run https://github.com/grayson-mitchell/GameLib/actions/runs/49421390161 (rust-test) and https://github.com/grayson-mitchell/GameLib/actions/runs/49421395198 (test), both on `66ef8127dc`. The rig's root is `std::fs::canonicalize(tempdir)`, a verbatim `\\?\` path on Windows; a darwin case joins `$HOME/Library/...` with `/`, and a verbatim path does not read `/` as a separator, so `native_path`'s `exists()` was false, no realpath branch ran, the log stayed empty and the unresolved path was the answer. Production is not touched (a Windows host runs the Windows flavour, which normalises `/`). Fix in `golden_saves.rs`: a Windows host takes the root without the prefix for a case that seeds a link, so the case is compared on Windows (no carve-out, no fixture, floor or assertion change), and a differing result on Windows prints `link-facts`. On the run `golden_saves` is 9 of 9 on Windows and every gamelib-gog and gamelib-gog-cli binary (43 + 2, plus `Doc-tests gamelib_gog`) passes on all three OSes; test.yml is green. Remaining reds on that run: `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (all three OSes), `launcher_settings_declare_the_paradox_launcher` (Windows), and the clippy ratchet on macOS (`import.rs:47`, `tests/http_requests.rs:164`) and Windows (dead_code 7 against 5 plus those and `clear_cache.rs:15`), all todo-tracked or 92.1-owned. The paragraph below is the round 4 state, kept as the record.

**The round 4 rust-test run was not clean.** One 92 red stood on Windows: `golden_saves_replays_every_path_and_sync_case_to_the_floor` and `golden_saves_partition_replays_each_case_once` fail on the one case `path--darwin--symlink` (crates/gamelib-gog/tests/golden_saves.rs). The link is made (`exists=true is_symlink=true`) and `std::fs::canonicalize` resolves it to `<HOME>\real-saves`, yet the replay answers the unresolved `<HOME>/Library/Application Support/Linked Saves` with an empty log (no realpath-failed line), so the production `native_path` took no realpath branch for that path on a Windows host; why is not established. The case is a darwin-flavoured replay on a Windows host (not a production configuration); the replay stops at the first case that differs, so the cases after it in the file order were not compared on Windows. The plan's four fix rounds are spent, so 92-36 stopped: **human required** (a fifth round, a decision to carve the case out on a Windows host, or a read of `save_path.rs::native_path` for a Windows-hosted Mac flavour).

**Fix rounds** (each: scan hits 0, fast-forward push, dispatch of rust-test; the round's run named):

| round | commit | what | run |
|-------|--------|------|-----|
| 1 | `762b7bc14f` | `rust-test.yml`: job limit 45 to 90 and a 60-minute limit on the multi-crate step, so a hung Windows leg fails with its log kept (CI infrastructure, not 92 code; recorded as a Rule 3 deviation) | https://github.com/grayson-mitchell/GameLib/actions/runs/49359099867 (Windows step timed out at 60 minutes; the log showed `launch_stub` comet tests hanging and golden reds) |
| 2 | `276bb24296` | gog goldens normalise `<BIN>\<arch>` as well as `<BIN>/<arch>` (install, saves, presence); a darwin save symlink is seeded on Windows; `launch_stub` launches carry a 60-second answer deadline and a 240-second binary watchdog | https://github.com/grayson-mitchell/GameLib/actions/runs/49378623067 |
| 3 | `fe3b40745c` | the `unreadable` uninstall case (a unix `chmod`) is not replayed on a Windows host; the stub writes why it failed to start | https://github.com/grayson-mitchell/GameLib/actions/runs/49392836798 (named the cause: no stub variables in the game's env) |
| 4 | `cd56ae59d6` | a Windows launch applies no game-settings env (`GOGGame.launch` skips `setupEnvVars` there, parity), so the launch tests give the game's variables through the process env and the stub reads `GAMELIB_GOG_STUB_COMET_*` when run as comet | https://github.com/grayson-mitchell/GameLib/actions/runs/49408884035 (`launch_stub` 7 passed, `shutdown_comet_stub` 1 passed on Windows) |
| 5 | `66ef8127dc` | a Windows host takes the golden root without the verbatim prefix for a case that seeds a link; a differing result on Windows prints `link-facts` (test rig only, production untouched) | https://github.com/grayson-mitchell/GameLib/actions/runs/49421390161 (`golden_saves` 9 of 9 on Windows; every gamelib-gog and gamelib-gog-cli binary green on three OSes) |

The macOS leg of 49378623067 got no runner on attempt 1 and was re-run once by another session; it is not used as evidence (round 3 and 4 have all three legs).

Final head, run 49408884035 (all three legs ran, attempt 1) and test.yml 49408940196:

| workflow | run | leg / step | result vs first run | failing tests | class |
|----------|-----|-----------|---------------------|---------------|-------|
| Rust test | 49408884035 | ubuntu: safety, proc | same (green) | none | n/a |
| Rust test | same | ubuntu: multi-crate test | fixed (green; the first run's ubuntu leg aborted in the shell crate before gamelib-gog) | none | fixed |
| Rust test | same | ubuntu: static codec linkage | same (green) | none | n/a |
| Rust test | same | ubuntu: shell-crate test | same (red, 1339 passed, 1 failed) | `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` | carve-out |
| Rust test | same | ubuntu: clippy ratchet | same (skipped by design) | none | n/a |
| Rust test | same | macos: safety, proc | same (green) | none | n/a |
| Rust test | same | macos: multi-crate test | fixed (green; red on `shutdown_comet_stub` in the second run) | none | fixed |
| Rust test | same | macos: static codec linkage | same (green) | none | n/a |
| Rust test | same | macos: shell-crate test | same (red, 1359 passed, 1 failed) | `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` | carve-out |
| Rust test | same | macos: clippy ratchet | red (2 warnings, no ceiling): `import.rs:47` `clippy::enum_variant_names`, `tests/http_requests.rs:164` `dead_code` | none | 92.1-owned |
| Rust test | same | windows: safety, proc | same (green) | none | n/a |
| Rust test | same | windows: multi-crate test | red, 43 gamelib-gog and 2 gamelib-gog-cli test binaries ran | `golden_saves` `path--darwin--symlink` (2 tests), `direct::tests::launcher_settings_declare_the_paradox_launcher` | 92 red stands; carve-out |
| Rust test | same | windows: static codec linkage | skipped behind the red multi-crate step (carried since the baseline) | none | same |
| Rust test | same | windows: shell-crate test | same (red, 1299 passed, 1 failed) | `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` | carve-out |
| Rust test | same | windows: clippy ratchet | red: `import.rs:47` enum_variant_names, `tests/clear_cache.rs:15` unused_imports (and `:26` dead_code), `tests/http_requests.rs:164` dead_code (7 found, ceiling 5) | none | 92.1-owned |
| Test | https://github.com/grayson-mitchell/GameLib/actions/runs/49408940196 | ci (ubuntu) | fixed (green; the GOG oracle jest is deleted by 92.1-16) | none | fixed |

**Per leg**, `Doc-tests gamelib_gog` seen on all three legs; gamelib-gog binaries 43 and gamelib-gog-cli binaries 2 on each, counted from the `Running` lines of the multi-crate step. On ubuntu and macOS every one passed. On Windows every one passed except `golden_saves`.

**Ceiling change:** none. The win32 clippy overshoot (dead_code 7 against 5, unused_imports 1, enum_variant_names 1) is in files last changed by 92.1 commits (`32894327a2` 92.1-02, `67d32f1182` 92.1-16, `6f1f24dfc5` 92.1-05): handed to 92.1-18, not ceilinged here.

**Carve-outs (red before any 92 code):** `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` on all three OSes (todo `2026-12-08-steamlaunch-dispatch-delete-route-test-red-on-linux-ci`); `direct::tests::launcher_settings_declare_the_paradox_launcher` on Windows (todo `2026-12-08-steamlaunch-paradox-launcher-test-red-on-windows-ci`).

**Windows-only findings the first Windows run of 92's code surfaced** (all fixed above, recorded for 92.1): a Windows launch applies no game-settings env, so a test cannot hand a game stub its case that way; `std::fs::canonicalize` and `symlink_dir` work on the runner; the Windows `Game` spawn falls back to a plain spawn inside the runner's job (`breakaway refused`), which the tests tolerate.

