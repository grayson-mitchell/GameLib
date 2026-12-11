---
created: 2026-12-02T06:10:00.000Z
title: "The EOS overlay's enable, disable and is-enabled decline a Wine prefix without a word, and a Linux game with no `wineVersion` makes the lookup throw"
area: legendary
files:
  - src/backend/storeManagers/legendary/eos_overlay/eos_overlay.ts:300-320 (getWinePrefixFolder)
  - src-tauri/crates/gamelib-legendary/src/eos.rs (wine_prefix, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--enable--linux-invalid-prefix-answers-not-enabled.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--disable--linux-invalid-prefix-runs-nothing.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--enable--linux-game-without-settings-throws.json
severity: minor
platform: linux
ready: code
---

## Problem

Recorded by the 91-10 eos golden (D-20 candidates 1 and 2), copied by 91-17 (D-15). A folder that holds no `user.reg` is not a valid prefix, and `enable` answers `{ wasEnabled: false }`, `disable` returns and `isEnabled` answers `false` with no log and no run: the TS has a `FIXME` to tell the user and never does, so a Linux user whose prefix moved sees the overlay toggle do nothing. `getWinePrefixFolder` also has an unused `runner` parameter, and a game whose settings have no `wineVersion` makes the lookup read `.type` of `undefined`: the TS threw a `TypeError` out of `enable`, which the Rust op answers as the fixed `legendary_eos_enable:failed` (delta `eos-thrown-is-failed`). The Rust seam (`GameSettingsSource`) keeps the same three outcomes.

## Solution

Not part of the port. Once the 91.1 shell fills the settings seam, answer a declined prefix with a renderer notice (the shell owns notices) and treat a missing `wineVersion` as the default Wine rather than a failure. Update the three goldens and the replay in the same step.

## Decision

2026-12-09, operator (91.2 D-54): folded into 91.2, in the same EOS plan as the enabled-probe fix and the D-52 EOS
latest-version fix, landing before the live gate. The live Linux check stays with Phase 99.

## Resolution

2026-12-10, 91.2 plan 04, commits `cc6d57394` (declined prefix, delta `legendary-eos-declined-prefix-is-reported`) and
`2ff6cf770` (missing `wineVersion`, delta `legendary-eos-missing-wine-version-uses-the-default`). The panel's `enable`,
`disable` and `is_enabled` now log one fixed warning (no path) and raise one WARNING dialog through the UI seam
(`box.warning.eosPrefixNotReady`, English default); a launch asks quietly, since a first launch has no prefix yet. A game with no
`wineVersion` uses the default Wine from the settings seam (`default_wine_is_proton`, which the shell answers from the global
`wineVersion`) instead of answering `:failed`. The live Windows and Linux checks stay with Phase 99.
