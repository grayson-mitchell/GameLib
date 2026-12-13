---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
verified: 2026-12-13T00:00:00Z
status: gaps_found
score: 3/4 must-haves verified
covered_files:
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-01-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-01-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-02-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-02-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-03-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-03-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-04-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-04-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-05-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-05-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-06-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-06-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-07-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-07-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-08-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-08-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-09-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-09-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-10-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-10-SUMMARY.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-11-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-11-SUMMARY.md
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
  - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/verdict.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
covered_digest: "v4:sha256:d12ee3e0b83cc4d49c4cce37b9e919b3e7d42ae70202dddd498f01b691d7f6a6"
behavior_unverified: 0
overrides_applied: 0
gaps:
  - truth: "The phase stays dark: nothing built in 97 changes a live Play before the 97.3 cutover (D-13)"
    status: failed
    reason: "97-05 added LaunchInput::within_paths to the LIVE steambridge_launch op and wired the shell's session context with a real app_folder (steambridge_dispatch.rs session_ctx). The op now answers steambridge_launch:bad-args for any non-empty settings.winePrefix that is not the game's own GameLibSteamBridge-<appId> bottle dir. The live TS head sends the stock bridge settings, which carry the GLOBAL winePrefix (bridgeBottle.ts stockBridgeBottleSettings = {...config.getSettings(), wineCrossoverBottle, wineVersion}; bridgeKnownFixes.ts:303 comments 'the bridge settings carry the GLOBAL winePrefix'; only the DRM-runner arm, bridgeBottle.ts:299, replaces it with the bottle dir). bridgeLaunchOp.ts passes settings as is. No test builds settings from a stored global winePrefix, so nothing in the suite sees it."
    artifacts:
      - path: "src-tauri/crates/gamelib-steambridge/src/session/launch.rs"
        issue: "within_paths (lines 294-304): prefix_ok = prefix.is_empty() || prefix == bottle_dir(home, GameLibSteamBridge-<appId>); a stored global winePrefix fails it"
      - path: "src-tauri/crates/gamelib-steambridge/src/session/ops.rs"
        issue: "launch_op (line 109) refuses with bad-args before any session begins"
      - path: "src-tauri/crates/gamelib-steambridge/src/head/settings.rs"
        issue: "stock_settings keeps the global winePrefix too, so the Rust head would trip the same check at 97.3 (and head/prod.rs ProdHeadOps::launch skips the check, WR-01)"
    missing:
      - "Decide the prefix at the source (both stock-settings builders set winePrefix to the game's own bottle dir) or apply the prefix check only where the prefix is used (non-CrossOver arms); the CX_BOTTLE arms ignore winePrefix"
      - "A launch-op test whose settings carry a non-empty global winePrefix (the shape the TS head really sends), plus the same check in head/prod.rs ProdHeadOps::launch (WR-01)"
      - "Live confirmation on macOS of a normal (non-DRM) CrossOver bridged Play with a stored global winePrefix"
deferred: []
---

# Phase 97: Steam bridge DRM mode, overlay and known fixes - Verification Report

**Phase Goal:** The bridge launch head, the route verdict and per-game known fixes run in Rust, built dark behind goldens (first of four sub-phases; DRM mode, the overlay and per-game fixes for bridged games run in Rust by the end of 97.3).
**Verified:** 2026-12-13
**Status:** gaps_found
**Re-verification:** No, initial verification

## Goal Achievement

