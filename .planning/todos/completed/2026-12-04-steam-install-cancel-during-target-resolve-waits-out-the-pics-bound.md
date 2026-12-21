---
created: 2026-12-04T12:00:00.000Z
title: "Steam install cancelled during the target resolve waits for the PICS reads to time out before it stops"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/install.rs (run_native)
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (fetch_installdir)
severity: minor
platform: any
ready: code
---

## Problem

The native install checks for a cancel only after `resolve_steam_install_target` returns. If the anonymous PICS read
for the installdir hangs, a cancel issued meanwhile is honoured only when that read times out (25 s), and a public-only
answer can add a second bounded read on the open session. The Cancel button looks dead for that long.

The TypeScript did the same (`install_flow--abort-during-target-resolve`, recorded by the 90.1-05 oracle: the abort is
checked after `resolveSteamInstallTarget`, under an outer bound of 2 x 25 s). 90.1-15 copied the check point (D-18);
the Rust drops the outer bound because each read is bounded on its own.

## Fix

Pass the run's `CancelToken` into the target resolve and race each PICS read against it (the CM port would need a
cancellable read, or the read could run on a helper thread the resolve stops waiting for). Pin it with a
`single_flight.rs` case whose target read never answers.

## Resolution 2026-12-21: fixed in 90.5-02

Re-checked first (D-06): `run_native` checked `slot.is_aborted()` only after `resolve_steam_install_target` returned,
so a cancel waited out the PICS read bound.

`install.rs` `resolve_target_or_cancel` runs the resolve on a thread named `steaminstall-target-<appId>` and waits for
its reply or the slot's cancel (listener registered before `is_cancelled`; a reply wins a tie). A cancel answers
`abort` at once; the abandoned read ends on its own bound and holds no shutdown registrant. A thread that cannot start
falls back to the inline resolve. `tests/single_flight.rs` `cancel_during_a_target_read_that_never_answers` parks the
read for good and asserts the install aborts well inside 2 s with no job and no breadcrumb. The golden
`install_flow--abort-during-target-resolve` replays unchanged.
