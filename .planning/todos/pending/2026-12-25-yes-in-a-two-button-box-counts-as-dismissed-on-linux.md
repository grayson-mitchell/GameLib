---
created: 2026-12-25
title: On Linux the second button of a two-button box counts as a dismissal, so Yes to the quit question does nothing
area: dialogs
severity: major
platform: linux
ready: live-gate
files:
  - src-tauri/src/dialogs.rs
  - src-tauri/src/quit_native.rs
---

## Problem

99-20 Sitting L, item 68, on 0.16.0. With ADOM running, closing the window showed the question naming ADOM. The user answered
yes; the log says `quit (window close): stayed`, and both GameLib and the game kept running. On 0.15.6 (item 58) Yes to the same
kind of question during a Steam download did not quit either; it quit only once the download was paused and nothing was asked.

## Cause (read from the source, matches the log)

`rpc_dialog_message` shows two-button boxes with `rfd::AsyncMessageDialog` and `OkCancelCustom`. rfd's GTK3 async path
(`AsyncMessageDialogImpl`, `backend/gtk3/message_dialog.rs`) returns plain `Ok` or `Cancel`, never `Custom(<label>)`; only its
blocking path returns `Custom`. `two_button_choice` maps `Ok` to button 0 but `Cancel` to a dismissal, so button 1 is lost, and
`answer_from_box` turns that into Stay. The doc comment claiming `Custom` on every desktop backend is wrong for this path. Read in
rfd 0.16.0; the build uses 0.16.1, whose source was not on this machine.

Every two-button box on Linux whose second button is the one that acts is affected, not only the quit question.

## Next

Tell a click on button 1 apart from Esc or a closed window on GTK. The three-button form does not give the same trouble for its
first two buttons (`Yes`/`No` are mapped). Then list the callers of two-button boxes and check them on a GTK desktop.

## Fixed in code (quick 261225-lu0)

rfd 0.16.1's GTK3 async path gives the last custom button the same `Cancel` it gives Esc, so no rfd form could tell them apart; the
three-button form lost its third button too. On Linux, custom-label boxes are now an in-process `gtk::MessageDialog` with the button
index as the response id (`show_button_dialog_linux`): a click returns that button's index, Esc and closing return `null`.
Windows keeps rfd, macOS keeps `NSAlert`. A source gate pins that rfd's custom-label constructors are reachable on Windows only.
A real GTK desktop still has to prove it: Yes on the quit question quits, Esc and closing stay, the app update offer's "Install"
acts, and the Steam update question's third button acts.
