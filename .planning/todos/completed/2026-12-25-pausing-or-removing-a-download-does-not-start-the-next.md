---
created: 2026-12-25
title: Pausing or removing the running download does not start the next one in the queue
area: downloads
severity: medium
platform: any
ready: code
files: []
resolved: '2026-12-27, quick 261227-hqe: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Operator decision (2026-12-27)

Pausing or removing the running download starts the next waiting one. A resumed download waits its turn; it does not pre-empt.

## Problem

99-20 Sitting W, items 24 and 25. Empire Earth Gold Edition (GOG) was paused by hand with Trash Goblin (Epic) queued behind
it: Trash Goblin stayed waiting. Removing the paused Empire Earth from the queue did not start Trash Goblin either; it had to be
started by hand. A paused head of the queue blocks everything behind it until the user acts.

## Expected

Pausing or removing the running item starts the next waiting one (a paused item keeps its place but does not hold the queue).
Decide whether a resumed item then waits its turn or pre-empts.
