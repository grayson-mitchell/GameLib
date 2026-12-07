---
phase: quick-261128-dtf
verified: 2026-11-28T00:00:00Z
status: passed
score: 5/5 must-haves verified
behavior_unverified: 0
---

# Quick 261128-dtf Verification

**Goal:** a second Play of a non-Steam game shows the already-starting notice the Steam dispatch shows; todo moved to completed/.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Join shows one notice via `ctx.engine.ui.notify`, title via `title_for`, key `gamelib:steam.bridge.alreadyLaunching` | VERIFIED | `run.rs` `notify_already_starting`; default text equals `public/locales/en/gamelib.json:972`; test `a_joiner_is_told_the_game_is_already_starting` passes |
| 2 | WR-03 line unchanged, written before the notice; leader and non-joiners silent | VERIFIED | Diff leaves the log call intact; golden floor test passes with the 4 other launcher cases unchanged |
| 3 | Notice never delays or strands the join | VERIFIED | `biased; select!` polls `&mut wait` first, so a leader that has settled returns without touching the title lookup. The notice branch only wins if the title answers first, then awaits `wait`. `a_joiner_whose_title_never_answers_still_ends_with_its_leader` passes. No UI means an immediate return and no title lookup |
| 4 | 24 golden cases replay; one documented delta; recorded fixtures untouched | VERIFIED | The commit touches only `deltas.json` among fixtures; it holds 2 keys; `--test single_flight` 18 passed (15 + 3) |
| 5 | Todo moved by git mv with a Resolution section | VERIFIED | Absent from `pending/`; present in `completed/` with a `## Resolution (quick 261128-dtf, 2026-11-28)` section |

**Steam double notice:** not a risk. Steam launches bypass `launch_run` / `run_launch` entirely. `steamFlowRegistration.ts` (`runner === 'steam'`) and `protocol.ts:286` call `dispatchSteamLaunch`, which shows its own TS notice. `launchEventCallback` ("every non-Steam Play runs in the Rust funnel") is reached only for non-Steam runners. `launchDispatch.ts` is unchanged.

## Checks run
- `--test single_flight`: 18 passed, 0 failed
- `--test funnel`: 18 passed
- `--test golden_error_handler`: 1 passed
- `--test stub_game`: 15 passed
- `--lib funnel::`: 22 passed
- `cargo fmt --check`: clean

Not re-run: clippy.

## Anti-patterns
None found in the diff. The pre-existing module-doc line is long, but rustfmt passes.

## Gaps
None.
