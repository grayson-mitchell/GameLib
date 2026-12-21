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

## Resolution 2026-12-21: fixed in 90.5-09

Re-checked first (D-06): an entry with no `install_path` still reached the known-root refusal. `uninstall_route` now
refuses it before resolving any root, logging "no install_path recorded" and answering with the catalog text
`gamelib:steam.uninstall.noInstallPath` ("Refused to uninstall: no install folder is recorded for appId {{appId}}.";
en key added, presence baseline regenerated). A path outside every root keeps its own text. The golden
`route--uninstall-refused-no-install-path` is derived from its recording (`common::derive_uninstall_no_install_path`)
with a `route/deltas.json` entry.
