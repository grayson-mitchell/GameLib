---
created: 2026-12-18
title: Frameless window cannot be dragged on macOS
area: ui
severity: medium
platform: macos
ready: live-gate
files:
  - src/preload/api/tauriWindowChrome.ts
  - src/frontend/components/UI/NavShell/index.scss
---

## Problem

Operator report, 2026-12-18, signed 0.15.6 (head 6482115cf2), during the 92.2 operator gate: "I cant drag the window around in
frameless window mode... not sure when this regression hit". Not part of Phase 92.2 and not scored by its gate.

## What is known

- The drag path under Tauri is `installDragRegionHandlers` / `resolveDragRegion` in `tauriWindowChrome.ts`, which calls
  `startDragging()`. `core:window:allow-start-dragging` is granted in `src-tauri/capabilities/default.json`.
- The boot log shows `#app` with `frameless macOverlayTitlebar` and the header with `NavShell__navbar`.
- `git log` on `tauriWindowChrome.ts` and `NavShell/index.scss` shows nothing newer than 2026-11-08.
- Cause not diagnosed. First good build unknown: 0.15.5 was not checked for this.

## Next

Check 0.15.5 and `pnpm tauri:dev` to bound the regression, then `/gsd-debug`: log what `resolveDragRegion` returns on a navbar
mousedown and whether `startDragging` rejects (`warn('startDragging', …)`).

## Closed 2026-12-30: no longer reproduces

The operator reports that dragging the frameless window works now. No code was changed for this todo, and the cause was never found:

- No commit after the reported build (6482115cf2) touches `startDragging` or a drag region.
- The main-window lookup fix of 2026-12-29 (`b11aab7f04`) is not the explanation. The drag command in tauri 2.11.5 uses `get_window`,
  which kept working after a store page was opened.

So it may be intermittent. If it comes back, note the version, the screen, and whether a store page had been opened, and look for a
`startDragging` warning in the log before restarting GameLib.
