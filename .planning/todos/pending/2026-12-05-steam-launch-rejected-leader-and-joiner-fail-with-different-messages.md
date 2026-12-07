---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch: a rejected leader and its joiner fail with different messages"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (the flight's rejected end)
severity: minor
platform: any
ready: code
---

## Problem

The leader ends the flight with `{rejected: true}`; the joiner's error is "the leader's launch rejected (rejected)", so the same failure reads two ways. The Rust keeps it (D-18).

Source: 90.2-02 quirk 6; case `launch--error-joiner-sees-rejection`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Hand the joiner the leader's own error, and re-record the case.
