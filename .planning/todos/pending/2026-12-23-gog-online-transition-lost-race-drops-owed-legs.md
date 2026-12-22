---
created: 2026-12-23T12:00:00.000Z
title: "GOG's online legs stay owed for the whole boot when the boot task's transition loses the single-slot race"
area: gog
files:
  - src-tauri/src/gog_dispatch.rs (online_transition, start_online_transition, the gate's begin() and record_boot)
  - src-tauri/src/gog_dispatch.rs (test gog_dispatch_a_second_transition_while_one_runs_starts_nothing, which asserts the drop)
severity: medium
platform: any
ready: code
---

## Problem

From 92.1-REVIEW WR-01, validated open in 92.1-VALIDATION (Manual-Only). The online legs (manifest restore, redist check, user
reconcile) run only through `online_transition`, guarded by the single `running` slot (`gate.begin()`). A second request while
one runs starts nothing and is not remembered.

Interleaving: the init reads offline and returns `legs: None`; the monitor flips online and `on_online_transition()` fires while
the gate is still `Legs::Pending`, so that transition runs only `presence::on_online` and holds the slot; `boot_with` then
records `Legs::Owed`, calls `start_online_transition`, `begin()` returns false and the call is dropped. Nothing re-checks
`Legs::Owed` when the running transition ends, so the legs stay owed until the next offline-to-online flip, possibly never.

## Fix

Have the end of a transition re-check the gate: either look at `legs == Owed && is_online()` in `RunningSlot::drop` and start one
more pass, or record a `again` flag in `begin()` that the finish consumes. Add a test that drives this exact interleaving and
asserts the legs run once; the existing "a second transition while one runs starts nothing" test must keep passing for the
presence-only case.

## Done when

A test reproduces the interleaving red before the fix and green after, and `cargo test --bin gamelib-shell gog_dispatch` is green.
