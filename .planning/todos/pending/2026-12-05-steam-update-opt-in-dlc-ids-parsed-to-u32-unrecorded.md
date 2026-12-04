---
created: 2026-12-05T12:00:00.000Z
title: "Steam update route parses opt-in DLC ids to u32 and dedupes them, unlike the TS, with no golden case"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/update_route.rs (the opt-in DLC list)
severity: minor
platform: any
ready: code
---

## Problem

The Rust update route keeps opt-in DLC ids that are ASCII digits fitting a u32, deduplicated in order (the TS Set). Two cases diverge from the TS and neither was recorded: a digit id above u32 is dropped where the TS kept it, and a `steamOptInDlc` that is not a list answers the generic error where the TS threw. D-18: recorded here, not changed.

Source: 90.2-18 key decision; unrecorded (only `update--opt-in-dlc-bridge-drops-non-digit-ids` is recorded). Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Record golden cases for both edges (an id past u32; a non-list setting) against the Rust behaviour, or rule the TS behaviour back in. The renderer copy for the generic error is the open question.
