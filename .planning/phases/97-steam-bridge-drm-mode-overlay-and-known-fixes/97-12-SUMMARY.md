---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 12
subsystem: steam-bridge
tags: [rust, gamelib-steambridge, d-11, winePrefix, crossover, gap-closure]
gap_closure: CR-01

requires:
  - phase: 97-05
    provides: LaunchInput::within_paths, SessionCtx::with_app_folder, the shell session_ctx app_folder wiring
provides:
  - "prefix_confined: the per-wine winePrefix rule (CrossOver ignores it, every prefix-reading wine must name the game's own bottle folder)"
  - "build_confined_launch_input: the in-process head runs the op's decode plus path check (WR-01)"
  - "the TS stock CrossOver shape with a stored global winePrefix starts through steambridge_launch, over the wire and live on macOS"
affects: [97.1, 97.2, 97.3]

actuals:
  tokens: 7664
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "Confine a path field by the consumer that reads it, not uniformly: a field one wine ignores is not a trust boundary on that arm"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
    - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src-tauri/crates/gamelib-steambridge/src/head/input.rs
    - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
    - src-tauri/crates/gamelib-steambridge/src/head/settings.rs
    - .planning/ROADMAP.md
    - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-REVIEW-DISPOSITION.md

key-decisions:
  - "Narrow the D-11 prefix check to wines that read winePrefix (wine, proton, toolkit) instead of changing the TypeScript source; keeps D-13 (no TS change) and D-11 (own-bottle confinement) both"
  - "An empty winePrefix no longer passes on a prefix-reading wine: an empty WINEPREFIX does not name the game's bottle"
  - "WR-02 and WR-03 are deferred to Phase 97.3 by name rather than fixed here"

requirements-completed: []  # STM-05 stays Pending: 97.1 to 97.3 still owe their share (A1)

coverage:
  - id: D1
    description: "A CrossOver wine with a stored global winePrefix (the stock TS shape) passes the steambridge_launch D-11 path check and starts"
    requirement: "STM-05"
    verification:
      - kind: unit
        ref: "session::ops::tests::the_stock_crossover_shape_with_a_stored_global_wine_prefix_starts"
        status: pass
      - kind: integration
        ref: "steambridge_dispatch::tests::steambridge_launch_accepts_the_stock_crossover_shape_with_a_stored_global_wine_prefix"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every prefix-reading wine (wine, proton, toolkit) is still confined to the game's own bottle folder; the CrossOver wine ignores the prefix"
    verification:
      - kind: unit
        ref: "session::launch::tests::every_wine_that_reads_the_prefix_must_name_the_games_own_bottle_and_crossover_ignores_it"
        status: pass
    human_judgment: false
  - id: D3
    description: "The in-process head refuses what the op refuses and accepts its own stock settings with a global prefix (WR-01)"
    verification:
      - kind: unit
        ref: "head::prod::head_tests::the_head_launch_refuses_what_the_op_refuses_and_starts_the_stock_global_wine_prefix_shape"
        status: pass
      - kind: unit
        ref: "head::settings::tests::the_heads_stock_settings_with_a_stored_global_wine_prefix_pass_the_prefix_check"
        status: pass
    human_judgment: false
  - id: D4
    description: "A normal CrossOver bridged Play on macOS with a stored global winePrefix reaches the game"
    verification:
      - kind: manual_procedural
        ref: "~/Library/Logs/GameLib/gamelib.log.97-12-live: HELLO shim attached appid=206060, zero bad-args lines"
        status: pass
    human_judgment: true
    rationale: "A live Play on the operator's machine; the log is objective evidence but the main-menu outcome is the operator's"

duration: single session plus live checkpoint
completed: 2026-12-13
status: complete
commits: 3
plan_head_before: 29570f7e9fb91acb167e3a2bbd58bc4dfb500a9e
plan_head_after: d5d5166729705c3d2920f8059b110e36b4c2d48a
---

# Phase 97 Plan 12: CR-01 winePrefix refusal Summary

**The D-11 prefix check now applies per wine: the CrossOver arm (where no wine reads winePrefix) accepts the stored global prefix the TypeScript head sends, while wine, proton and toolkit must still name exactly the game's own bottle folder; the dark Rust head runs the same check.**

## Performance

- **Tasks:** 3 of 3 (Task 3 a human-verify checkpoint, passed)
- **Commits:** 3 code commits (RED test, GREEN fix, WR-01 plus planning carry)
- **Files:** 8 changed, 354 insertions, 37 deletions

## Accomplishments

