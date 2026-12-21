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

## Resolution 2026-12-21: fixed in 90.5-09

Claude's discretion: keep the Rust behaviour (Steam ids are u32, so an id past u32 is dropped; a non-list
`steamOptInDlc` fails closed with the generic install error) and pin both edges. Re-checked first (D-06): neither edge
had a golden. New cases `update--opt-in-dlc-bridge-id-past-u32-dropped` (`["900301","4294967296","900305"]` reaches
`bridge-update` as `["900301","900305"]`) and `update--opt-in-dlc-not-a-list` (the string `"900301"` answers the generic
error, no terminal), each with an `update_route/deltas.json` line saying it has no TypeScript recording. `MANIFEST.json`
count 19 -> 21. `opt_in_dlc_ids` and the generic error copy are unchanged.
