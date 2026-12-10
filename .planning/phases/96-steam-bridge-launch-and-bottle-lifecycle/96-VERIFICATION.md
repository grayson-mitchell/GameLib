---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
verified: 2026-12-10T00:00:00Z
status: passed
score: 4/4 must-haves verified
covered_files:
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-01-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-01-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-02-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-02-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-03-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-03-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-04-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-04-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-05-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-05-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-06-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-06-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-07-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-07-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-08-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-08-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-09-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-09-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-10-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-10-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-11-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-11-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-12-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-12-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-13-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-13-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-14-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-14-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-15-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-15-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-16-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-16-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-17-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-17-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-18-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-18-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-19-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-19-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-20-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-20-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-21-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-21-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-22-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-22-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-23-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-23-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-24-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-24-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-25-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-25-SUMMARY.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-26-PLAN.md
  - .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-26-SUMMARY.md
  - src-tauri/crates/gamelib-steambridge/src/helper/lines.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/other_session.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/ready.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/registry.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/spawn.rs
  - src-tauri/crates/gamelib-steambridge/src/prod.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src/backend/sidecar/bootstrap.ts
  - src/backend/storeManagers/steam/session/bridgeShims.ts
covered_digest: "v4:sha256:b72498a7c58a81ebe864d3401d73baba4d7af5fe22a8a78ec384f5e233a0e057"
behavior_unverified: 0
overrides_applied: 0
---

# Phase 96: Steam bridge launch and bottle lifecycle Verification Report

**Phase Goal:** The bridge's native helper runs in Rust, and the launch and bottle flows have goldens recorded from the real TS (first of five sub-phases; launching a bridged game and managing its bottle run in Rust by the end of 96.4).
**Verified:** 2026-12-10
**Status:** passed
**Re-verification:** No, initial verification

**Requirement traceability:** `.planning/REQUIREMENTS.md` does not exist in this worktree (requirements_path is null). STM-04 is therefore traced against the PLAN frontmatter and ROADMAP.md's phase 96 entry only. All 26 PLAN files declare `requirements: [STM-04]`, ROADMAP lists STM-04 for phase 96, and no other requirement ID is claimed, so there are no orphans to find from ROADMAP. Whether REQUIREMENTS.md marks STM-04 satisfied could not be checked.

## Goal Achievement

### Observable Truths (ROADMAP success criteria, the contract)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | The per-appId native helper (spawn, LISTEN/READY readiness, other-session guard and Play-here, one-helper-per-appId registry) runs in Rust as a `gamelib-proc` Helper spawn holding a shutdown Registrant, with LISTEN/READY byte-exact with `bridge_helper.c` | VERIFIED | `gamelib-steambridge/src/helper/{spawn,ready,registry,other_session,lines,probe,ops}.rs` (5,335 lines) exist and are substantive. `prod.rs` `ProcHelperSpawner` builds a `ProcSpec` and runs it through `SpecProcRunner.run_streamed`, which is the `SpawnClass::Helper` runner (`gamelib-proc/src/spec.rs`), and holds `shutdown.register(HELPER_REGISTRANT)` until `on_exit` has run. `steambridge_dispatch.rs:652` wires it with `global()` shutdown. The regexes in `lines.rs` (`LISTEN 127.0.0.1:<port> appid=<id>`, `READY {2}init=...`) match the emitters at `bridge_helper.c:3407/3427` (`logts("LISTEN", ...)`, `logts_f("READY", "init=%s appid=%s")`). Run here: `helper_real` (the real compiled Mach-O helper at `public/bin/arm64/darwin`, ran, not skipped) 1 passed; `shutdown_helper` 1 passed; goldens 5+7+8+7 and `helper_probe_loopback` 11 passed. 96-21 touched `bridge_helper.c` comments only. |
| 2 | Each helper line is relayed as `bridge helper [<appId>]: <line>`, so `pnpm bridge-census` still attributes and verifies titles | VERIFIED (relay contract); live title verification deferred by design | `lines.rs:193-205` `relay_line` formats the prefix (stdout INFO, stderr WARN); `spawn.rs` exit line `bridge helper [<appId>] exited ...` kept. `helper_log_contract` 7 passed (prefix kept, no secret in any line). Verified-titles-still-verified needs real Steam and CrossOver and is VALIDATION.md's Manual-Only row (D-08, end of 96.4). |
| 3 | The quit dialog's `isBridgeHosting` answer comes from Rust | VERIFIED | `bootstrap.ts:1727` `isBridgeHosting` calls `steambridgeHelperHosting(requireHost(state))`, narrowed by `parseHelperHostingReply` (fails closed: only `{ hosting: false }` is false). `steambridge_helper_hosting` is in `ipc_contract.rs`, `rust_dispatch.rs:201`, and answered by `steambridge_dispatch.rs:816` over `ops.rs` `has_live()`. `cargo test --bin gamelib-shell steambridge` 47 passed; jest quitHandler, quitTeardownWiring, tauriShellSource passed; `pnpm check:ipc-contract` up to date. |
| 4 | The helper TypeScript is deleted or reduced to thin `rustInvoke` shims tagged with a later sub-phase | VERIFIED | `helperProcess.ts`, `helperSpawn.ts`, `helperRegistry.ts`, `protocol.ts` are gone from `src/backend/storeManagers/steam/bridge/`. The only remaining references are comments (`bridgeConfig.ts:4`, a retired-oracle header). Callers (`gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`, `bridgeLaunchNotices.ts`, `steamFlowRegistration.ts`) go through `bridgeShims.ts`, each one `requestRustInvoke(RUST_STEAMBRIDGE_*)`. `steamLaunchShimSchedule`, `steamLaunchPortComplete` and `steamBridgeInstallPortComplete` passed (106 rows re-dated to 96.4). |

