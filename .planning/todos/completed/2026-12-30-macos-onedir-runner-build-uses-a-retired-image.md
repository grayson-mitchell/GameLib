---
created: 2026-12-30
title: "The macOS onedir runner build uses the retired macos-14 image, so it cannot run"
area: tooling
severity: minor
platform: any
ready: code
files:
  - .github/workflows/build-runners-onedir-macos.yml
  - meta/__tests__/runnersOnedirWorkflow.test.ts
---

## Problem

`build-runners-onedir-macos.yml` builds on `macos-14`. GitHub has retired that image: the macos-14 leg of "Build patched nile" (run 52660320408,
2026-12-30) was cancelled at once with "The configuration 'macos-14-arm64-us-default' is not supported". This workflow was not run itself, but it asks
for the same image. It is started by hand, only when a runner version changes, so nothing is broken until then.

## Next

Change the leg to `macos-15` (as `28a586a855` did for nile), with the header comment and the test that pins `{os: macos-14, arch: arm64}`.

## Progress

Fixed on 2026-12-31 in `ff5405e85b`: the leg, the comments and the test now say `macos-15`. The workflow was not dispatched, because a run
replaces the published runner archives; the first real run is at the next runner version change.
