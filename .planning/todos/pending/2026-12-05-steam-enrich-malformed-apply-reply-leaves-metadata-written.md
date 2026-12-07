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