**Goal clause "goldens recorded from the real TS":** VERIFIED. `tests/fixtures/golden/` holds `helper_protocol` (20 files), `helper_spawn` (37), `helper_ready` (29), `other_session` (38), `bottle_lifecycle` (61), `launch_flow` (57), `session_monitor` (46), each with a `MANIFEST.json` floor. They are recorder output (case, seed, steps, result). The TS recorders and oracle suites for bottle_lifecycle, launch_flow and session_monitor pass (9 suites, 750 tests, run here); `gate_tags` 13 and `golden_coverage` 7 passed. The helper_spawn oracle is retired after the TS deletion (its header says so).

**Score:** 4/4 truths verified (0 behavior-unverified)

### Behavior-dependent truths
The cancellation, ordering and cleanup invariants (quit drains the Registrant inside the 5 s budget; a stop overtaking an ensure spawns and registers nothing, WR-03) are exercised by named tests: `shutdown_helper` (own-binary harness), `spawn.rs::a_spawn_under_a_stamp_a_stop_has_overtaken_spawns_and_registers_nothing`, and the golden_helper_ready cases. No PRESENT_BEHAVIOR_UNVERIFIED truth.

### Required Artifacts / Key Links

| From | To | Status |
|------|----|--------|
| `gameBridgeLaunch.ts` | `steambridgeOtherSession` / `steambridgeHelperEnsure` -> `steambridge_*` channels -> `steambridge_dispatch.rs` -> `helper::ops` | WIRED |
| `gameBridgeWineLaunch.ts`, `bridgeLaunchNotices.ts` | `steambridgeHelperStop` | WIRED |
| `steamFlowRegistration.ts` | `steambridgePlayHere` | WIRED |
| `bootstrap.ts` quit handler | `steambridgeHelperHosting` | WIRED |
| `steambridge_dispatch.rs` `helper_ctx_over` | `ProcHelperSpawner` + `SystemHelperClock` on `shutdown::global()` | WIRED |
| IPC contract (Rust enum, TS schema snapshot) | `pnpm check:ipc-contract` | in lockstep |

### Behavioral Spot-Checks and Probes
Run here, output filtered to result lines. All passed.

| Check | Result |
|-------|--------|
| `cargo test -p gamelib-steambridge` over golden_helper_protocol/spawn/ready, golden_other_session, helper_probe_loopback, helper_real, helper_log_contract, shutdown_helper, gate_tags, golden_coverage | 5+7+8+7+11+1+7+1+13+7 passed, 0 failed |
| `cargo test --bin gamelib-shell steambridge` | 47 passed |
| `pnpm exec jest` over quit, schedule, port-complete and three oracle suites | 9 suites, 750 tests passed |
| `pnpm check:ipc-contract`, `pnpm planning-gates` | up to date, 12/12 |
| Orchestrator-reported: full jest 1134/1134 suites (24,709 tests), `cargo test -p gamelib-steambridge -p gamelib-proc -p gamelib-core` 777 | not re-run by the verifier |

Probes (Step 7c): the phase declares no `probe-*.sh`; not applicable.

### Anti-Patterns
No `TBD`/`FIXME`/`XXX`, `todo!()` or `unimplemented!()` in the helper module, dispatch, shims, replies or oracle rig. Review: WR-01..04 fixed (disposition file); IN-01..IN-08 remain `open` as info items. Of these, IN-03 (pinned dylib path logged, against the spawn module's stated delta) and IN-04 (non-numeric appId in some log lines) are the ones worth a later look; 96-SECURITY.md closes 63/63 threats with 0 open at or above `high` and lists them as non-blocking. Deferred items are all dispositioned: the one host-dependent shell test (`steamlaunch_dispatch_delete_route_...`, Linux-only path) and 12 pre-existing `gamelib-shell` clippy errors in untouched files each have a filed todo, and neither touches a must-have.

### Requirements Coverage

| Requirement | Source Plans | Status | Evidence |
|-------------|--------------|--------|----------|
| STM-04 | 96-01..96-26 | SATISFIED for sub-phase 96's scope | Truths 1 to 4 above. The full STM-04 outcome (launch and bottle management in Rust) is 96.4's. REQUIREMENTS.md absent, so traced against ROADMAP only. |

### Human Verification (non-gating, recommended at the 96.4 live gate)
No must-have depends on live behaviour, so none gates this verdict. Two review fixes are worth a check in the real app when the live gate runs (D-08):
1. **WR-01:** make a helper ensure fail on a real bridged title (kill the helper mid-wait, or launch with Mac Steam signed out), then launch again. Expected: the session is not poisoned, no bottled-Steam fallback is offered, the next launch retries the native helper.
2. **WR-03:** start a bridged launch, then quit or Stop during the readiness or Steam wait. Expected: no full-AppID helper spawns after the stop, no "playing" claim appears, exit lands inside 5 s with no helper left.
3. **Live gate:** `pnpm bridge-census`, then relaunch each verified title.

### Gaps Summary
None. Phase 96's four ROADMAP success criteria hold in the code, and the recorded-golden clause is backed by committed fixtures plus passing TS oracle and Rust replay suites.

---

_Verified: 2026-12-10_
_Verifier: Claude (gsd-verifier)_
