---
created: 2026-12-25
title: Pausing or removing the running download does not start the next one in the queue
area: downloads
severity: medium
platform: any
ready: code
files: []
---

## Problem

99-20 Sitting W, items 24 and 25. Empire Earth Gold Edition (GOG) was paused by hand with Trash Goblin (Epic) queued behind
it: Trash Goblin stayed waiting. Removing the paused Empire Earth from the queue did not start Trash Goblin either; it had to be
started by hand. A paused head of the queue blocks everything behind it until the user acts.

## Expected

Pausing or removing the running item starts the next waiting one (a paused item keeps its place but does not hold the queue).
Decide whether a resumed item then waits its turn or pre-empts.
