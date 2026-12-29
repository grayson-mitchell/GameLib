---
created: 2026-12-18T00:00:00.000Z
title: "Demo-status probe read outcome=nonzero-exit code=null on the first Play after a restart"
area: steam
severity: minor
platform: macos
ready: code
---

## Problem

206060, first Play after a GameLib restart: `outcome=nonzero-exit code=null`. The game started and attached normally. Not investigated.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.

## Resolution

Closed 2026-12-29 by `2f36fdb217`. CrossOver did not fail. Opening the game page starts a `wine --demo-status` probe, and pressing Play while it
runs cancels it on purpose (97.3 gate G1, `hold_page_probes`). The log called that cancelled run `nonzero-exit code=null`. The launch's own
probe is a separate run.

Evidence: the gate log of the same evening shows the pattern for 206060 at 22:25:10, one second after Play: `outcome=nonzero-exit code=null
stderr= stdout=Standard version elapsedMs=1822` (longer than the launch itself had run, so the page's probe), then the launch's own probe
`outcome=ok status=licensed`. The log of the 22:57:36 run was not kept, so that it was the same thing is inferred from the matching line.

The line now reads `outcome=cancelled`. A probe cancelled by a quit is also no longer retried and counts as inconclusive. Covered by
`page_probe_hold.rs`, which failed with the logged line before the fix. Not run live.
