---
created: 2026-12-02T06:10:00.000Z
title: "An EOS overlay install whose probe prints no `Download size:` line sends no progress at all, and a cancelled or failed install still ends `done`"
area: legendary
files:
  - src/backend/storeManagers/legendary/eos_overlay/eos_overlay.ts:107-166 (install)
  - src-tauri/crates/gamelib-legendary/src/eos.rs (install)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--install--macos-probe-without-a-size-line.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--install--macos-aborted-during-the-install-run.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--install--macos-install-error-is-returned.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-22: `eos::install` ends with the status it had: `canceled` for a `-y` run ended from outside, `error` for a run that failed (the answer is still its error text) and `done` only for an install that finished; a probe that printed no `Download size:` line stops the install there (no `-y` run, no size set, status `error`, the probe's own error text or the fixed `Could not read the EOS Overlay install size`). The three goldens replay under the named delta `eos-install-ends-with-the-status-it-had` in golden/eos/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-10 eos golden (D-20 candidates 6 and 7), copied by 91-17 (D-15). A probe that never prints `Download size:` is not aborted and leaves the size at 0, so the percent is never a number and the `-y` run is silent until `done`. An abort during the `-y` run returns no error and a failing run returns its error text, and both still send `gameStatusUpdate` `done`: the renderer cannot tell a finished overlay install from a cancelled or failed one, and a probe that is not aborted runs legendary's `eos-overlay install` (no `-y`) to its end.

## Solution

Not part of the port. Send `error` (or `abort`) as the final status, and treat a probe with no size line as a failure to read the size rather than going on. Update the three goldens and the replay.
