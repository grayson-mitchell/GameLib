---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
verified: 2026-12-13T12:00:00Z
status: passed
score: 4/4 must-haves verified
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
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-12-PLAN.md
  - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-12-SUMMARY.md
  - src-tauri/crates/gamelib-steambridge/src/head/input.rs
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/head/settings.rs
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
  - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/verdict.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/src/steambridge_dispatch.rs
covered_digest: "v4:sha256:d0ea90dcec6d368c9ea5897d3f5fac50ae370fa5e738f2618606afd26d2de9e9"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: gaps_found
  previous_score: 3/4
  gaps_closed:
    - "The phase stays dark: nothing built in 97 changes a live Play before the 97.3 cutover (D-13) - CR-01 live winePrefix refusal"
  gaps_remaining: []
  regressions: []
advisory:
  - finding: "WR-06: ProdHeadOps::launch swallows the confinement refusal word with no log (head/prod.rs ~983-994); dark path"
    category: other
    reason: "Round-2 review warning, open in the ledger; matters when the head goes live at 97.3. It is not named in ROADMAP Phase 97.3's carried-forward list (only WR-02 and WR-03 are)"
    evidence_status: "review finding, not a failing test"
  - finding: "IN-04 (op and head hand-roll decode then within_paths) and IN-05 (head confinement reads SessionCtx user_home/app_folder with nothing checking they were filled)"
    category: other
    reason: "Round-2 review info items, open in the ledger; latent drift risks on the dark path"
    evidence_status: "review finding, not a failing test"
---

# Phase 97: Steam bridge DRM mode, overlay and known fixes - Verification Report (re-verification)

**Phase Goal:** The bridge launch head, the route verdict and per-game known fixes run in Rust, built dark behind goldens (first of four sub-phases; DRM mode, the overlay and per-game fixes for bridged games run in Rust by the end of 97.3).
**Verified:** 2026-12-13
**Status:** passed
**Re-verification:** Yes, after gap closure plan 97-12 (the previous report, `gaps_found` with the single gap CR-01, is at commit 118acb1fba)

## Goal Achievement

The one gap from the first report (CR-01, the live `steambridge_launch` op refusing the stored global `winePrefix` the TypeScript head sends on the CrossOver arm) is closed in code, by tests that hit the exact shape, and by a live macOS Play on a profile that really stores a global prefix. The three truths that passed before were regression-checked and still pass.

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: the four verdict writers with no Rust twin and the D-10/D-12 route and direct-launch changes run in Rust, each changed case a documented delta | VERIFIED (regression check) | 97-12 touched none of `verdict.rs`, `route.rs`, `direct.rs` (`git diff 29570f7e9f..HEAD --name-only` lists only the six 97-12 code files plus planning docs). `cargo test -p gamelib-steamlaunch`: 225 passed, 0 failed. |
| 2 | SC2: bridge known fixes apply per game in Rust and match goldens | VERIFIED (regression check) | `known_fixes.rs` and `golden_known_fixes` untouched by 97-12. `cargo test -p gamelib-steambridge -p gamelib-wine`: 1640 passed, 0 failed (includes the golden suites, `head_engine`, `head_log_hygiene`, `shutdown_head`). |
| 3 | SC3: a Rust launch head assembles the launch op's inputs for the TCP, no-steam-api, withheld and without-Steam arms, wine log confined (D-11); update gate stays a TS pre-step (D-14) | VERIFIED | `head/run.rs` untouched; `head/input.rs` and `head/prod.rs` changed only to add `build_confined_launch_input` (decode plus `within_paths`), which `ProdHeadOps::launch` now calls (`prod.rs:44,989`). `golden_launch_head` and the head suites green. The wine-log confinement is unchanged. |
| 4 | D-13: the head is built dark and nothing it adds changes a live Play before 97.3 (the failed truth of the first report) | VERIFIED | See CR-01 re-verification below. TypeScript untouched (`git diff 29570f7e9f..HEAD --name-only -- src` is empty). No production caller of `ProdHeadOps::new`, `head::run` or `bridge_direct_launch_verdict` outside the head's own module and tests. |

**Score:** 4/4 truths verified (0 present, behavior-unverified)

### CR-01 re-verification (the one gap)

The fix is not a loosening of the D-11 check. `session/launch.rs:311-318` `prefix_confined`:

