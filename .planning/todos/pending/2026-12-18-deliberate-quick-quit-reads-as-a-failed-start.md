---
created: 2026-12-18T00:00:00.000Z
title: "Quitting a game yourself within seconds shows failure notices"
area: steam
severity: medium
platform: macos
ready: code
---

## Problem

Two notices judge only by run length: "probably needs the Steam app" after a without-Steam run under 15 s, and "Game closed soon after starting" (`overlay-exit-abnormal`) after a run under 30 s. Both fired after the operator quit from the game's own menu.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.
