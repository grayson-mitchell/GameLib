---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich leaves the metadata entry written when the apply reply is malformed"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (the metadata write before the apply)
severity: minor
platform: any
ready: code
---

## Problem

The store write comes before the library apply, and the mirror is not updated, so the metadata entry and the library entry disagree after a malformed apply reply. The Rust keeps the order (D-18).

Source: 90.2-04 quirk 16; case `enrich--fetch-apply-malformed-reply`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Apply first and write the metadata only on success (or roll it back); re-record the case.

## Resolution 2026-12-21: fixed in 90.5-08

Still real at 90.5-08 (D-06): `apply_enrichment` only logged a malformed reply. `merge_and_write` now rolls the metadata entry back by compare-and-set when the apply does not land (`MetadataWrite::roll_back`, over the new `Store::remove_if_unchanged` / `set_if_unchanged`): removed when there was none, the prior entry restored otherwise, untouched when another writer changed it. Apply-first was rejected because it conflicts with the compare-and-set write order. Case `enrich--fetch-apply-malformed-reply` re-recorded with a delta.
