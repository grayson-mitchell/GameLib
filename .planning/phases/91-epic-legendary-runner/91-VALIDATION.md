---
phase: "91"
slug: "epic-legendary-runner"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-11-29"
---

# Phase 91 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Seeded from 91-RESEARCH.md § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Jest (TS) and `cargo test` per crate |
| **Config file** | existing `jest.config.*`; `src-tauri/crates/gamelib-legendary/Cargo.toml` (Wave 0) |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-legendary` plus the scoped `pnpm exec jest --runTestsByPath <paths>` the task touched |
| **Full suite command** | the explicit `-p` list in `rust-test.yml`, `pnpm test:ci`, `pnpm check:ipc-contract`, `pnpm find-deadcode`, `pnpm planning-gates` |
| **Estimated runtime** | ~120 seconds quick; full suite CI-bound |

---

## Sampling Rate

- **After every task commit:** the crate's quick command plus any scoped jest file the task touched
- **After every plan wave:** `cargo test -p gamelib-legendary -p gamelib-launch`, `pnpm check:ipc-contract`, the schedule tests (`storeMirrorSchedule`, `engineWineShimSchedule`, `legendaryShimSchedule`)
- **Before `/gsd-verify-work`:** full CI matrix green on three OSes, then the signed-build UAT (`91-HUMAN-UAT.md`, D-08)
- **Max feedback latency:** 180 seconds

---

## Per-Task Verification Map

Filled in by the planner per task; requirement-level map from research:

| Req / SC | Behavior | Test Type | Automated Command | File Exists |
|----------|----------|-----------|-------------------|-------------|
| SC3 / P1-P2 | progress and size parsers over real transcripts | unit + golden | `cargo test -p gamelib-legendary --test golden_progress` | ❌ W0 |
| SC3 / P3-P7 | info/status JSON, markers, version, auth failure, launch-failure classification | unit + golden | `cargo test -p gamelib-legendary parse::` | ❌ W0 |
| SC3 / P8-P10 | EOS info, import errors, MemoryError | unit | `cargo test -p gamelib-legendary parse::eos` | ❌ W0 |
| SC3 / D-03 | no capture-machine identifier in any committed fixture; file-count floor | jest | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts` | ❌ W0 |
| SC1 | install/update/repair/move/import/uninstall argv, env, log, stream | golden (TS-recorded, D-13) | `cargo test -p gamelib-legendary --test golden_games` | ❌ W0 |
| SC1 | sign-in, library mapping, refresh order | golden | `cargo test -p gamelib-legendary --test golden_library` | ❌ W0 |
| SC1 / D-10 | sign-out call sequence | golden | `cargo test -p gamelib-legendary --test golden_logout` | ❌ W0 |
| SC2 / D-06 | EOS argv per OS, launch argv/env with overlay | golden | `cargo test -p gamelib-legendary --test golden_eos` | ❌ W0 |
| SC2 | legendary launch argv/env/log/stream | golden | `cargo test -p gamelib-legendary --test golden_launch` | ❌ W0 |
| folded todo | `major_outage` rule and delta | golden delta | `cargo test -p gamelib-launch --test golden_runner epic_status` | ✅ |
| D-12 | shims exist with `deletedBy`, stall-watchdog events fire | jest | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryShimSchedule.test.ts` | ❌ W0 |
| SC4 | TS and registrations deleted, exemptions kept | jest | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryPortComplete.test.ts` | ❌ W0 |
| Convention 4 | spawn via `gamelib-proc`, Registrant held | cargo | `cargo test -p gamelib-proc` | ✅ |
| Windows | legendary rows in quoting table | cargo (windows CI) | `cargo test -p gamelib-launch --features harness --test windows_quoting` | add rows |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] `91-HUMAN-UAT.md` written before coding (UAT item shape)
- [ ] `gamelib-legendary` crate skeleton, `Cargo.lock` names in `cargoFeatures.test.ts`, `-p` entry in `rust-test.yml`
- [ ] TS oracle harness for legendary goldens, isolated with `createFakeHomeProfile()`, with census-floor vacuous-pass guards
- [ ] Capture tooling: scratch-config copier (0700), `LEGENDARY_CONFIG_PATH`, `LANG`, redaction script, `legendaryFixtureRedaction.test.ts`
- [ ] Legendary rows in `golden/runner/cases.json` and `windows_quoting.rs`

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Upgrade survival, install → launch → uninstall, update, sign-out, EOS lifecycle on a signed build | STO-01 | needs a signed 91 build over 88.3 and a real Epic account | `91-HUMAN-UAT.md` (D-08) |
| Signed-in transcript capture (D-01/D-02/D-04) | STO-01 SC3 | operator's config, title choice, network-off step | blocking-human checkpoints in the capture plan |
| Windows uninstaller GUI, real Win/Linux output | STO-01 | not runnable on macOS | synthetic, labelled; checked in Phase 99 |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 180s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
