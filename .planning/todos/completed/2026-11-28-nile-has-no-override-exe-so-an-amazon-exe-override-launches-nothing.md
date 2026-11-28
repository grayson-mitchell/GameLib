---
created: 2026-11-28T05:35:00.000Z
title: "nile has no --override-exe, so an Amazon exe override launches nothing"
area: launch
files:
  - src/backend/storeManagers/nile/games.ts
severity: medium
platform: any
ready: code
found_by: "Live check of 88-HUMAN-UAT item 4 on the dev build, 2026-11-28 (Caravan SandWitch with a local known fix exeOverride)"
---

## Problem

With an exe override, an Amazon game does not start. `src/backend/storeManagers/nile/games.ts` (about line 381)
builds `--override-exe <exe>` from an alternative-exe launch, the game's own `targetExe` setting, or a known fix's
`exeOverride`. GameLib then runs:

    nile launch --override-exe CaravanSandWitch.exe --wine wine --wine-prefix shared amzn1.adg.product.1d092246-…

The bundled nile (`public/bin/arm64/darwin/nile/nile`) has no such option. `nile launch --help` lists only
`--bottle`, `--wine-prefix`, `--wine`, `--json`, `--no-wine`, `--wrapper` and the positional `id`. nile reads the
exe path as the game id and stops at once:

    INFO [CLI]:   Searching for /Users/…/Caravan SandWitch/CaravanSandWitch.exe
    ERROR [CLI]:  No game match

The launch ends straight away: the after script runs and play time is about zero. The code dates from quick
261029-mbl (2026-10-29), and the `targetExe` arm is older still. It is not new in 88.3.

## Idea

Find out how nile picks the exe, and decide between these:

- Launch the override exe ourselves under the game's Wine prefix and engine, the way a sideload launch does, and skip
  `nile launch` for that case.
- Add the option to nile, if a fork is acceptable.
- Leave the exe override out for nile: hide the per-game exe setting for Amazon, ignore a known fix's `exeOverride`
  for nile, and log that once.

Whichever is chosen, a test must assert that the nile argv never carries a flag that nile's own `--help` does not
list.

## Constraints to keep

- An exe override stays relative to the install folder and is resolved inside it (the known-fix shape check).
- The GOG and Epic paths (`--override-exe` is real there) are unchanged.


## Resolution (quick 261128-r52, 2026-11-28)

**Decision.** Option 3: nile gets no exe override. Option 2 (a nile fork) is a maintained-fork decision, not a quick fix.
Option 1 (launching the exe ourselves) would replace nile's launch, which reads fuel.json for `Main.Command`,
`Main.Args` and `Main.WorkingSubdirOverride` and sets the Amazon Games SDK environment (`FUEL_DIR`,
`AMAZON_GAMES_SDK_PATH`, the entitlement id, the SKU and the display name). A second launch path would have to copy all
of that, and a game started with a missing SDK env fails in ways that are hard to read. Option 3 offers no setting where
it cannot work: an override that is already stored, comes from a fix or arrives in a link is ignored, with one launch-log
line, and the game itself starts.

**Change.** `0b8597d4b` (backend): `NileGameManager.launch()` composes no exe override. The link's `altExe`, the
`targetExe` setting and a known fix's `exeOverride` are collected, and one `logWriter.logWarning` line names each with
its value and the phrase `nile cannot launch a different executable`. `nileLaunchCommandParts` lost its exe-override
input. `7efa77858` (UI): `offersAlternativeExe(isDefault, runner)` is false for game defaults, sideload and nile; the
control renders nothing and the `Launch target` card is gone for those.

**Constraints kept.** The install-relative check (`readKnownFixLaunchOverrides`, in Rust) is untouched. `gog/games.ts`
and `legendary/games.ts` are byte-identical to HEAD, and the legendary argv tests pass as before.

**Test.** `nile/__tests__/launchExeOverride.test.ts` drives `NileGameManager.launch()` and parses the captured argv
against `NILE_1_2_0_LAUNCH_OPTIONS`, the option set from `nile launch --help` (nile 1.2.0, captured 2026-11-28 from
`public/bin/x64/win32/nile.exe`): every option is one nile lists, a value-taking option consumes its value, and the first
non-option is the game id. It runs with all three sources set on the native path and on wine, crossover, toolkit and
proton, and pins the single log line. `AlternativeExe.test.tsx` pins the predicate and the render.

**Verified.** New nile suite 0 to 9 (RED: 8 failed, 1 passed, the none-set harness proof); `runnerLaunchArgv.test.ts`
12 to 12; `AlternativeExe.test.tsx` 0 to 10 (RED: 9 failed); `runAdvancedTabs.test.ts` 12 to 13; `fieldLabels.test.ts`
23 to 23. `pnpm codecheck`, eslint and prettier clean. Guard mutations (log line dropped, a stray option in the native
wrapper flag, the log line written twice) each fail the suite.

**Residuals.** (1) A `gamelib://launch?altExe=` link for an Amazon game still shows its confirm dialog
(`protocol.ts` `confirmUrlLaunchParameters`) naming the exe; the launch then ignores it and logs the line. (2) A Steam
game's Alternative executable setting is stored as a title-authoritative key (`steam/titleSettings.ts`), but nothing in
the Steam launch reads `targetExe`, so the control does nothing for Steam.
