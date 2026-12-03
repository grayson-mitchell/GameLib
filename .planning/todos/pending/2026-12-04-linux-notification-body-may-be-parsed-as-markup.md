---
created: 2026-12-03T17:23:54.000Z
title: "Linux OS notifications: notify-rust passes the body to the freedesktop server unchanged, and a server that advertises body-markup parses & < > in it"
area: notifications
files:
  - src-tauri/src/notification_show.rs (the Linux/Windows tauri-plugin-notification arm; on Linux it reaches notify-rust)
severity: minor
platform: linux
ready: blocked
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
