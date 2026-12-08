---
created: 2026-12-04T06:30:00.000Z
title: "steaminstall_shared_redist drops the per-component label the bottle runner showed as Installing X"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/ops.rs (steaminstall_shared_redist arm)
  - src-tauri/crates/gamelib-steaminstall/src/redist.rs (download_shared_redist_with on_component)
severity: minor
platform: any
ready: code
---

## Problem

`redist::download_shared_redist_with` takes an `on_component` callback that receives each component's label
(`<Family> <Version>`) before that depot's full download starts. The TS bottle runner used it for its "Installing X"
status line. The `steaminstall_shared_redist` rustInvoke op (90.1-19) passes a no-op callback. A rustInvoke call
answers once, and no channel yet carries a mid-call label back to the sidecar. So once the TS caller moves onto the op
(90.1-21 / 95), the status line will show only the start and the end of a redist download.

Not a D-18 quirk of the TS. It is a gap in the wiring that only the op's caller can close.

## Fix

When the caller moves onto the op, either send the label as a `Frontend::bus` event that the sidecar listens for (the
`steamInstallProgress` frame shape, with a shell-only event name), or emit the renderer status from Rust directly if the
label is only shown in the UI. Decide which in 90.1-21 or 95, whichever moves the bottle runner's caller.

## Resolution

Fixed in 95.1-16. The redist runner (`gamelib-steambridge` `redist::run`) now passes a real `on_component` to the download. Each component label is sent as a `gameStatusUpdate` `redist` frame with the label as `context`, through `frontend.emit` and `frontend.bus`, the same shape the per-entry frames use. That is the todo's second option: emit the renderer status from Rust directly. The `steaminstall_shared_redist` rustInvoke arm still passes its no-op, which is right: the bridge runner is the caller that shows the status line now, and it calls `download_shared_redist_with` in process. Held by `a_download_component_label_is_sent_as_a_redist_status_frame` in `redist/run.rs`.