- `WineKind::Crossover` returns true. This is correct because on the CrossOver arm no wine reads `winePrefix`: `gamelib-wine` `build_wine_env_vars` sets only `CX_BOTTLE` for `WineKind::Crossover` (`env.rs:327`), and `WINEPREFIX` only for wine, proton and toolkit (`env.rs:306, 325-326, 330`). `prepare_wine_command` skips the prefix check and the `create_dir_all`/`verify_wine_prefix` path for crossover (`command.rs:416`). `LaunchInput::within_bounds` still pins `wineCrossoverBottle` to the app's own bottle. The only other consumer of `winePrefix` in the bridge crate is the known-fix map entry (`known_fixes.rs:175`), routed through that same inert command; `session/launch.rs:258` is the pure text bound.
- Every other wine kind (wine, proton, toolkit) requires an absolute `home` and `winePrefix == bottle_dir(home, GameLibSteamBridge-{appId})`, compared lexically as `Path`. The empty prefix is now refused there too (it did not name a bottle). The D-11 confinement is therefore intact exactly where `WINEPREFIX` is used.
- `within_paths` (`launch.rs:294-300`) delegates to it; `launch_op` still calls it before any session begins (`ops.rs:~109`).
- WR-01: `ProdHeadOps::launch` now builds through `build_confined_launch_input(&parts, &session.user_home, &session.app_folder)`, so the in-process head refuses what the wire op refuses and accepts its own stock settings.

Tests that carry the closure (all passed in this session):

- `session::ops::tests::the_stock_crossover_shape_with_a_stored_global_wine_prefix_starts` (op, RED at `b6c9f19e41`, GREEN afterwards)
- `steambridge_dispatch::tests::steambridge_launch_accepts_the_stock_crossover_shape_with_a_stored_global_wine_prefix` (shell wire test, run directly with `cargo test -p gamelib-shell stored_global_wine_prefix`)
- `session::launch::tests::every_wine_that_reads_the_prefix_must_name_the_games_own_bottle_and_crossover_ignores_it` (four-kind table, including the traversal, empty, other-bottle and unfilled-home refusals)
- `head::prod::head_tests::the_head_launch_refuses_what_the_op_refuses_and_starts_the_stock_global_wine_prefix_shape`
- `head::settings::tests::the_heads_stock_settings_with_a_stored_global_wine_prefix_pass_the_prefix_check`
- `head::input::tests::a_confined_input_accepts_a_crossover_global_wine_prefix_and_refuses_a_foreign_one_on_a_prefix_wine`

