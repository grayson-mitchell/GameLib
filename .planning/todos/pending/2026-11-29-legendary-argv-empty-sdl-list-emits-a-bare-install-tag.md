---
created: 2026-11-29T21:00:00.000Z
title: "An empty SDL list makes the legendary argv builder emit a bare --install-tag="
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:928-934 (if (command.sdlList) is true for [])
  - src-tauri/crates/gamelib-legendary/src/command.rs (Some(vec![]) gives the bare flag, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/argv--install-empty-sdl-list.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-06 argv golden (D-20, copied by 91-11). An empty array is truthy, so `sdlList: []` puts a bare
`--install-tag=` in the argv, which legendary reads as "install no optional tags". `install()` guards with
`sdlList?.length`, so it is unreachable today.

## Solution

Not part of the port. Treat an empty list as absent in the builder so a future caller cannot trip it.