The Rust code the phase set out to build exists, is substantive, and matches its goldens. The "built dark" half of the goal is broken by one change (CR-01): the new D-11 prefix check runs in the live launch op and refuses what the live TypeScript head sends.

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: the four verdict writers with no Rust twin and the D-10/D-12 route and direct-launch changes run in Rust, each changed case a documented delta, and a user-forced bridge carries no stale `knownBadReason` (D-10(b)) | VERIFIED | `verdict.rs` (1077 lines) has `write_scan_verdict`, `write_drm_verdict`, `write_mode_verdict`, `clear_scan_verdict`, `set_user_route` and friends. `route.rs` `resolve_bridge_route` drops `known_bad_reason` when `user_route == Bridge` (lines ~507-516). `tests/fixtures/golden/route/deltas.json` documents each changed case (D-12 rows 2 and 5, D-16, D-10(c), u32 overflow). `direct.rs` has `bridge_direct_launch_verdict`. Targeted runs green: `golden_verdict` 13, `golden_route` and `golden_direct_bridge_verdict`, `golden_direct_launch`, `golden_install_route`, `bottled_no_widening` all pass. |
| 2 | SC2: bridge known fixes (shim cfg lines, DLL overrides, GameMaker probe, launch args and exe override, per-game env and settings) apply per game in Rust, matching goldens, proven on a title that ships a bundled fix | VERIFIED | `head/known_fixes.rs` (1113 lines). `tests/fixtures/golden/known_fixes/` carries `bundled-284100-registry-and-gstreamer-overlay`, `bundled-3205720-graphics-backend`, `bundled-hoard-shim-feature-line`, `bundled-mining-mechs-graphics-backend`, the GameMaker, DLL-override, launch-args, exe-override (escaping and missing-file) and run-in-prefix cases. `golden_known_fixes` passes (8 tests). |
| 3 | SC3: a Rust launch head assembles the launch op's inputs for the TCP, no-steam-api, withheld and without-Steam arms, wine log confined (D-11); the update gate stays a TS pre-step and its rows are re-dated to 93 (D-14) | VERIFIED (head code); see truth 4 for the confinement's live effect | `head/run.rs` (1228 lines) handles `no-steam-api`, `withheld`, `without_steam` and the TCP arm (lines ~672, 913, 1008-1134), with `head/input.rs` building the op input and `head/wine_log.rs` building confined, `O_NOFOLLOW` logs. `golden_launch_head` (9), `golden_notices` (9), `head_engine` (34), `head_log_hygiene`, `shutdown_head` pass. `steamLaunchShimSchedule.test.ts:352` carries `deletedBy: 93` for the update-gate rows; the five schedule and port-complete jest suites pass (557 tests). The confinement helpers are sound (the review found `is_confined_wine_log`, `contained_in_install_root` and `BoundedWineLog::open` solid). |
| 4 | D-13 (CONTEXT, restated in `head/mod.rs`): the head is built dark and nothing it adds changes a live Play before 97.3 | FAILED | CR-01 confirmed from code, see Gaps. |

**Score:** 3/4 truths verified (0 present, behavior-unverified)

### Dark check

A grep over `src-tauri/src` and `src-tauri/crates` outside the head's own module and tests finds no caller of `head::run`, `ProdHeadOps` or `bridge_direct_launch_verdict`. The head is dark. Two things from the phase are live: `route.rs` (the D-12 and D-16 answers are intended, documented live changes under SC1) and `launch_op`'s new `within_paths` (not intended, CR-01).

### CR-01 confirmation (live regression)

Followed end to end:

1. `steambridge_dispatch.rs` `session_ctx(app, home, app_folder)` now fills `ctx.app_folder` via `.with_app_folder(...)`, so the check runs in the shell's real launch op.
2. `session/ops.rs:109`: `if !input.within_paths(&ctx.user_home, &ctx.app_folder) { return Err("steambridge_launch:bad-args") }`.
3. `session/launch.rs:299-303`: `prefix_ok = prefix.is_empty() || Path::new(prefix) == bottle_dir(home, GameLibSteamBridge-<appId>)`.
4. The TS TCP arm: `gameBridgeWineLaunch.ts` runs `applySteamBridgeKnownFixes` then `applyBridgeBottleDllOverrides` over `bridgeBottleSettingsIn` (from `getBridgeBottleSettings`, stock path `{...config.getSettings(), wineCrossoverBottle, wineVersion}`), and hands `launchSettings` to `buildBridgeLaunchOpInput` unchanged (`settings: parts.settings`). Nothing on the TCP arm resets `winePrefix`. `bridgeKnownFixes.ts:303` says in a comment that the bridge settings carry the global winePrefix.
5. `GameSettingsView.wine_prefix` is `#[serde(default)] String`, so an absent prefix is empty and passes. A stored one is refused.

