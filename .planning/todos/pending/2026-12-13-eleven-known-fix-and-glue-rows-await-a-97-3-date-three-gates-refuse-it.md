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
