---
created: 2026-12-05T12:00:00.000Z
title: "Steam route scan-miss notice lists covered symbols beside the uncovered one that fired it"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (the row-7 scan-miss notice)
severity: minor
platform: any
ready: code
---

## Problem

The row fires because at least one symbol is uncovered, but `missingSymbols` is the whole scan list in scan order, so the notice names symbols the shim handles. The Rust port keeps it (D-18).

Source: 90.2-01 quirk 3; case `route--row7-scan-miss-order-kept`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Name only the uncovered symbols in the notice payload (keep scan order), and re-record the case.

## Resolution 2026-12-21: fixed in 90.5-09

Re-checked first (D-06): the `missing` binding in `route.rs` still cloned the whole stored miss list for a scan miss.
It is now `uncovered(s.arch, &s.missing_symbols)`, so rows 5, 6 and 7 name only the symbols the shim still lacks, in scan
order (row 5 reuses the binding; its answer is unchanged). The golden `route--row7-scan-miss-order-kept` is derived from
its recording in `golden_route.rs` (the recorded list through `uncovered`) with a `route/deltas.json` entry.
