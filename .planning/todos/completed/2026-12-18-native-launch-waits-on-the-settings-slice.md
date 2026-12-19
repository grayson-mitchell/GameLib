---
created: 2026-12-18
title: The native launch (98.2) must await the settings barrier before it reads settings
area: settings
severity: medium
platform: any
ready: code
files:
  - src-tauri/src/settings_native.rs
  - src-tauri/src/native_router.rs
---

## Problem

Since 98.1-07 and 98.1-17 every renderer settings write is native. `setSetting` is a send on the durable
`settings` slice worker, and `writeConfig` is an invoke that answers once it has written. A send is not
ordered against an invoke: a handler that reads settings can run before a `setSetting` the renderer sent
first has been applied.

The native settings reads close this with `settings_native::settings_barrier`, which queues a no-op behind
the sends on the slice and awaits it. `launch` is still served by the sidecar until 98.2, and the Rust
launch work it asks for reads settings with no barrier. A toggle flipped just before Play can therefore be
missed by that launch.

## What 98.2 must do

The native `launch` handler awaits `settings_native::settings_barrier(&ctx)` before it reads any global or
per-game setting. Add a test like `a_read_sent_after_a_set_answers_the_new_value`: send `setSetting` over a
slow slice worker, then launch, and assert the launch saw the new value.

## Resolution

Closed by 98.2-05, commit `d8f25a6ddd`: the shared launch body (`launch_native::run_launch`) waits on
`settings_barrier` before anything reads a setting. Its test landed in commit `9c7dbcab49`.
