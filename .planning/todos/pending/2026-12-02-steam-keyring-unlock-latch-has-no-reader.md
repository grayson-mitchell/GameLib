---
created: 2026-12-02T05:10:00.000Z
title: "Steam auth trigger: the keyring unlock latch (is_unlocked / isSteamAuthUnlocked) has no production reader"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/trigger.rs (AuthTriggerState::is_unlocked, the latch in note and reset)
  - src/backend/storeManagers/steam/authTrigger.ts (isSteamAuthUnlocked: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

`AuthTriggerState::is_unlocked` (TS `isSteamAuthUnlocked`) and the sticky latch behind it have no production
reader. Phase 54 stopped the latch deciding whether an automatic refresh may log on (only the one-shot grant does),
and nothing else asks it. The boot probe still notes `boot-probe` and unlocks it, and `reset` still relocks it, but
the answer reaches no decision. It is ported to Rust for parity per D-18 (RESEARCH Headline 9), pinned by
`golden/trigger` (`trigger--boot-probe-unlocks-and-stays-unlocked`, `trigger--reset-relocks-latch` and the
`note-*-unlocks` cases).

A second oddity rides with it: `current_label()` follows the most recent note, so after an unlock it can read
`startup` or a later trigger, while the type doc says it returns the trigger that unlocked the gate. Only a log
label is affected (`trigger--grant-survives-a-later-startup-note`).

## Why it is parked

Nothing reads it, so nothing is wrong at runtime, and the goldens pin the latch and the label as recorded.
Removing the latch changes the `unlocked` member of every recorded trigger and probe result (102 in golden/trigger).

## If it ever matters

Either delete the latch (and the `unlocked` field in the trigger and probe goldens, re-recorded from the TS first),
or give it a reader again. If the label is meant to say what unlocked the gate, store that trigger separately from
the most recent one.
