---
created: 2026-12-27
title: An Amazon download that is stopped starts its half-finished files over, so large files can lose much progress
area: downloads
severity: minor
platform: any
ready: live-gate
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

**Published and switched on, 2026-12-30.** "Build patched nile" run 52661076251 built all four platforms, and its tests passed on each. The pre-release
is `nile-v1.2.0-gamelib.1`, and its digests are pinned in `meta/nile/release.json`. The first run had failed before any build (long paths in the
Windows checkout, retired macos-14 image; fixed in `28a586a855`). Releases up to 0.16.1 have the old nile, so users get the fix with the next release.

## Closed 2026-12-30: live check passed

Squirrel with a Gun (3.33 GB) on macOS, `pnpm tauri:dev`, stopped twice inside `pakchunk0-Windows.ucas` (3.2 GB):

- **Amazon's server continues a file (HTTP Range).** The second run wrote about 267 MiB and the `*.patch` file was then 927 MiB, so it had kept the
  bytes from before the stop.
- **Progress:** the restarts opened at 29.31% and, after a stop at 36.70%, at 37.60%, each in the first second.
- **Result:** 100%, no `*.patch` file left, 3572617539 bytes on disk as nile expected. The first 971546684 bytes of the finished file have the same
  sha256 as the half-finished file had. Verify found no damage.

Not live-checked on Linux or Windows; there the patched nile passed its tests in the build.

Not changed: nile asks for free space for the whole game also when most of it is on disk, so a resume on a nearly full disk can be refused.