Live confirmation (the first report's third "missing" item), checked independently of the SUMMARY:

- The operator's `config.json` does store a global prefix (`"winePrefix": "/Users/graysonmitchell/Games/GameLib/Prefixes/shared"`), so the live Play exercised the shape that used to be refused.
- `~/Library/Logs/GameLib/gamelib.log.97-12-live` at 21:18:46 to 21:18:50: `Engine: 206060 uses engine=crossover build=26.3.0.39832 reason=cx-healthy`, `launching appId 206060 via the Steam bridge`, `HELLO  shim attached appid=206060`, `GINIT  fn=SteamAPI_Init ret=1 ok=1 session=1`, then `session monitor [206060]: 1 matched process(es), the game started` and the overlay attach. `grep -c bad-args` on the log is 0.

Prohibitions from the 97-12 plan: TypeScript producers unchanged (D-13 held); the own-bottle prefix check is kept on every prefix-reading wine, not bypassed (the table test refuses wine/proton/toolkit for foreign, empty and traversal prefixes); STM-05 is still Pending (below). All three held.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `gamelib-steambridge/src/session/launch.rs` | `prefix_confined` and `within_paths` delegating to it | VERIFIED | Present, substantive, wired from `launch_op` and the head. |
| `gamelib-steambridge/src/head/input.rs` | `build_confined_launch_input` | VERIFIED | Wired from `ProdHeadOps::launch`. |
| `gamelib-steambridge/src/head/prod.rs` | `ProdHeadOps::launch` building through it | VERIFIED | `prod.rs:44, 989`. |
| `src-tauri/src/steambridge_dispatch.rs` | shell wire test `stored_global_wine_prefix` | VERIFIED | Test present and passing. |
| `.planning/ROADMAP.md` | WR-02 and WR-03 carried into Phase 97.3 by name | VERIFIED | `ROADMAP.md:2583-2584`. |
| Earlier phase artifacts (head modules, `verdict.rs`, `route.rs`, `direct.rs`, goldens) | as in the first report | VERIFIED | Unchanged by 97-12; suites green. |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| TS `bridgeLaunchOp.ts` payload | `launch_op` | `steambridge_launch` | WIRED | Stock CrossOver shape with a stored global prefix now starts (op test, shell wire test, live Play). |
| `launch_op` | `prefix_confined` | `within_paths` | WIRED | `ops.rs` calls `within_paths`, which calls `prefix_confined`. |
| `ProdHeadOps::launch` | `build_confined_launch_input` | direct call | WIRED | `prod.rs:989`. |
| shell | head | any | NOT_WIRED by design | Cutover is 97.3. |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| steambridge and wine crates | `cargo test -p gamelib-steambridge -p gamelib-wine` | 1640 passed, 0 failed | PASS |
| steamlaunch crate | `cargo test -p gamelib-steamlaunch` | 225 passed, 0 failed | PASS |
| Shell wire test of the stock shape | `cargo test -p gamelib-shell stored_global_wine_prefix` | 1 passed | PASS |
| Op test of the stock shape | `cargo test -p gamelib-steambridge the_stock_crossover_shape` | 1 passed | PASS |
| Live Play, stored global prefix | `grep` of `gamelib.log.97-12-live` | HELLO and `SteamAPI_Init ok=1` for 206060, 0 `bad-args` | PASS |

The five Jest schedule and port-complete suites from the first report were not re-run: 97-12 changed no TypeScript and no schedule rows.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| STM-05 | 97-01 to 97-12 (`requirements: [STM-05]` in 97-12; ROADMAP Requirements field for the phase) | DRM mode, the Shift+Tab overlay and bridge known fixes run in Rust; Grim Dawn, Raft and Ranch Simulator stay bridge-verified | PARTIAL by design (97's share delivered; 97.1 to 97.3 still owe theirs) | `REQUIREMENTS.md:37` is unchecked and `:90` reads `Pending`, as required; 97-12 SUMMARY frontmatter has `requirements-completed: []`. STM-05 is the only ID mapped to Phase 97, so there is no orphaned requirement. Not a gap. |

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `head/prod.rs` | ~983-994 | WR-06: refusal word discarded, no log | Warning (advisory) | Dark path; a refused Play at 97.3 would be silent |
| `head/input.rs` / `session/ops.rs` | 127-136 / 106-111 | IN-04: decode-then-`within_paths` spelled twice | Info | Latent drift risk |
| `head/prod.rs` | 984-986 | IN-05: head confinement trusts `SessionCtx` home and app folder were filled | Info | Latent; the shell's `session_ctx` fills both today |
| `head/prod.rs` | various | WR-02, WR-03 (round 1) | Warning | Deferred to 97.3 by name in ROADMAP and the ledger |

Debt-marker scan (TBD, FIXME, XXX) over the lines added by `29570f7e9f..HEAD` under `src-tauri`: no hits. No blocker anti-pattern.

### Review ledger (97-REVIEW-DISPOSITION.md)

CR-01 fixed (97-12, 6b10cb0dc2) and WR-01 fixed (97-12, d5d5166729). The round-2 review has 0 critical. WR-06, IN-04 and IN-05 are open and advisory: none touches a live path, none blocks the phase goal, and none is evidenced by a failing test. `open: 8` in the ledger header.

### Human Verification Required

None. The live check was the operator's own Play; its objective evidence is the log (the SUMMARY notes the operator did not separately state the main menu was reached, but the shim HELLO, `SteamAPI_Init ok=1`, a matched game process and the overlay attach show the game started past the launch op, which is what CR-01 concerned).

### Gaps Summary

No gaps. CR-01 is closed at the code, test and live levels; the other three truths regress clean. Carry-forward for 97.3 planning: WR-02 and WR-03 are already named in ROADMAP; WR-06 and IN-05 should be added to the same list (a launch-refusal log line, and a filled-context check when `ProdHeadOps` is wired), since they are what makes a misconfigured cutover visible. STM-05 stays Pending until 97.3.

---

_Verified: 2026-12-13_
_Verifier: Claude (gsd-verifier)_
