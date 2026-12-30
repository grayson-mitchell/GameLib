---
created: 2026-12-30
title: Verify announces its result in different places depending on how it ended
area: ui
severity: minor
platform: any
ready: human
files:
  - src-tauri/crates/gamelib-app/src/repair.rs
  - src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx
  - src/frontend/state/ActionOutcomeNotice.ts
  - src/frontend/components/UI/ActionOutcomeNotice/index.tsx
---

## Problem

Noticed by the operator on macOS on 2026-12-30, during the checks of batch 261227-hqd: a Verify that worked shows an
in-app message, a Verify that failed shows a system notification. What the code does today:

| How it ended                       | System notification | In-app message | Text in the Version row |
| ---------------------------------- | ------------------- | -------------- | ----------------------- |
| Verified, repaired or finished     | yes                 | yes            | no                      |
| Failed, game page still open       | yes                 | no             | yes                     |
| Failed, page left                  | yes                 | yes            | no                      |
| Known to be offline                | no                  | yes            | no                      |

- So the failure the user is looking at is the one case with no in-app message.
- The wording differs too: the notification says "Error Repairing" where the row says "Verify failed".
- GameLib looks for a lost connection about every 15 seconds. A Verify pressed before it has noticed ends as a failure
  and not as offline (seen live: pressed 17:46:09, noticed 17:46:11).

## Solution

To be decided by the operator, who plans to go through the app's inconsistent messages after the current todos. One
option: the in-app message for every result, and the system notification only while GameLib is not in front.
