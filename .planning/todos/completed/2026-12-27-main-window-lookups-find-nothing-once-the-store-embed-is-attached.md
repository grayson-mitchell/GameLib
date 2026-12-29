---
created: 2026-12-27
title: Main-window lookups in the shell find nothing once a store page has been opened
area: shell
severity: major
platform: any
ready: code
files:
  - src-tauri/src/main.rs
  - src-tauri/src/tray.rs
  - src-tauri/src/app_lifecycle.rs
  - src-tauri/src/login_window/owned_modal.rs
  - src-tauri/src/single_instance/windows_pipe.rs
  - src-tauri/src/store_embed/open.rs
resolved: 2026-12-29
resolution: "The nine lookups made after boot use get_window (tray About uses get_webview for the page); mainWindowLookup.test.ts fails on a new one. Cause read in tauri 2.11.5 (is_webview_window); not reproduced in the running app, so the tray and sign-in checks are live checks still owed."
---

## Problem

Found by plan 100-17, read from source and not yet reproduced in the running app.

`get_webview_window(label)` in tauri 2.11.5 answers `None` while the window holds a webview whose label is not the
window's own (`Window::is_webview_window`, `src/window/mod.rs`). The store embed is added to the main window as a second
webview (`store_embed/open.rs`), and leaving the store page only hides it. So after one store visit, every
`get_webview_window(MAIN_WINDOW_LABEL)` made at run time would take its "no main window" arm until GameLib restarts.

14 sites use it: `main.rs` (8), `app_lifecycle.rs` (2), `login_window/owned_modal.rs` (2), `tray.rs` (1),
`single_instance/windows_pipe.rs` (1). The ones that run at boot are safe, because the embed does not exist yet. The rest
cover raising the window, tray Show and About, second-instance focus, and tying a sign-in window to the main window.

## Fix

Reproduce first: open a store page, go back to the Library, hide GameLib to the tray, then use the tray's Show item.
If confirmed, look the window up with `get_window(MAIN_WINDOW_LABEL)` at the run-time sites, as `dialogs.rs` does since
100-17, and use `get_webview(MAIN_WINDOW_LABEL)` where the webview itself is needed. Add a source gate against new
run-time uses.
