---
created: 2026-12-02T05:21:00.000Z
title: "The Mac install post-steps (refreshInstalled, arch check) lost their oracle cases when install was cut over to Rust"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts (LegendaryGame.install, the isMac post-step)
  - src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts
  - src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts (RETIRED_AFTER_CUTOVER)
severity: minor
platform: macos
ready: code
---

## Problem

91-20 retired the install and update cases from the TS oracle (D-13), as planned: the TS no longer runs the recorded flow.
Four of those cases (`flows--install--mac-platform-post-steps-*`, `flows--install--mac-title-on-a-non-mac-host-*`) recorded
the post-steps that stay in the TS caller until 91.1 (`install-post-steps-run-in-ts`): the `installed.json` refresh and the
fire-and-forget arch check on a Mac install. The Rust replay drops them by design (the delta), and the cut-over test
asserts only the shortcut post-step and that a non-Mac platform skips the Mac one. Nothing now compares the Mac branch
(a 64-bit verdict, an inconclusive arch, a missing install path) against anything.

## Solution

Cover the branch in `installShimCutover.test.ts` with the platform injected the way the oracle's `injectPlatform` does it
(no module mocks), asserting `refreshInstalled` runs once, `checkInstalledMacArch` is reached with the installed path and
no call is made when the install path is absent. Otherwise 91.1 moves the state to Rust and the branch goes with it.
