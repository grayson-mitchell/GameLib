---
created: 2026-12-04T18:00:00Z
title: "Live-check on Windows that library cover art shows on an offline launch (passed on macOS)"
area: library-ui
files:
  - src-tauri/crates/gamelib-info/src/art_cache.rs
  - src-tauri/src/art_scheme.rs
  - src/frontend/components/UI/CachedImage/index.tsx
severity: minor
platform: windows
ready: live-gate
found_by: "Owed by quick 261204-pn0, 2026-12-04: unit-tested, never seen in a live offline launch"
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick 261204-pn0 added a GameLib-owned art cache: library art loads through the shell's `gamelib-art` URI scheme, which
answers from `<userData>/art-cache/` or fetches, stores and serves the art. The Rust cache, the scheme's request and
response mapping, the CSP token and `CachedImage`'s routing are unit-tested, but at filing no live launch had been run,
online or offline, and neither URL form (`gamelib-art://localhost/...` on macOS and Linux, `http://gamelib-art.localhost/...` on
Windows) had been seen loading in a real webview. The source todo is
`.planning/todos/completed/2026-11-25-offline-library-shows-no-cover-art.md`.

## macOS: passed 2026-12-30

Live run in `pnpm tauri:dev`, operator-observed ("pass"), cross-checked against the log and the cache on disk.

- Online: the cache held 503 entries before the run, with library art for all four stores (GOG 9 of 10, Epic 11 of 20,
  Amazon 3 of 3, Steam 384 of 402). The `gamelib-art://localhost` form therefore loads under the CSP.
- Offline launch at 19:13:23: every connectivity probe host failed from 19:13:24, and the app stayed offline until
  19:16:24. The operator saw the covers on all four stores, and the pictures on the game pages of Alan Wake (GOG), SOMA
  (Epic), Kiborg (Amazon) and Portal (Steam).
- Reconnect: Tyranny (Steam), never cached before, showed a placeholder offline and its cover once online. Its cache entry
  was written at 19:17:13.
- The BLANKPROBE line only samples the element at the window's centre, so it is weak evidence about tiles. No probe line
  in the run mentions `usingFallback`; the pass rests on what the operator saw.

## Windows: passed 2026-12-31

Live run of a debug shell built from main at `ef16e37fcc` against the Vite dev server, on the real profile, in grid view.
Measured over CDP (each image's `naturalWidth`), cross-checked against the log and the cache on disk; not
operator-observed.

**Offline was simulated for GameLib only.** The shell and WebView2 ran behind a local proxy that refused every connection;
the machine's own network stayed up. System DNS therefore still answered, which a real disconnect would not allow. The
launch status comes from the HTTPS probes, and those failed on all four hosts, so the app was offline by its own account
(banner shown).

- Online: all 412 images seen while scrolling the library loaded, across Steam, GOG, Epic and Amazon, and the cache grew
  from 289 to 431 entries. The `http://gamelib-art.localhost/...` form therefore loads in WebView2 under the CSP.
- Offline launch at 10:21:06: covers loaded on all four stores, with no connection passed by the proxy. One game page per
  store, opened online before, still showed its picture.
- Reconnect: the entries for Portal and Portal 2 were moved out of the cache first, to stand in for never-cached games.
  Offline, both tiles showed the "Artwork unavailable" placeholder, so the other covers came from the art cache. Once
  online, both showed their covers after the library was reopened, and both entries were written again.

Seen in passing, not a failure of this check: a tile already showing the placeholder kept it after the reconnect until the
library was left and reopened. `CachedImage` resets its fallback only when `src` changes.
