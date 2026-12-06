---
created: 2026-12-03T11:00:00.000Z
title: "Steam notSignedIn depot error copy is looked up under a namespaced key unlike every sibling"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/errors.rs (NOT_SIGNED_IN)
  - src/backend/storeManagers/steam/depotErrors.ts (classifyDepotError)
severity: minor
platform: any
ready: code
status: "CLOSED 2026-12-06 as accepted trivia: one copy key is namespaced where its siblings are bare; the rendered text is the same with a catalog loaded. Reopen if it ever causes a real problem."
---

## Problem

`classifyDepotError` looks the refused-lease copy up as `gamelib:steam.download.error.notSignedIn`, while the
depotBlocked, depotUnavailable, diskFull, unsafePath and verifyFailed copies use bare `steam.download.error.*` keys. With
no catalog loaded the rendered strings differ in shape (`install_job--lease-refused` records the namespaced key as the
error), and a reader cannot tell from the key which namespace a copy lives in.

Recorded by the 90.1-04 oracle (`install_job--lease-refused`) and copied as recorded by 90.1-11 (`errors.rs`
`NOT_SIGNED_IN`) and replayed by 90.1-12 (D-18).

## Fix

Pick one convention for the depot error keys (all namespaced, or all bare in the default namespace), move the catalog
entries to match in every locale, and re-record golden/errors and the lease-refused cases.
