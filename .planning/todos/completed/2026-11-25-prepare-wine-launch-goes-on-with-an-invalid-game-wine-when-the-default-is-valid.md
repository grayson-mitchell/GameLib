---
created: 2026-11-25T14:00:00.000Z
title: "prepareWineLaunch goes on with the game's invalid wine when only the default wine is valid"
area: launch
files:
  - src/backend/launcher.ts:933-940 (prepareWineLaunch: validWine(game wine), then validWine(default wine), then carries on with the game's settings)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/expected/named-game-wine-invalid-default-valid/result.json
severity: medium
platform: any
ready: human
---

## Problem

Recorded by the 88.1-03 prepare_wine golden (`named-game-wine-invalid-default-valid`, D-20: kept as recorded,
not fixed there). When the game's own wine is invalid and the default wine is valid, `prepareWineLaunch` does not
switch to the default wine: the check only decides whether to give up. It carries on with the game's settings, so
the prefix check does nothing (no wine to run), `installed_games` is still written, the tier-1 fixes still go to
Rust against the invalid wine, and the step answers `{ success: true }` with the invalid wine's environment. The
launch then fails later, further from the cause. The golden pins this: no spawn is recorded and the result is a
success.

## Solution

Not part of the port. A decision is needed first: use the default wine for the launch (and say so in the game's
log), or fail early with a reason as the both-invalid case does. Make the change in the Rust prepare_wine begin op
and the golden together, as one deliberate change recorded in `deltas.json`.

## Resolution (quick 261205-0ya, 2026-12-05)

**Decision.** Fail early (user decision, 2026-12-05), not the fallback to the default wine. The reason is finding 3:
the launch funnel (`src-tauri/crates/gamelib-launch/src/funnel/run.rs:566-611`) runs `check_wine` before the store
launch. For an invalid game wine with a valid default, it asks the user. Yes saves the default into the game's config
(`CheckWineReply::changes`, `persist_game_wine: true`, `prepare/check_wine.rs:91-104`) and No aborts.
Engine-controlled launches skip that check because the engine step has already validated its own wine. So the begin
step is a guard, and the default is already offered interactively.

**Change.** `prepare_wine_begin` answers the both-invalid `{ success: false }` (no failure reason, no log line,
nothing written, no CrossOver bottle check) whenever the game's wine is invalid. It still asks the default wine's
validity, as the TS did, and never uses the default wine. On macOS a CrossOver game wine that is invalid stops at the
wine check, before the bottle check (`mac-crossover-010`).

**Golden.** The 23 recordings whose game wine is invalid and default wine valid are byte-identical. The replay
derives them (delta `game-wine-invalid-stops-early` in `golden/prepare_wine/deltas.json`): the begin trace through the
default wine's validity request, no finish half, the both-invalid result and the tree the seed alone leaves. That tree
rule equals the recorded tree of all 25 both-invalid cases, which a Windows-runnable test checks. The
`galaxy-dummy-skips-empty-winepath` reason is amended: 23 recorded pairs, 19 replayed (its 4 game-wine-invalid cases
no longer replay a finish half). The replay's DELTAS goes from 10 to 11 and FINISH_HALVES_FLOOR from 361 to 339.

**TS side.** The `files:` path `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`). The live adapter's
bare-failure branch (`src/backend/launchAdapters.ts:236-244`) already turns a begin reply with no reason into
`{ success: false }`, so no TS file changed. The four store launch files were not touched and no `jest.mock` was added.

**Verified.** On the Windows host (commit `6edbcc9a4`): lib `prepare::` 41 passed (37 before), `prepare::wine_begin::`
4 passed (0 before), `golden_launch` 7 passed (5 before), clippy `-D warnings` and `cargo fmt --check` clean, no
recording or TS launch file changed. The cfg(unix) `prepare_wine` replay was not run locally; it is owed to CI's
`ubuntu-latest` and `macos-latest` legs of `rust-test.yml` on the next push. Nothing was pushed.
