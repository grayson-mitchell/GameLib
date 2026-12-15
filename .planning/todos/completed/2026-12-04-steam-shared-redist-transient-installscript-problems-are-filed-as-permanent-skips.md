---
created: 2026-12-03T16:18:47.000Z
title: "Steam shared-redist files a transient installscript problem under skipped, which stops retries for good"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/redist.rs (land_depot)
severity: minor
platform: any
ready: code
---

## Problem

Three outcomes of a shared-redist depot are filed under `skipped`, and the bottle runner settles its ledger for a
skipped depot permanently:

- the manifest summary names two installscripts (`redist--skip-two-installscripts`);
- it names one whose path escapes the cache root (`redist--skip-unsafe-installscript-path`);
- the one it names does not parse (`redist--skip-installscript-does-not-parse`).

Each of these can come from a bad or half-published manifest that Steam later fixes. Filed as a policy skip, a
transient problem stops retries for good, so the game never gets that redistributable.

The goldens above (recorded by 90.1-08) pin the TS behaviour. 90.1-18 copied it in Rust (D-18).

## Fix

File a manifest-shaped problem under `failed` (retry next launch), and keep `skipped` for the policy decision alone (a
kind `other` that was not opted in). An unsafe path can stay a skip if it is judged hostile rather than transient.
Decide that, then re-record the three goldens in the same change.

## Resolution

Closed by 95.1-04 (2026-12-09). A depot whose manifest names two installscripts, and one whose installscript does not
parse, is now filed under `failed`, so the next launch retries it. An installscript path that escapes the cache root
stays under `skipped` (A10 decided: hostile, not transient). The two changed outcomes are documented deltas in
`gamelib-steaminstall/tests/fixtures/golden/redist/deltas.json`, derived from the recordings by the replay; no golden
file was hand-edited.
