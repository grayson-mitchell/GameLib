---
created: 2026-12-18T00:00:00.000Z
title: "A second Winecfg press opens a second winecfg window"
area: steam
severity: minor
platform: macos
ready: code
resolved: 2026-12-29
resolution: "A game has one winecfg at a time: while its first is open or still opening, another press starts nothing (guard in gamelib-wine call_tool, and in the Tools button). Not run live."
---

## Problem

Nothing stops a second Winecfg while the first is open or still opening; two presses 16 s apart opened two windows.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.
