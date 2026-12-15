---
created: 2026-12-13T12:00:00.000Z
title: "Eleven known-fix and interim-glue schedule rows await a 97.3 date; three gates refuse 97.3"
area: steam
files:
  - src/backend/__tests__/engineWineShimSchedule.test.ts (knownFixSurvivors, KNOWN_FIX_DELETED_BY)
  - src/backend/__tests__/launchPortComplete.test.ts (buildersSurvivors INTERIM_GLUE_DELETED_BY, launchSurvivors)
severity: minor
platform: any
ready: code
---

## Problem

97-11's census found that the importers of eleven rows are all head files the 97.3 cutover deletes, so their real deleter
is 97.3. Three gates admit no 97.3: `knownFixSurvivors` (88.1, 92, 93 or 97), `buildersSurvivors` (92 or 97 for an interim
glue row) and `launchSurvivors` (the glue row and its schedule row must name the same phase). 97-11 did not widen them
(a row that fails a gate keeps its date), so the rows stay at 97:

- `launchrust/knownFixes.ts`: applyRegistryFixes, resolveKnownFixOverlayEnv, reportDetectedFix
- `launchrust/knownFixTwins.ts`: formatKnownFixEnvLine, logKnownFixEnv, readKnownFixProfile, readKnownFixLaunchOverridesSync, lastEnvOption
- `knownFixLaunchReply.ts`: settleKnownFixLaunchOverrides, settleKnownFixRegistry, settleKnownFixOverlayEnv

Each row carries a comment naming its importers and the Rust function that replaced it.

## Fix

At the start of 97.3, decide the gates' vocabulary on its merits (add 97.3, or fold these rows into the cutover's own
deletion list), then date the eleven rows to 97.3. Also date the four rows 97-11 left at 97 for want of a verified
deleter: `fireBridgeWineLaunch` (imported by `bridge/drm/drmModeLaunch.ts`, 97.1), `readKnownFixes` (imported by
`bridge/overlay/launchOverlay.ts`, `drmKnownFix.ts`, `macArchKnownFix.ts`: 97.1 and 97.2), `sanitizeBottleName`
(`bridge/drm/stageDrmBottle.ts`, 97.1) and `toView` (imported by `sidecar/steamFlowRegistration.ts`, which 98 moves).

## Resolution (97.3-15, 2026-12-15)

The todo's premise that the gates refuse 97.3 no longer holds in the form it was written: `withDeclaredSubphases` admits any
sub-phase the ROADMAP declares under a base phase, and the three gate literals (`KNOWN_FIX_DELETED_BY` `[88.1, 92, 93, 97]`,
`INTERIM_GLUE_DELETED_BY` `[92, 97]`, `LAUNCH_GLUE_DELETED_BY` `[92, 97, 98]`) are byte-identical to before. Nothing needed
dating 97.3: by the time of this plan the head files that kept the rows alive were deleted, so each row was deleted or dated by
its real remaining caller.

| Row | Outcome |
| --- | --- |
| applyRegistryFixes, resolveKnownFixOverlayEnv, reportDetectedFix | deleted (no caller); library*.test.ts mocks of reportDetectedFix removed; the three channel constants stay (Rust arms, pins unchanged) |
| formatKnownFixEnvLine, logKnownFixEnv, readKnownFixProfile, lastEnvOption | deleted with their vectors |
| settleKnownFixRegistry, settleKnownFixOverlayEnv | deleted with their tests |
| settleKnownFixLaunchOverrides | 97 -> 92.3 (live caller: nile/games.ts) |
| readKnownFixLaunchOverridesSync | 97 -> 92.3 (live importer: the sideload launch oracle, whose goldens record its answer; deleting means re-recording them, D-20) |
| readKnownFixes | stays 97: last caller macArchKnownFix.ts (router, 98), which the known-fix gate does not admit and which is not widened; carried to 97.3-16 |
| fireBridgeWineLaunch | already gone with gameBridgeWineLaunch.ts (no row left) |
| sanitizeBottleName | 97 -> 98 (its callers are twin.ts's own path helpers, 98 rows) |
| toView | 97 -> 98 (importer sidecar/steamFlowRegistration.ts moves in 98) |
| readOverlayTarGz, buildOverlayTarGz | moved to meta/steamBridgeArchives.ts (not rows any more) |
