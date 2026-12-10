---
created: 2026-11-29T22:00:00.000Z
title: "An empty releaseInfo is skipped as a mobile-only title, and a release with no platform is kept"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:603-612 (releaseInfo.every)
  - src-tauri/crates/gamelib-legendary/src/disk/metadata.rs (only_mobile, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--mobile-empty-release-info-skipped.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--release-info-without-platform-warns.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). `[].every(...)` is true, so a title with an empty
`releaseInfo` is dropped as if it were Android or iOS only. A title whose first release has no `platform` is kept, with
a "No platforms info" warning, and is not Mac native unless it is installed.

## Solution

Not part of the port. Decide what an empty or platform-less release means for a desktop library, and say so in the
skip condition.

## Resolution 2026-12-11

Fixed in 668fba36ea (91.2-21, D-48 C): `metadata::only_mobile` skips a title only when it has at least one release and every release names a non-empty list of mobile platforms (iOS, Android). An empty `releaseInfo`, a release with no `platform` (still logged `No platforms info`) and a release with an empty platform list keep the title, so no desktop title is dropped for missing release data. Delta key legendary-library-mobile-only-needs-a-mobile-release.
