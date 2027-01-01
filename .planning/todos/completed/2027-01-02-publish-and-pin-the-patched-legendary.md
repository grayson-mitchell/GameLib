---
created: 2027-01-02
title: 'Publish the patched legendary and pin its digests'
area: downloads
severity: medium
platform: any
ready: human
files:
  - meta/legendary/release.json
  - .github/workflows/build-patched-legendary.yml
---

## Problem

`meta/legendary/` holds a patch that lets an Epic download go on inside a part-written file and keeps the list of finished files after a full
disk (quick 270102-fij). Its five digests are null, so GameLib still ships upstream's legendary 0.21.0 and every pause still loses the file in
progress.

## Solution

Steps in `meta/legendary/README.md`, "Publish and switch":

1. Push `main`, then run the workflow "Build patched legendary" on it. It tests and builds on five platforms; Windows arm64, Linux and macOS are
   built there for the first time.
2. `python3 meta/legendary/build.py pin`, `pnpm download-helper-binaries`, commit `release.json`.
3. Live check C10 in `.planning/LIVE-CHECKS.md`.

## Done 2027-01-02 (`47ed8921ca`)

Published by run 53210690968, 12 of 12 tests on each of the five platforms, and pinned. Live check C10 is a row in `LIVE-CHECKS.md`.
