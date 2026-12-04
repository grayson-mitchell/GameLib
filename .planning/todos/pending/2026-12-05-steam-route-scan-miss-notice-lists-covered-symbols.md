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
