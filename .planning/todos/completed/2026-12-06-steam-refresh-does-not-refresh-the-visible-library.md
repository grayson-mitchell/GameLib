---
created: 2026-12-05T19:20:00.000Z
title: "Steam Refresh never visibly refreshes the library; changes show only after navigating away or restarting"
area: steam
files:
  - src/frontend (the library view's Refresh handler and the store that feeds it)
  - src-tauri/crates/gamelib-steamlib (the Rust Refresh op and its library-changed event)
severity: major
platform: any
ready: live-gate
resolved: 90.2-39 live gate on signed v0.15.1, 2026-12-06: item 5 passed (Refresh mid-install left the install in progress; the not-installed half was shown before Refresh by the follower path)
---

## Problem

Reported by the operator during the 90.2-29 live gate on the signed v0.15.0 (`90.2-HUMAN-UAT.md` `## Cross-cutting
findings`, gap G-90.2-X-REFRESH): pressing Refresh in GameLib has **never** visibly refreshed anything. Changes appear
only after navigating away and back, or after a restart.

It weakens every "press Refresh" check of the gate: item 1's "the install state survives the Refresh" (the download kept
going, but whether the Refresh landed was not visible), item 2's "the badge stays cleared after Refresh" and its stale
"update available" (see `2026-12-06-steam-update-available-stays-stale-until-restart.md`), and item 4's "state follows
what Mac Steam does".

## Fix

Trace one explicit Refresh end to end in a dev build: the button, the Rust Refresh op (D-24), the event or reply it
sends when the library changes, and whether the library view re-reads its store on it. The view should re-render from
the refreshed data without navigation. Add a test that a Refresh which changes an entry re-renders it, then re-check
on a signed build.