One correction to the review's reasoning: `config.ts` composes `{...factoryDefaults, ...defaultSettings, winePrefix}` where `winePrefix = defaultSettings.winePrefix?.replace('~', home)`. A profile whose `config.json` has no stored `defaultSettings.winePrefix` therefore gets `undefined` (dropped on the wire) rather than the factory `sharedWinePrefix`, and passes. The regression bites whenever a global `winePrefix` is stored, which is the normal state once any global settings are saved. The scale for real profiles is not measured here, so it needs the live check. The code path itself is confirmed. This is a gap against D-13 and against "built dark", and a normal bridged Play (not only DRM) is affected on macOS.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `gamelib-steambridge/src/head/{run,engine,input,known_fixes,notices,ports,prod,settings,wine_log,connectivity}.rs` | The Rust head | VERIFIED | All present and substantive (38 to 1531 lines each); `head/mod.rs` declares them; no live caller (dark). |
| `gamelib-steambridge/src/verdict.rs` | Four missing verdict writers | VERIFIED | Writers present and golden-tested. |
| `gamelib-steamlaunch/src/{route,direct}.rs` | D-10/D-12/D-16 route and the direct-launch bridge arm | VERIFIED | `route.rs` logic matches the documented deltas; `direct.rs` bridge arm tested. |
| `tests/golden_*.rs`, `head_engine`, `head_log_hygiene`, `shutdown_head`, `bottled_no_widening` | Goldens and contract tests | VERIFIED | Targeted runs green. |
| `src-tauri/src/steambridge_dispatch.rs` | Shell fills the session context's app_folder | WIRED, causes CR-01 | Wires the live prefix check. |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| TS `bridgeLaunchOp.ts` payload | `launch_op` | `steambridge_launch` | BROKEN for stored winePrefix | Refused at `within_paths` (CR-01). |
| `head::run` | `session::launch::launch` | `ProdHeadOps::launch` | PARTIAL | Works, but skips `within_paths` (WR-01); dark. |
| shell | head | any | NOT_WIRED by design | Cutover is 97.3. |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| steambridge goldens and head tests | `cargo test -p gamelib-steambridge --test golden_verdict --test golden_known_fixes --test golden_launch_head --test golden_notices --test head_engine --test head_log_hygiene --test shutdown_head --test gate_tags` | all `test result: ok` | PASS |
| steamlaunch goldens | `cargo test -p gamelib-steamlaunch --test golden_route --test golden_direct_bridge_verdict --test golden_direct_launch --test golden_install_route --test bottled_no_widening --test gate_tags` | all `test result: ok` | PASS |
| Schedule and port-complete gates | `npx jest` over the five suites | 5 suites, 557 tests pass | PASS |
| Live regression CR-01 | none runnable without a macOS profile; code path traced | n/a | Code-confirmed |

