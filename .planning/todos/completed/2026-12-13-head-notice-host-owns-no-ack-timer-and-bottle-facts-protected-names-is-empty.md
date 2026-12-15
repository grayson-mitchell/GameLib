---
created: 2026-12-13T12:00:00.000Z
title: "HeadNoticeHost owns no 15 s display-ack timer, and bottle_facts_of's protectedNames is empty"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs (HeadNoticeHost :1033-1037, bottle_facts_of :816-838)
severity: minor
platform: any
ready: code
---

## Problem

Two shell facts the dark head leaves for the cutover:

1. `HeadNoticeHost` holds a display ack's settle until the renderer confirms it (`confirm`) or the caller's timer runs
   out (`expire`), but the 15 s timer is not in the crate: a timer is a task, and a task belongs to the shell's runtime
   with a `gamelib_core::shutdown::global()` registrant. Nothing calls `expire` until the shell does.
2. `bottle_facts_of` builds the bottle facts the launch op takes with `protected_names: Vec::new()`. The TypeScript
   passed the names of bottles the user's other games use, which the per-game bottle guard refuses to treat as the
   bridge's own.

## Fix

97.3 owns both: the shell starts the 15 s timer per ack and calls `expire` (bounded, registered, unref-style shutdown
contract), and the shell fills `protected_names` from the settings it already reads.

## Resolution (2026-12-15)

Both halves are closed. Protected names: 97.3-03. Ack half: 97.3-05 (`head:` ack ids, `HostEffects.start_ack_timer`, the registered 15 s
`start_head_ack_timer` task, and the `steambridge_dialog_displayed` channel from the renderer's `dialogDisplayed` echo through
`HeadNoticeHost::confirm_now`). 97.3-07 does the wiring (`set_head_notice_host`, `start_ack_timer: Arc::new(start_head_ack_timer)`).
