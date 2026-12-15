---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
reviewed: 2026-12-13T00:00:00Z
depth: standard
files_reviewed: 6
files_reviewed_list:
  - src-tauri/crates/gamelib-steambridge/src/head/input.rs
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/settings.rs
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
  - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
  - src-tauri/src/steambridge_dispatch.rs
findings:
  critical: 0
  warning: 1
  info: 2
  total: 3
  necessity: 0
status: issues_found
---

# Phase 97: Code Review Report (round 2)

**Reviewed:** 2026-12-13
**Depth:** standard
**Files Reviewed:** 6
**Status:** issues_found

## Summary

This is round 2, a re-review after gap-closure plan 97-12. The round-1 report (CR-01, WR-01..WR-05, IN-01..IN-03) is in git at commit 2920040164: `git show 2920040164:.planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-REVIEW.md`. The disposition ledger holds the round-1 IDs, so the IDs below continue after them (WR-06, IN-04, IN-05). No round-1 finding is re-reported.

Scope was `git diff 2920040164..HEAD` over the six files: the CR-01 fix (`prefix_confined`, the per-wine winePrefix rule) and the WR-01 fix (`build_confined_launch_input` in `ProdHeadOps::launch`).

**CR-01 fix is sound.** I traced the claim that winePrefix is inert on the CrossOver arm through the code and it holds:
- `gamelib-wine` `build_wine_env_vars` sets only `CX_BOTTLE` for `WineKind::Crossover`. `WINEPREFIX` is set only for wine, proton and toolkit.
- The builder's vars are applied after `setup_env_vars`, which carries the user's `enviromentOptions`. A user env entry therefore cannot override `CX_BOTTLE`.
- `prepare_wine_command` skips the prefix check for crossover.
- `LaunchInput::within_bounds` pins `wineCrossoverBottle` to `GameLibSteamBridge-{appId}`.
- The launch track key is explicit (`steambridge-{app_id}`), so the shared global prefix cannot collide two games' tracking.
- `redist::install_op` recomputes its bottle dir from `per_game_bottle()` and ignores the settings' prefix.
- The only remaining consumer of the prefix on the CrossOver arm is the known-fix `winePrefix` map entry, which is routed through the same inert wine command.

The TypeScript producers agree with the rule:
- `fallbackBridgeBottleSettings` (via `buildFallbackGameSettings`) and the DRM raw form both send `getBottleDir`, with `type: 'wine'`.
- The DRM and overlay `bin/wine+CX_BOTTLE` form keeps `type: 'crossover'`.

`Path` equality is component-wise, so a trailing slash or `.` passes, while a `..` traversal is refused. The tests cover that. The 18 targeted tests pass (`cargo test -p gamelib-steambridge --lib -- prefix confined stock`).

WR-01 is closed in substance: the head now refuses what the op refuses, over the session context's home and app folder. One robustness gap remains in how the refusal is reported (WR-06).

## Warnings

### WR-06: `ProdHeadOps::launch` swallows every refusal with no log, so a refused Play is invisible

**File:** `src-tauri/crates/gamelib-steambridge/src/head/prod.rs:983-994`
**Issue:** Before 97-12, `ProdHeadOps::launch` could only refuse on a decode failure, which the head's own builder keeps from happening. The WR-01 fix adds a path check that refuses a real, reachable shape. The plan itself (flagged assumption A2) accepts refusing the stock global-wine shape: the stock settings when CrossOver is not on disk send `type: wine` with an empty or global prefix. That is a documented D-13 deviation.

The head answers that refusal as `LaunchAnswer { started: false, generation: None, helper: None }`. `run.rs:1117` turns it into `HeadOutcome::NotStarted` with no line anywhere:
- On the wire the TypeScript caller at least sees `steambridge_launch:bad-args` and can log it.
- In process, the `let Ok(input) = ... else { return ... }` discards the `Err` word.
- The head's own `NotStarted` path is also reached by legitimate non-starts, so nothing distinguishes "the confinement refused this Play" from "wine did not spawn".

A user whose Play does nothing, and the 97-12 live check that greps the session log for "no bad-args line", have no signal. The `Err` value is already the fixed, path-free word (T-28-04), so logging it leaks nothing.

**Fix:**
```rust
let input = match build_confined_launch_input(&parts, &session.user_home, &session.app_folder) {
    Ok(input) => input,
    Err(word) => {
        log::warn!("Steam {}: launch refused before any session began ({word})", parts.app_id);
        return LaunchAnswer { started: false, generation: None, helper: None };
    }
};
```

## Info

### IN-04: The op and the head each hand-roll "decode, then `within_paths`", so the two confinements can drift again

**File:** `src-tauri/crates/gamelib-steambridge/src/head/input.rs:127-136` and `src-tauri/crates/gamelib-steambridge/src/session/ops.rs:106-111`
**Issue:** WR-01 was a drift between the op's check and the head's. The fix copies the check instead of sharing it. `launch_op` calls `decode_launch_input` and then `within_paths(&ctx.user_home, &ctx.app_folder)` inline. `build_confined_launch_input` repeats the same sequence and re-spells the `{LAUNCH_OP}:bad-args` word. A third check added to the op (an ordering the head test would not notice) reopens the same gap. The new head test pins today's two checks only.
**Fix:** Put one function beside `decode_launch_input` in `session/launch.rs`, for example `decode_confined_launch_input(args: &[Value], ctx: &SessionCtx)`. It decodes, runs `within_paths` over `ctx.user_home` and `ctx.app_folder`, and returns `Err(format!("{LAUNCH_OP}:bad-args"))`. Have `launch_op` call it directly, and have `build_confined_launch_input` call it with `[parts.to_value()]`.

### IN-05: `ProdHeadOps` takes its confinement home and app folder from the session context with nothing checking they were filled

**File:** `src-tauri/crates/gamelib-steambridge/src/head/prod.rs:984-986`
**Issue:** The head's confinement now reads `session.user_home` and `session.app_folder`. `SessionCtx::new` defaults both to an empty `PathBuf`, and the doc says an empty value "confines nothing and so refuses what depends on it". A 97.3 cutover that builds `ProdHeadOps` over a `SessionCtx` without `with_user_home` and `with_app_folder` would refuse every prefix-reading-wine launch. It would refuse every launch carrying a wine log, which includes the overlay arm, and the refusal is silent (see WR-06).

Today the shell's `session_ctx` fills both (`steambridge_dispatch.rs:1761` and `:1795`), and no production code builds a head yet (D-13), so this is latent. Nothing ties the head's construction to the filled context.
**Fix:** Carry a 97.3 obligation in the plan, or add a debug assertion or a constructor test over the shell's `session_ctx` that `user_home` and `app_folder` are non-empty when `ProdHeadOps::new` is wired. Combined with WR-06's log line, a misconfigured cutover would show up in the first launch log.

---

_Reviewed: 2026-12-13_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
