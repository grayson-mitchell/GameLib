---
created: 2026-12-04T11:30:00.000Z
title: "Steam update prompt offers Update now when the update is already queued and the queue is paused"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/update.rs (update_prompt_plan, update_prompt_answer)
  - src/backend/storeManagers/steam/updateLaunchPrompt.ts (the queue add, until 90.2)
severity: minor
platform: any
ready: code
---

## Problem

If an update for a bridge game is already queued and the download queue is paused, Play still shows the update
prompt with "Update now". `update_prompt_plan` returns `ask`, because the queued-update block applies only while the
queue runs. If the user then picks Update now, `update_prompt_answer` returns `queue-update`, and the TS caller calls
`addToQueue` for a second `update` element for the same app. Whether the download manager drops the duplicate is not
pinned.

The TypeScript `gateBridgeLaunchOnUpdate` did the same (`update_detect--prompt-update-queued-queue-paused`, recorded
by the 90.1-07 oracle with answer 0). 90.1-14 copied it as recorded (D-18).

## Fix

When the update is already queued, pick one fix:

- the plan says so, and the dialog's Update now resumes the queue instead of adding to it; or
- the answer returns a kind that tells the caller not to add a second element.

Pin the chosen behaviour with an Update now case for a paused queue.

## Resolution 2026-12-06: fixed in 90.3-02

`update_prompt_plan` now answers an abort-notice for any queued update, not only while the queue runs: a running
queue keeps `gamelib:steam.update.prompt.queued`, a paused one answers the new `gamelib:steam.update.prompt.queuedPaused`
("Resume downloads to update it, or remove it from the queue"). The TS gate (`bridgeLaunchUpdateGate.ts`) shows any
abort-notice and returns `abort` without reaching the queue, so Update now can no longer add a second element for the
same app. The queue-paused golden is amended (with a `deltas.json` line); the queue-running one is unchanged. The
catalogue entry lands in 90.3-08 (the inline default works until then). Fix commit `74ac6d682`.
