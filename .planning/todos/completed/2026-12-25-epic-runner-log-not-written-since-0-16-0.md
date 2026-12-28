---
created: 2026-12-25
title: The Epic runner log (logs/runners/legendary.log) is no longer written
area: runners
severity: minor
platform: any
ready: code
files: []
resolved: 2026-12-29
resolution: "Quick 261229-c3i. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

99-20 Sitting W, item 46. On Windows `%LOCALAPPDATA%\GameLib\logs\runners\legendary.log` was last written 2026-12-07, and
`nile.log` the same day, although GameLib ran legendary and nile many times on 0.16.0 (installs, repair, status, list).
`gog.log` and `comet.log` are current. The 99-UAT items 46 and 48 tell the reader to look in the runner log, so a reader finds a
stale file and no error.

## Fix

Find where 0.16.0 writes the legendary and nile runner logs (if anywhere) and write them as GOG's are, or change the item text
and the docs to the per-game logs (`logs/games/<id>_legendary/*.log`). Check the Mac and Linux too.
