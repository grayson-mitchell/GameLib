---
created: 2026-12-17T10:27:03Z
title: Show "Installed" size on the install screen when install files already exist
area: ui
severity: minor
platform: any
ready: code
files: []
---

## Problem

The install screen shows a download size and an install size. When the game already has
install files of any kind on disk (a paused, cancelled or interrupted install whose files
were kept), nothing says so, so reinstalling looks like starting from scratch.

Raised by the user during Phase 93 UAT test 1: after stopping an Alan Wake (GOG) download
with 2.3 GB on disk, clicking Install again looked like a fresh download.

## Solution

Add an "Installed" figure next to download size and install size, showing how much is
already on disk for this game. It should appear if there are install files of any kind,
including partial ones.

Related: UAT gap G-93-1 in `.planning/phases/93-download-manager/93-UAT.md` (resumed GOG
download displays 0%).
