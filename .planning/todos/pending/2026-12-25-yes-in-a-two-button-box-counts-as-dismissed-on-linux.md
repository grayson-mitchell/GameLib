---
created: 2026-12-25
title: 'Linux button boxes: fixed; the Steam update question third button is still to be checked'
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

## What is open

The third button of the Steam update question acts.
