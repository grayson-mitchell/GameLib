---
created: 2026-12-27
title: An Amazon download that is stopped starts its half-finished files over, so large files can lose much progress
area: downloads
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-nile/src
---

## Problem

99-UAT item 64 on Linux, Caravan SandWitch (3.04 GB, 0.16.1 code). GameLib was closed at 4.37% (145 MB) and started again. The install went on by
itself, but `nile` gave the full 3.04 GB as the download size again and its progress began at 0%.

On disk, the six files that were complete before the stop (27 MB) kept their old times, so they were not fetched again. Every other file
had a time after the restart. The files in progress are named `*.patch`; about 120 MB of them seems to have been fetched twice. An Epic
download in the same check on another machine went on from where it was.

A game with files of many GB can lose much more. The jump back to 0% also looks like a full restart, which it is not.

## Next

Not confirmed in nile's source (v1.2.0): whether it can continue a `*.patch` file, and whether it can say what is already there. If not,
decide between a change in nile and only correcting the progress GameLib shows.