The orchestrator's full runs (1123 jest suites, the cargo battery, `steambridge_dispatch` 82, Nyquist 28/28, security 27 threats 0 open) are not re-run here. None of them covers CR-01: the prefix tests use `""`, the bottle's own folder and hostile values, never a stored global prefix.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| STM-05 | 97-01 to 97-11 (ROADMAP Requirements field; spans 97 to 97.3) | DRM mode, the Shift+Tab overlay and bridge known fixes run in Rust; Grim Dawn, Raft and Ranch Simulator stay bridge-verified | PARTIAL (97's share delivered in code; one live regression open) | 97's share is the dark head, the route verdict and known fixes (SC1 to SC3), all built and golden-proven. DRM mode is 97.1, the overlay 97.2, the live gate 97.3. Leave `Pending` in `REQUIREMENTS-v0.11.md` (line 90); do not mark complete. No orphaned requirement IDs: STM-05 is the only ID mapped to Phase 97. |

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `session/launch.rs` / `session/ops.rs` | 294-304 / 109 | Live check refuses what both heads legitimately produce | BLOCKER | CR-01 |
| `head/prod.rs` | 983-996 | In-process launch skips `within_paths` | WARNING | WR-01; dark |
| `head/prod.rs` | 292-319 | `read_interfaces` ignores `IFF_UP`/`IFF_RUNNING` | WARNING | WR-02; dark, lands at 97.3 |
| `head/prod.rs` | 370-377 | `on_fresh_offline` writes the shared online flag with no re-probe | WARNING | WR-03; dark |
| `head/run.rs` | 300-302 | Running flag cleared after the slot is released | WARNING | WR-04; dark, small race |
| `gamelib-steamlaunch/src/direct.rs` | `bridge_direct_launch_verdict` | `catch_unwind` hides a probe panic as `Applies/Unknown` | WARNING | WR-05; the function has no live caller |
| `head/prod.rs` | 1054-1103 | `HeadNoticeHost` ack table unbounded until 97.3 owns the timer | INFO | IN-01; already a 97.3 carry-forward |
| head modules | various | `is_steam_app_id` copied six times | INFO | IN-02 |
| `head/notices.rs` | 579-594 | Dead `format_direct_launch_started_line` carrying a path | INFO | IN-03 |

The debt-marker scan (TBD, FIXME, XXX) was not re-run here; the review and security audits report none open.

### Review findings, judged against 97's goal

- CR-01: blocks the goal (breaks "dark"). Gap.
- WR-01: dark today, but must be fixed together with CR-01 (fixing CR-01 at the source makes the head's own stock settings pass; add the check to `ProdHeadOps::launch` in the same change). Not a separate blocker for 97, but belongs in the CR-01 closure plan.
- WR-02, WR-03, WR-04, WR-05, IN-01 to IN-03: on the dark path; none blocks 97's goal. WR-02 and WR-03 change observable behavior at 97.3 and should be fixed or carried into the 97.3 plan by name. WR-05 should be fixed before `bridge_direct_launch_verdict` gains a caller.

### Known and deferred by design (not gaps for 97)

G25 three-state connectivity feed; `ProdSettingsSource` reading `defaultSettings` rather than the merged `getSettings()`; `HeadNoticeHost` ack timer and empty `protectedNames`; head engine log lines formatting port error text; 11 gated plus 4 deferred `deletedBy` rows (97-11 re-dated 17 rows to 97.3 and left 15 at 97 by name). All are filed as todos and carried in the 97.3 section of ROADMAP.md. Flaky: `golden_launch_flow` `deadline-fires-before-first-match`.

### Open question for the user (not a gap)

The golden `direct_bridge_verdict--ceg-markers-steam-drm` fixture is appended ASCII, not a real RT_RCDATA CEG resource, so the real Rust scanner answers clean on it; a todo is filed. Whether to re-record it is the user's decision; until then that case does not prove the CEG scan against a real resource.

### Gaps Summary

One gap, one root cause. 97-05 put a path-confinement check (D-11) into the live launch op. It treats a non-empty `winePrefix` as hostile unless it equals the game's own bottle dir, but the live TypeScript head (and the Rust head's `stock_settings`) legitimately send the global `winePrefix` on the TCP arm. A normal bridged Play on macOS with a stored global prefix is refused with `steambridge_launch:bad-args`. That breaks D-13 ("dark, no live change") and is a user-visible regression from this phase. Everything else the phase promised is built, wired within the dark module, and held by passing goldens. Close the gap with a short plan (fix at the source in `head/settings.rs` and the TS stock settings, or narrow the check to where the prefix is used, add a test with a stored global prefix, add the check to `ProdHeadOps::launch`, then confirm on macOS), and carry WR-02 and WR-03 into the 97.3 plan. STM-05 stays Pending until 97.3.

---

_Verified: 2026-12-13_
_Verifier: Claude (gsd-verifier)_
