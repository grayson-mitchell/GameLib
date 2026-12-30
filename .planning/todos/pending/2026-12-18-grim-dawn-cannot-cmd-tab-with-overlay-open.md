---
created: 2026-12-18T00:00:00.000Z
title: "Cannot Cmd+Tab out of Grim Dawn while the Steam overlay is open"
area: steam
severity: medium
platform: macos
ready: live-gate
---

## Problem

With the overlay open in Grim Dawn (219990, DRM route) Cmd+Tab does nothing; with it closed it works, and it works in Avernum 6 (TCP route) with the overlay open. The overlay input fix logs `applied=false reason=route` on the DRM route, a likely but untested cause.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.

## Status 2026-12-30

Fix built in quick `261230-cto`; the input-fix guess above was wrong (see its PLAN for the cause). Owed: the live check in
`.planning/quick/261230-cto-cmd-tab-with-steam-overlay-open/261230-cto-SUMMARY.md`. Close this todo when it passes.

Live 2026-12-30: Cmd+Tab with the overlay open passed in Raft (648800, bridge, DRM route), by the operator. Its wine log has no
`overlay_cmdtab switch`, so the displays were most likely not captured and the fix was not exercised. Grim Dawn also passed, but
from the bottled Steam install, which does not load the fix. Still owed: a game that captures the displays.
