---
created: 2026-12-27
title: The update fixes from the phase 99 review have never run live, check them before and at the next release
area: packaging
severity: medium
platform: any
ready: blocked
files:
  - src-tauri/src/app_update_native.rs
  - src-tauri/src/links_native.rs
  - .github/workflows/release-tauri.yml
  - .github/workflows/promote-updater-feed.yml
  - .planning/phases/99-sidecar-deletion/release-check.cjs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

The review fixes `5a7914d76a` to `b08e7d8e4a` landed after 0.16.1 was published. Unit tests and CI are green on all three systems, but no
fix has run live. CR-01 and WR-04 add reasons to refuse an update, so a mistake there would stop automatic updates without a message.

## Solution

1. Before the next release: 99-UAT items 96 (Mac) and 97 (Linux), with a test build that calls itself 0.7.9.
2. At the next release: 99-UAT items 98 (marks and feed) and 99 (a link start on the Mac).
3. Before using `release-check.cjs` again: it expects 8 release files, and the three `checks-passed-<platform>.txt` marks make it 11.

## Progress

- 2026-12-31: item 96 (Mac) passed; see 99-UAT.md.
- 2026-12-31: `release-check.cjs` expects the 11 files (`4530790a71`). Step 3 is done.
- Open: item 97 (Linux) before the next release, items 98 and 99 at the next release.
- 2026-12-31: `ready: blocked`, because nothing is left to do on this Mac until the next release. Item 97 can be run on the Linux machine at any time.
- 2026-12-31: item 97 (Linux) passed on Pop!_OS 24.04; see 99-UAT.md. Fedora was not tried. Only items 98 and 99 are left, at the next release.
