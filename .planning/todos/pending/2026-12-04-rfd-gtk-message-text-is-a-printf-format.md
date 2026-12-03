---
created: 2026-12-04T00:00:00.000Z
title: "Linux native message boxes: rfd 0.16's GTK3 backend hands the message text to gtk_message_dialog_format_secondary_text as a printf format, so a % in a title, wine name or error is read as a conversion"
area: dialogs
files:
  - src-tauri/src/dialogs.rs (rpc_dialog_message, the rfd call)
severity: medium
platform: any
ready: code
---

## Problem

`src-tauri/src/dialogs.rs` `rpc_dialog_message` shows a native box on Windows and Linux through
`rfd::AsyncMessageDialog::new().set_title(&title).set_description(&message)`: the message text is rfd's description.

rfd-0.16.0 `src/backend/gtk3/message_dialog.rs:112` calls `gtk_message_dialog_format_secondary_text(ptr, description)`
with no further argument, so the description is a printf format. The title goes to `gtk_message_dialog_new` through a
`"%s"` format, so it is safe. tauri-plugin-dialog 2.7.2's default `gtk3` feature (`gtk3 = ["rfd/gtk3"]`) selects that
backend on Linux.

A `%` followed by a conversion character reads an argument that was never passed: garbage text, a crash on `%s`, a
memory write on `%n`. Real titles hold `%` (for example "100% Orange Juice").

Reached by every native dialog with interpolated text: the Steam update prompt (`updateLaunchPrompt.ts`), the GOG and
Nile setup retry, and the wine-change question (`gamelib-launch` `check_wine.rs` `continue_with_found_wine`).

HTML escaping never touched `%`, so quick 261204-bjt neither caused nor fixed it. Found by reading the source during
261204-bjt planning. Not seen live.

## Solution

- On Linux, double every `%` in the text handed to rfd's description, in one pure helper that is unit-tested on any OS;
- or patch or upgrade rfd (check whether a later release passes the description through `"%s"`);
- confirm live on a GTK desktop with a title holding `%s`.
