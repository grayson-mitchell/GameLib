---
created: 2026-12-05T12:00:00.000Z
title: "Steam install tail with no manifest writes no record but still starts the poll as a native hand-off"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (adoption_tail)
severity: minor
platform: any
ready: human
---

## Problem

No manifest at install end writes no record and no push, but still starts the delegated poll with `isNativeHandoff: true`. The Rust keeps it (D-18).

Source: 90.2-04 quirk 7; case `adoption--install-tail-no-manifest-no-record`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether a manifest-less end should poll at all; if not, skip it and re-record the case.

## Re-check 2026-12-08 (90.4-04): not in this phase

A behaviour decision, not a tidy-up. A missing manifest snapshot can be transient, and the delegated hand-off poll is the only follower of that install, so skipping it could leave an install unfollowed. Left pending: ready is now human.
