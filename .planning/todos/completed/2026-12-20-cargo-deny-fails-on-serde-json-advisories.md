---
created: 2026-12-20
title: cargo-deny fails on three serde_json advisories
area: ci
severity: medium
platform: any
ready: code
files:
  - src-tauri/Cargo.lock
---

## Problem

The `Supply-chain audit` workflow is red (run on `26050b1473`): `cargo-deny` reports
RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659 against `serde_json` 1.0.151.

## Solution

`cargo update -p serde_json` in `src-tauri/`, to 1.0.157 or later (the highest fix version named).

## Done when

`cargo deny check advisories` passes and the workspace tests still pass.

## Resolution (2026-12-24)

`serde_json` is 1.0.157 since `8973634bc3` (99-14). `cargo deny check advisories` answers `advisories ok` on this Mac, and 99-14
recorded the workspace tests green on macOS.

Proved fixed 2026-12-24 on `8d15a868ca`: Supply-chain audit run 51430043909 passed, `cargo-deny` included.
