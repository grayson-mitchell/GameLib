---
created: 2026-12-04T18:00:00Z
title: "Live-check that library cover art shows on an offline launch, on every store"
area: library-ui
files:
  - src-tauri/crates/gamelib-info/src/art_cache.rs
  - src-tauri/src/art_scheme.rs
  - src/frontend/components/UI/CachedImage/index.tsx
severity: minor
platform: any
ready: live-gate
found_by: "Owed by quick 261204-pn0, 2026-12-04: unit-tested, never seen in a live offline launch"
---

## Problem

Quick 261204-pn0 added a GameLib-owned art cache: library art loads through the shell's `gamelib-art` URI scheme, which
answers from `<userData>/art-cache/` or fetches, stores and serves the art. The Rust cache, the scheme's request and
response mapping, the CSP token and `CachedImage`'s routing are unit-tested, but no live launch was run, online or
offline, and neither URL form (`gamelib-art://localhost/...` on macOS and Linux, `http://gamelib-art.localhost/...` on
Windows) was seen loading in a real webview. The source todo is
`.planning/todos/completed/2026-11-25-offline-library-shows-no-cover-art.md`.

## What to check

Run in `pnpm tauri:dev`.

1. Online launch: GOG, Epic, Amazon and Steam tiles show art, and `<userData>/art-cache/` gains entries.
2. Quit, disconnect the network and relaunch: those tiles show the same art, and the BLANKPROBE line no longer reports
   `usingFallback` for them.
3. Open a game page offline: its picture shows.
4. Reconnect: art still loads, and a never-cached game's art appears.
5. On Windows, confirm the `http://gamelib-art.localhost` form loads. On the Mac, confirm the `gamelib-art://localhost`
   form loads under the CSP.
