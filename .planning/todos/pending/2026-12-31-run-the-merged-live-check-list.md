---
created: 2026-12-31
title: "Run the merged live-check list"
area: testing
severity: medium
platform: any
ready: live-gate
files:
  - .planning/LIVE-CHECKS.md
---

## Problem

The fixes since 2026-12-27 pass automated tests, but most have not run in the app, least of all on Windows and Linux. Their checks were
spread over 21 todos that repeated each other. They are now rows of `.planning/LIVE-CHECKS.md`.

## Solution

1. Build a small test runner: fills a disk, cuts the network, plants test data, and compares logs, manifests and processes.
2. Try a way to drive the app from a script, in debug builds only, on one check. Unproven. If it fails, the operator clicks and the script checks.
3. Agree with the operator on the games to use, freeze one commit, and run the list per system, Windows first.
4. Fix failures as one batch and run only their rows again.

## Done when

No cell of the list says `open`, apart from the release rows and what waits for something not at hand.
