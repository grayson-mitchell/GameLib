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
