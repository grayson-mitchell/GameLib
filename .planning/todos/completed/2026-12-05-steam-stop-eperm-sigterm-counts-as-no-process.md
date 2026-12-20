---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop treats a pid that refuses SIGTERM with EPERM as no process"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
severity: minor
platform: any
ready: code
---

## Problem

A pid that refuses SIGTERM with EPERM is logged and Stop is otherwise a no-op answering `no-process`; when the watch has not shown, no `done` is sent. A game GameLib cannot signal reads as not running. The Rust keeps it (D-18).

Source: 90.2-03 quirk 3; case `stop--posix-eperm-term-only-pid-no-process`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Answer a distinct `not-permitted` outcome the renderer can explain; re-record the case.
