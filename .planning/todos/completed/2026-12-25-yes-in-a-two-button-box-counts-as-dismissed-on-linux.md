---
created: 2026-12-25
title: On Linux the second button of a two-button box counts as a dismissal, so Yes to the quit question does nothing
area: dialogs
severity: medium
platform: linux
ready: live-gate
files:
  - src-tauri/src/dialogs.rs
  - src-tauri/src/quit_native.rs
---

## Problem

99-20 Sitting L, item 68, on 0.16.0: Yes on the quit question did nothing. rfd's GTK3 async path gives the last custom button the
same `Cancel` it gives Esc, so the acting button of every two-button box on Linux was lost, and the three-button form lost its
third button.

## Fixed (quick 261225-lu0, in 0.16.0)

On Linux, custom-label boxes are an in-process `gtk::MessageDialog` with the button index as the response id
(`show_button_dialog_linux`): a click returns that button's index, Esc and closing return `null`. A source gate pins that rfd's
custom-label constructors are reachable on Windows only.

Proven on a GTK desktop: Yes on the quit question quits and Esc stays (99-UAT #68), and "Install" on the app update offer acts
(99-UAT #92, #93).

## Resolution (2026-12-27)

Proven live on Linux (Pop!_OS, GNOME, X11) with the code of `130a481636`, unchanged up to v0.16.1:

- Yes on the quit question quits, and Esc keeps GameLib and the game open: 99-UAT item 68.
- The app update offer's "Install" acts: 99-UAT items 92 and 93.
- Closing the quit question without pressing a button, with ADOM running: GameLib and ADOM both stayed open (operator); log
  `(11:14:26) quit (window close): stayed`, and both processes were still running.
- The ignored GTK test `the_linux_dialog_answers_the_clicked_button_and_none_when_closed` passes on this desktop (simulated responses).

The Steam update question's third button was not tried live: `gate_bridge_launch` asks only for a bridge route, which is macOS only
(`route.rs`, `is_bottle_eligible`), so the question cannot appear on Linux. `gtk_response_choice` maps a third button in its unit test.
