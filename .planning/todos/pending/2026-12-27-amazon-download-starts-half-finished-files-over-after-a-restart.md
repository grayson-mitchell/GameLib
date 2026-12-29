---
created: 2026-12-27
title: An Amazon download that is stopped starts its half-finished files over, so large files can lose much progress
area: downloads
severity: minor
platform: any
ready: human
files:
  - meta/nile/
  - .github/workflows/build-patched-nile.yml
---

## Problem

99-UAT item 64 on Linux, Caravan SandWitch (3.04 GB, 0.16.1 code). GameLib was closed at 4.37% (145 MB) and started again. The install went on by
itself, but `nile` gave the full 3.04 GB as the download size again and its progress began at 0%.

On disk, the six files that were complete before the stop (27 MB) kept their old times, so they were not fetched again. Every other file
had a time after the restart. The files in progress are named `*.patch`; about 120 MB of them seems to have been fetched twice. An Epic
download in the same check on another machine went on from where it was.

A game with files of many GB can lose much more. The jump back to 0% also looks like a full restart, which it is not.

## Next

**Confirmed in nile v1.2.0:** it deletes every `*.patch` file and fetches from byte 0, and it never counts files that are already there. Upstream's main does
the same. The user chose to patch nile ourselves. The patch, its tests, the build for four platforms and the switch are in `meta/nile/` (quick 261229-nkb).
GameLib still ships upstream's nile, so no user has the fix yet.

**What is left**

1. Push main, then start "Build patched nile" on GitHub (Actions, branch main). It builds nile for Linux x64, Linux arm64, Windows x64 and macOS and
   publishes the pre-release `nile-v1.2.0-gamelib.1`. The Linux and Windows builds have never run.
2. `python3 meta/nile/build.py pin`, then `pnpm download-helper-binaries`, then commit `meta/nile/release.json`. That is the switch.
3. Live check, signed in to Amazon: install a game of a few GB, close GameLib in the middle of a large file, start it again. Right: the percentage is
   near where it was within seconds (longer for a large game, because nile first checks the finished files), the half-finished file keeps growing from its
   size, the install ends at 100% and Verify finds no damage.
4. **Not known yet:** whether Amazon's server continues a file at all (HTTP Range). If it does not, half-finished files still start over and only
   the progress is better. A `*.patch` file that shrinks to 0 after the restart shows that.

Not changed: nile asks for free space for the whole game also when most of it is on disk, so a resume on a nearly full disk can be refused.
