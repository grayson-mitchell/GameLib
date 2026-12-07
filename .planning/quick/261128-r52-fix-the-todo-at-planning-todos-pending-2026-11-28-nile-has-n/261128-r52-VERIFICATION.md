---
status: passed
verified: 2026-11-28
score: 8/8 must-haves verified
behavior_unverified: 0
---

# quick-261128-r52 Verification

**Goal:** Nile has no exe override, so an Amazon exe override launches nothing. Fix it per the todo, then move the todo to completed.

## Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | nile gets no exe override (D1) | VERIFIED | `nile/games.ts` no longer builds `exeOverrideFlag`. `nileLaunchCommandParts` has no exe-override input. `exeOverrideFlag` survives only in `gog/games.ts`. |
| 2 | Launch with altExe, targetExe or a fix's exeOverride reaches nile with the game id positional | VERIFIED | `launchExeOverride.test.ts` drives `NileGameManager.launch()` and parses the captured argv. It passes. |
| 3 | Every composed option is in the pinned nile 1.2.0 option set | VERIFIED | Same suite covers native, wine, crossover, toolkit and proton. |
| 4 | One log line, containing the phrase, when any source is set and none otherwise | VERIFIED | `logWriter.logWarning` is called once, and the suite pins it. |
| 5 | `nileLaunchCommandParts` loses the input, and `launchArgs` still go after `--` | VERIFIED | Diff of `runnerLaunchArgv.ts`. `runnerLaunchArgv.test.ts` passes. |
| 6 | The Amazon Advanced tab has no control and no empty card. Epic, GOG and Steam keep both. | VERIFIED | See below. |
| 7 | GOG and Epic unchanged | VERIFIED | `git diff 940a6bccb f51e7043a` on `gog/games.ts` and `legendary/games.ts` is empty. |
| 8 | Todo moved to completed with a Resolution section | VERIFIED | Not in pending. In completed with `## Resolution (quick 261128-r52, 2026-11-28)` at line 50. |

## Epic, GOG and Steam keep the control (requested check)

- **Predicate:** `offersAlternativeExe(isDefault, runner)` returns `!(isDefault || isStore(runner,'sideload') || isStore(runner,'nile'))`.
- **`isStore` matching:** it is an exact string equality on the runner (`src/common/storeCapabilities.ts`). The only runner literals the predicate excludes are `sideload` and `nile`. `legendary`, `gog` and `steam` therefore return true for a non-default game.
- **Where the runner comes from:** `SettingsModal` passes `gameInfo.runner` into the context, and the `Runner` type is `legendary | gog | sideload | nile | steam`. No other path can make a non-Amazon game match.
- **Test coverage:** `AlternativeExe.test.tsx` pins `(false, legendary|gog|steam)` as true and `nile` and `sideload` as false. It also does jsdom renders for nile (control absent) and gog and legendary (control present).
- **Card gating:** `GamesSettings/index.tsx` wraps the `Launch target` card in the same predicate. `runAdvancedTabs.test.ts` pins that.
- **Side effect:** the sideload and game-defaults screens also lose the card, which was already empty there. The plan names this as deliberate.

## Jest (run by path)

Five suites, 67 tests, all pass: `launchExeOverride`, `runnerLaunchArgv`, `AlternativeExe`, `runAdvancedTabs`, `fieldLabels`. The whole `storeManagers/nile` directory also passes: 9 suites, 65 tests.

## Anti-patterns

No TBD, FIXME or XXX was introduced in the diffs reviewed.

## Residuals (recorded in the SUMMARY, not blockers)

1. A `gamelib://launch?altExe=` link for an Amazon game still shows its confirm dialog naming the exe, and the launch then ignores it.
2. A Steam game's Alternative executable setting is stored but nothing in the Steam launch reads `targetExe`, so the control is a no-op there. That is a separate defect and out of scope.

## Human verification

None required. Optionally, launch a real Amazon game with an override set. That needs a live nile install, which was not available here.
