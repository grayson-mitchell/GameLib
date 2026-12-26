---
created: 2026-12-22T00:00:00Z
title: Prove the release needle step with a dry-run dispatch on the Linux runner
area: ci
severity: minor
platform: any
ready: human
files:
  - .github/workflows/release-tauri.yml
  - meta/__tests__/releaseNeedlesWorkflow.test.ts
---

## Problem

Plan 98.5-23 added the step "Prove the dev secret vault is not in the release binary" to the release workflow (review warning
WR-02, RET-04). It runs on the ubuntu-22.04 leg after tauri-action: it builds a debug `gamelib-shell` as the control and runs
`meta/releaseNeedles.cjs --release src-tauri/target/release/gamelib-shell --control src-tauri/target/debug/gamelib-shell`.

The step has never run on the Linux runner. The wiring test pins its place and arguments, and the script was shown on real macOS
binaries to pass the packaged shell and fail the control, but nothing has run the step itself.

## What to do

Dispatch the workflow by hand (`workflow_dispatch`, which takes the workflow's own `GAMELIB_DRY_RUN` path and creates no release) and
check two things on the ubuntu leg:

- the step is green once;
- the debug control build fits the step's 45 minute bound, and the whole job fits the 60 minute bound the workflow documents.

If the step exits 2 on Linux, the control lacks a needle there: the needle list or the control build is wrong, not the check. If it
exits 1, a release binary carries the dev vault and that is a real defect to fix before release.

Nothing in plan 98.5-23 pushes or dispatches; this is for a person.

## Result

The release runs of Phase 99 ran the step on the ubuntu-22.04 runner. They were tag pushes, not the dry-run dispatch asked for
above, and they run the same step. Run 51932770899, job 160721572964 (2026-12-26 UTC): the step is green, 3 min 23 s of its 45
minute bound, the whole job 16 min of 60. The release binary held none of the needles and the debug control did. Run
51753097060 printed the same.

closed by Phase 99: run 51932770899, 2026-12-27