- `prefix_confined(settings, app_id, home)` in `session/launch.rs`: `WineKind::Crossover` answers true (CX_BOTTLE picks the bottle and `within_bounds` already pins `wineCrossoverBottle` to the app's own); every other kind answers true only for an absolute home and `winePrefix == bottle_dir(home, GameLibSteamBridge-{appId})`. `within_paths` delegates to it.
- WR-01: `build_confined_launch_input` (`head/input.rs`) is the op's decode plus `within_paths`; `ProdHeadOps::launch` builds through it, so the in-process head refuses what the wire op refuses.
- Four-kind invariant table test, op and shell wire tests over the real TS stock shape, and a head settings test showing `bridge_bottle_settings` keeps the stored global prefix and passes `prefix_confined` (and fails it with CrossOver absent, A2).
- WR-02 and WR-03 are in ROADMAP Phase 97.3's carried-forward list and `deferred` in `97-REVIEW-DISPOSITION.md` (`open: 7`).
- No TypeScript changed (`git diff --name-only 29570f7e9f..HEAD -- src/` is empty), D-13 held.

## TDD evidence

RED (commit b6c9f19e41), both new tests failed at HEAD on the bad-args refusal:

- `session::ops::tests::the_stock_crossover_shape_with_a_stored_global_wine_prefix_starts` panicked at `.expect("the launch answers")`: the launch answered `steambridge_launch:bad-args` instead of starting.
- `steambridge_dispatch::tests::steambridge_launch_accepts_the_stock_crossover_shape_with_a_stored_global_wine_prefix` got `Err("steambridge_launch:bad-args")` where it expected `Ok({generation:1, started:false})`.
- A first draft of the shell test failed on `steambridge:not-ready`: a test-setup fault (session ctx not installed as `session_ctx_over` does), fixed before the RED commit so the RED failure was the bad-args one.

GREEN (commit 6b10cb0dc2 and d5d5166729), final tree:

- `session::` 183 passed; `shutdown_session`, `two_sessions`, `exit_stop` green
- `gamelib-wine` `crossover_env` 5 passed (settings carrying the shared global prefix still produce no `WINEPREFIX`)
- shell `steambridge_dispatch` 83 passed
- `head::` 104 passed; `golden_launch_head`, `head_engine`, `shutdown_head`, `head_log_hygiene` green
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-steambridge --check` and `rustfmt --check` on the dispatch file clean

## Live confirmation (Task 3)

Operator reply: "done" (no issue reported; the operator did not separately state whether the main menu was reached, so the log is the objective evidence). Session log copied to `~/Library/Logs/GameLib/gamelib.log.97-12-live` (session started 21:12, Play at 21:18). Verify command: `live-ok`, zero `bad-args` lines, HELLO line:

`bridge helper [206060]: [2026-12-13T08:18:49Z] HELLO  shim attached appid=206060`

The same log has one earlier, unrelated ERROR at 21:14:09 (`Error while reading message error=Ws(Protocol(ResetWithoutClosingHandshake))`, a Steam CM socket reset four minutes before the Play), not part of the launch path.

The continuation executor did not itself check whether a global `winePrefix` was stored; that pre-Play report belongs to the checkpoint presentation, and the unit and wire tests cover the shape regardless.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Extra imports in `head/input.rs`**
- **Issue:** `build_confined_launch_input` needs `std::path::Path` and the launch-op word (`LAUNCH_OP`) in scope for the fixed refusal.
- **Fix:** imported both.

**2. [Rule 3 - Blocking] Head test made `#[tokio::test]`**
- **Issue:** `ProdHeadOps::launch` is async and starts a session, so the head test needs a runtime.
- **Fix:** `#[tokio::test]` on `the_head_launch_refuses_what_the_op_refuses_and_starts_the_stock_global_wine_prefix_shape`.

None of these is a Rule 4 architectural change. The invariant table asserts `prefix_confined` directly as well as through `within_paths`, as the plan specified.

## Known Stubs

None.

## Threat Flags

None. No new network endpoint, auth path or file-access pattern beyond the plan's threat model (T-97-27 to T-97-31).

## For 97.3

- The no-CrossOver global-wine state (`stockBridgeBottleSettings` falling back to the global `wineVersion` and its empty or global `winePrefix`) is refused by design (assumption A2, kept by the user 2026-12-13). 97.3 revisits it when the TypeScript producer is replaced.
- WR-02 (`read_interfaces` ignores `IFF_UP`/`IFF_RUNNING`) and WR-03 (`on_fresh_offline` writes the shared online flag from a point-in-time probe) must land before the head goes live.

## Self-Check: PASSED

- FOUND: commits b6c9f19e41, 6b10cb0dc2, d5d5166729 (ancestors of HEAD)
- FOUND: `~/Library/Logs/GameLib/gamelib.log.97-12-live` (non-empty, one HELLO for 206060, zero bad-args)
- FOUND: eight files from the plan changed; `src/` untouched
