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

## Resolution

Closed by 91.2-24: Task 1 commit `98b9dbbee0`, Task 2 commit `4e6e2fc831`. The post-steps moved to Rust instead of being covered in TS: after a done native Mac install on a Mac host, `legendary_install` refreshes the installed list and probes the one title's arch (`library::check_installed_mac_arch`, the sweep's bounded probe), records the verdict and sends the `legendaryMacArchVerdict` frame for a 32-bit one. `gamelib-legendary/tests/mac_post_steps.rs` holds the coverage the oracle lost: a 64-bit verdict, a 32-bit verdict with its frame, an inconclusive arch, a missing install path, a Windows build or a non-Mac host, a reinstall that probes again, and a context with no probe. The router's install keeps only the shortcut step, and a router test asserts it makes no arch call and no refresh.
