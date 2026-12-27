---
created: 2026-12-04T00:00:00.000Z
title: "Linux live check: a native message box whose text holds a % shows it as written on a GTK desktop (rfd 0.16.1, quick 261204-djh)"
area: dialogs
files:
  - src-tauri/src/dialogs.rs (rpc_dialog_message)
  - src-tauri/Cargo.lock (rfd 0.16.1)
severity: minor
platform: linux
ready: blocked
---

## Problem

Quick 261204-djh fixed the printf-format defect (rfd 0.16.0's GTK3 backend handed a message box's description to
`gtk_message_dialog_format_secondary_text` as the format) by upgrading rfd to 0.16.1, which passes it through `"%s"`.
The upgrade was proven from rfd's source (the extracted 0.16.1 registry crate), a Windows build with the shell's
`_button_` tests, and a lockfile guard in `cargoFeatures.test.ts`. No GTK desktop has shown a `%` yet, and the gtk3
backend's Linux compile is proven only by CI's Linux leg.

## Check

1. On a GTK desktop (X11 or Wayland), build GameLib with the default dialog backend.
2. Reach a native message box whose message interpolates a value holding `%s`, `%n` and `100%`. For example, take the
   wine-change question (`gamelib-launch` `check_wine.rs` `continue_with_found_wine`), using a custom wine directory
   whose name holds them. The GOG and Nile setup retry and the Steam update prompt also interpolate.
3. Confirm the text shows exactly as written, with no garbage or crash.
4. Confirm a two-button box still reports its buttons and a dismissal correctly.

## Fix

Nothing is expected. If the text is wrong, re-check which rfd the Linux build resolved (`grep -A3 '^name = "rfd"$'
src-tauri/Cargo.lock`, and `cargoFeatures.test.ts`'s rfd guard) before suspecting rfd.

## Closed (2026-12-27)

Shown as written on Pop!_OS 22.04, GNOME 42.9, X11. There are two paths now, not one:

- Boxes with two or three buttons no longer use rfd on Linux (quick 261225-lu0): they are GameLib's own `gtk::MessageDialog`. Its
  display test, `the_linux_dialog_answers_the_clicked_button_and_none_when_closed`, now also reads the labels on screen:
  `Title 100% %s` and `Message %d %n` came back exact, and each button and a dismissal answered correctly.
- The OK-only box still goes through rfd. A small program with rfd 0.16.1 (the locked version) and the call the dialog plugin makes
  showed `Saved 100% to /games/%s/%n/%d_folder`; its labels read back exact, and the operator confirmed the line by eye.

Not done: a box reached by hand inside a running GameLib.
