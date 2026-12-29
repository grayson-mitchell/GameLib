---
created: 2026-12-03T17:23:54.000Z
title: "Linux OS notifications: notify-rust passes the body to the freedesktop server unchanged, and a server that advertises body-markup parses & < > in it"
area: notifications
files:
  - src-tauri/src/notification_show.rs (the Linux/Windows tauri-plugin-notification arm; on Linux it reaches notify-rust)
severity: minor
platform: linux
ready: live-gate
---

## Problem

Since quick 261204-7je (`completed/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md`), the engine's and
Add to Steam's notification bodies carry raw titles and reasons. The bodies from the TS sidecar and the Steam poll stay
escaped until `2026-12-04-escaped-interpolation-remaining-plain-text-sites.md` is done.

notify-rust 4.18.0 sends the body to the freedesktop notification server as given. The spec says a server "may support
simple markup", advertised through the `body-markup` and `body-hyperlinks` capabilities. So on such a server a raw `&`
or `<` in a title may be read as markup: the body can break, or show bold, a link or an image, depending on the server.
The escaped bodies happened to display correctly there.

macOS and Windows are unaffected: macOS delivers the text as given, and tauri-winrt-notification XML-escapes the title
and body itself.

Not seen live. `ready: blocked` because confirming the behaviour per server needs a Linux desktop with a markup-capable
notification server, which is not to hand.

## Solution

Encode at the sink, not per call site. In `notification_show.rs`'s Linux path, escape `&`, `<` and `>` in the body when
the server advertises `body-markup` (notify-rust `get_capabilities()`). Unit-test the encoding on any OS, and confirm it
live on GNOME and one other server.

## Update (2026-12-04, quick 261204-bjt)

`2026-12-04-escaped-interpolation-remaining-plain-text-sites.md` is closed. The TS sidecar's engine, launch, overlay and
update notifications and the Steam poll notifications (`steampoll_dispatch.rs` `render_notify_text`) now send raw
text too, so every notification body reaches a Linux server raw. The Problem's "stay escaped until" sentence no longer
holds; the Solution is unchanged.

## Fixed in code (2026-12-27)

`show_notification`'s Linux path asks the server for its capabilities (`notify_rust::get_capabilities()`) and, when `body-markup` is
among them, escapes `&`, `<` and `>` in the body (`notification_backend::freedesktop_body`, unit-tested on every OS). Any other
server, or one that cannot be asked, gets the text as it is. The title is left alone: it is not markup in the spec. The check and the
send run off the caller's thread. `notify-rust` is now a direct Linux dependency, at the version the plugin already locks.

The ignored test `a_real_server_shows_markup_characters_as_typed` sends such a body to the desktop's own server. GNOME Shell 42.9
advertises `body-markup` and accepted it.

Seen on GNOME Shell 42.9 (operator, 2026-12-27): a body escaped this way, sent over D-Bus, showed `<b>` and `</b>` as typed.

## Second server: COSMIC (2026-12-28)

cosmic-notifications 1.12.0 advertises `body-markup` and reads tags, but never decodes an escape: the body escaped above showed
`&amp;` and `&lt;` as typed (operator, Pop!_OS 24.04). A raw `<` there drops the text after it. Fixed in `f10258a036`: on that server `&`
and `>` go out raw and `<` becomes the lookalike `‹`; every other server is unchanged. The operator read the new body correctly
on screen.

## Closed (2026-12-29)

An installed AppImage with both fixes (local build of `f5ccc23569`) showed "Paths & Danger" / "Installation Finished" correctly on COSMIC
(operator). There the `&` is in the title. No body with these characters was seen from a build, because no game in the operator's
library puts one there on Linux. That part rests on the unit tests and on the test bodies read on screen on GNOME Shell and COSMIC.
