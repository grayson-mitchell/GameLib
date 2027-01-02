---
created: 2027-01-02
title: 'Publish the patched gogdl and pin its digests'
area: downloads
severity: medium
platform: any
ready: human
files:
  - meta/gogdl/release.json
  - .github/workflows/build-patched-gogdl.yml
---

## Problem

`meta/gogdl/` holds a patch that lets a GOG download go on inside a part-written file (quick 270102-iwh). Its five digests are null, so GameLib
still ships upstream's gogdl 1.4.1 and every pause still loses the file in progress.

## Solution

Steps in `meta/gogdl/README.md`, "Publish and switch":

1. Push `main`, then run the workflow "Build patched gogdl" on it. It tests and builds on five platforms; Windows arm64, Linux and macOS are built
   there for the first time.
2. `python3 meta/gogdl/build.py pin`, `pnpm download-helper-binaries`, commit `release.json`.
3. Live check C11 in `.planning/LIVE-CHECKS.md`.

This also gives macOS gogdl 1.4.1, so `2027-01-01-build-gogdl-1-4-1-for-macos.md` then only needs its step 3.

## Done 2027-01-02 (`444736622c`)

Published by run 53228865421, 20 of 20 tests on each of the five platforms, and pinned. Live check C11 is a row in `LIVE-CHECKS.md`.
