---
created: 2026-11-29T07:40:00.000Z
title: "Esc on the quit dialog beeps and does nothing on macOS, instead of cancelling the quit"
area: ui
files:
  - src-tauri/src/dialogs.rs
  - src/backend/quitHandler.ts
severity: medium
platform: macos
ready: code
found_by: "88.3-22 live run of 88-HUMAN-UAT item 2 on the signed v0.14.0 build, 2026-11-28 (R88F1); operator: the system beeps and nothing happens, and an Esc fix was made some time ago"
---

## Problem

With a game running, Cmd+Q shows the pending-operations dialog (title `Exit`, buttons No and Yes). On the signed
v0.14.0 build, pressing Esc at that dialog does not dismiss it: macOS beeps and the dialog stays. The contract
(`88-HUMAN-UAT.md` item 2) expects Esc to act as No (`cancelId: 0`): GameLib and the game keep running. No and Yes
behaved as expected in the same run, so the user can still leave the dialog by clicking, and nothing is killed by the
Esc; the defect is that the keyboard dismissal does not exist.

The operator remembers an earlier Esc fix. That is `completed/2026-11-13-launch-prompt-esc-does-not-dismiss.md`, and
reading the source suggests its fix covered only the three-button prompt (not run, reading only).

## Suspected cause

`rpc_dialog_message` in `src-tauri/src/dialogs.rs` shows a macOS three-button prompt as an in-process `NSAlert` with a
local Esc key monitor, because (its own comment) "rfd's parentless macOS path is an out-of-process CFUserNotification
with no Esc for custom labels". A two-button box, which is what `quitHandler.ts` sends (No, Yes), falls through to
`rfd::MessageButtons::OkCancelCustom`, which is that same CFUserNotification path, so it has no Esc handling.

## Fix

Route the two-button box on macOS through the same `NSAlert` plus Esc monitor as the three-button one, with a bare Esc
returning `None` (a dismissal) so the TS host maps it to the caller's `cancelId` (0, No for the quit dialog). Re-run
item 2's Esc step live on a signed build. Other two-button callers share the path and gain Esc as well; check each
treats a dismissal as its safe choice.

## Outcome (2026-11-29)

Resolved in `650b13dfd`. The suspected cause held: `rpc_dialog_message` gave the in-process `NSAlert` plus Esc
monitor only to a three-button box (`if let Some(l2) = &label2`), so the two-button quit confirm went to rfd's
parentless `CFUserNotificationDisplayAlert`, which binds Esc only to a button titled Cancel. Every macOS custom-label
confirm now uses `show_button_alert_macos` (two or three buttons); a bare Esc is a dismissal, which the TS host maps to
the caller's `cancelId` (quit: 0 = No). The other two-button callers each declare a safe `cancelId` or treat a
dismissal as `None`, so none needed a change. Operator live-checked on `pnpm tauri:dev`: Esc closes the dialog and Yes
kills and exits. Not live-checked: Return (= No by code) and Dock Quit from an inactive app. 88-HUMAN-UAT item 2 is not
scored by this fix; re-run its Esc step on a signed build. Debug session:
`.planning/debug/resolved/quit-dialog-esc-beeps-on-macos.md`.
