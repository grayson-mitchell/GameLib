---
created: 2026-12-05T12:00:00.000Z
title: "Steam uninstall refusal for a missing install_path says the path is outside every known root"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (uninstall_route)
severity: minor
platform: any
ready: code
---

## Problem

When the library entry has no `install_path`, the refusal reads "does not resolve inside any known root", which describes a different failure. The Rust port keeps the text (D-18).

Source: 90.2-01 quirk 9; case `route--uninstall-refused-no-install-path`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Give the missing-path refusal its own copy (a catalog key), and re-record the case.
