---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct launch trusts a cached verdict whose binary has vanished until the launch refuses it"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (the v4 cache hit and the launch)
severity: minor
platform: any
ready: code
---

## Problem

A v4 hit whose binary has since vanished applies; only the launch refuses it, and that refusal sends no frame, only the failed notice. The Rust keeps it (D-18).

Source: 90.2-03 quirk 11 (kept by 90.2-12); case `dl--launch-cached-binary-missing-refused`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Check the cached binary still exists on a cache hit and recompute when it does not; re-record the case.
