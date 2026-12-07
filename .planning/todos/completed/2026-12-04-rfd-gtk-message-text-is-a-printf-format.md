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

## Resolution (2026-12-04)

Closed by quick 261204-djh (commit 056415bf4), by upgrading rfd from 0.16.0 to 0.16.1, not by escaping.

- Why the upgrade and not the helper.
  - rfd 0.16.1 passes `"%s"` before the description. It is a semver-compatible patch for both our `rfd = "0.16"` and
    tauri-plugin-dialog 2.7.2's.
  - Its CHANGELOG says the description "is now shown as given", so a helper on top would have shown doubled percent
    signs on Linux, and on Windows and macOS always (neither ever read it as a format).
  - The helper would also have had to cover two sites, because `rpc_dialog_message`'s OK-only path
    (`app.dialog().message(..)`) reaches `set_description` through the plugin (`desktop.rs:126-131`,
    `From<MessageDialogBuilder> for AsyncMessageDialog`). The upgrade fixes every caller of the backend, future ones
    included.
- The release, audited.
  - The source diff from 0.16.0 names four files, the fix only: `Cargo.toml` and `Cargo.lock` (the version line in
    each), `CHANGELOG.md` (one added line) and `src/backend/gtk3/message_dialog.rs` (the call now passes
    `b"%s\0".as_ptr()` before `description.as_ptr()`).
  - Same publisher as 0.16.0 (`PolyMeilex`), not yanked, checksum `f4fe518b...` matching crates.io.
  - `cargo update -p rfd --precise 0.16.1` reported exactly `Updating rfd v0.16.0 -> v0.16.1`; the lock diff is 2+/2-
    (version and checksum) and the crate-name pin is unchanged.
  - The registry's extracted 0.16.1 was re-checked after the build: two `b"%s\0"` literals in the gtk3 file (0.16.0
    has one, the title's), and `diff -rq` against 0.16.0 names the same four files.
- Which releases have the fix.
  - 0.16.0 and 0.17.0 to 0.17.2 read the description as the format (0.17.2 read).
  - 0.16.1 and 0.18.0 pass `"%s"`.
  - tauri-plugin-dialog 2.8.x requires `rfd ^0.17`, so upgrading the plugin to 2.8.x would bring the bug back. 2.9.0
    requires `^0.18`.
- What pins it.
  - The guard in `src/backend/__tests__/cargoFeatures.test.ts`: a predicate table (0.16.0, 0.17.0, 0.17.2, 0.15.3 and
    a bare 0.16 rejected; 0.16.1, 0.16.9, ^0.16.1, 0.18.0 and 0.19.0 accepted), a garbled requirement throwing, every
    Cargo.lock rfd entry, and the Cargo.toml floor. RED at 0.16.0: `Tests: 2 failed, 23 passed, 25 total` (the lockfile
    test named 0.16.0, the floor read 0.16).
  - The Cargo.toml floor `rfd = { version = "0.16.1", default-features = false }` and its comment.
  - The no-escape note above `rpc_dialog_message` in `dialogs.rs` (comment only; the file's code holds no `%`).
  - `cargo test -p gamelib-shell _button_` on Windows against 0.16.1: 2 passed.
- The title. It was always safe and is unchanged: `gtk_message_dialog_new` receives it through `"%s"`, and
  `gtk_window_set_title` takes no format.
- Where the todo was not exact.
  - It named only `rpc_dialog_message`'s direct rfd call. The OK-only path reaches the same GTK call through the plugin.
  - Its "check whether a later release" branch was the answer: 0.16.1, published 2026-10-22.
  - `platform: any` held for the fix, but not for its live proof, which needs a GTK desktop.
- Owed.
  - The live GTK check: `.planning/todos/pending/2026-12-04-rfd-gtk-percent-message-live-check-on-linux.md`.
  - The Linux compile of the gtk3 backend. CI's Linux leg proves it (`cargo check --all-targets` in `rust-test.yml`).
    This Windows machine cannot build gtk-sys.
