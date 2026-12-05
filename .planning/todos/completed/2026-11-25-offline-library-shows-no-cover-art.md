---
created: 2026-11-25T04:30:00.000Z
title: "Offline, library tiles show no cover art"
area: library-ui
files:
  - src/backend/storeManagers/gog/library.ts (art_cover / art_square are remote URLs)
severity: minor
platform: any
ready: live-gate
---

## Problem

Found in the live check of `.planning/debug/resolved/gog-offline-empties-cache.md` (2026-11-25). On an
offline launch the GOG games showed from the cache, but with no cover art. Library art is stored as remote
URLs and loaded from the store CDNs each time, so with no network the tiles fall back to the placeholder
(`gameImg installed loaded usingFallback` in the BLANKPROBE log line).

Seen on GOG. Not yet checked for Epic, Amazon or Steam (Steam may already have local art from the client's
librarycache).

## Fix direction

Cache cover art locally (on first successful load, or during refresh) and serve the local copy when
offline, or confirm the webview HTTP cache should already cover it and find why it doesn't.

## Done when

An offline launch shows cover art for games whose art loaded at least once online, on every store.

## Resolution (quick 261204-pn0, 2026-12-04)

Closed 2026-12-04 by quick 261204-pn0 (commits f131c6a82, 879fcfbd0, f3d9ddf7c). The user chose to build the cache
despite Phase 86 D-22.

**Root cause.** GameLib owned no copy of any art. Every tile `src` is a remote CDN URL (GOG `images.gog-statics.com`,
Steam `library_600x900.jpg`, Epic keyImages, Amazon `iconUrl` / `backgroundUrl2`), and `CachedImage` cached nothing: it
was an `<img>` with a fallback chain. Heroic's real image cache, the Electron-only `imagecache://` protocol in
`src/backend/images_cache.ts`, was dead under Tauri and was deleted in Phase 86 (D-22). The "webview HTTP cache should
cover it" branch is ruled out by measurement: GOG art answers `Cache-Control: max-age=31536000, public` and Steam
`max-age=314976173` (about ten years), so a dependable HTTP cache would have served GOG art offline for a year, yet
WKWebView's did not (`usingFallback` in the BLANKPROBE line), and Tauri/wry expose no way to configure it.

**The fix.** A GameLib-owned, cache-first art cache in Rust, served through a custom URI scheme:

- `gamelib-info` `art_cache` (`src-tauri/crates/gamelib-info/src/art_cache.rs`): `serve` validates the URL, answers
  from `<userData>/art-cache/<sha256 of the URL>` or fetches, stores and serves; `spawn_art_serve` runs it on the
  crate's runtime and answers its reply callback exactly once on every path.
- The shell's `gamelib-art` scheme (`src-tauri/src/art_scheme.rs`), registered with
  `register_asynchronous_uri_scheme_protocol` in `main.rs`.
- The CSP token: `img-src` gains `gamelib-art:` (the macOS/Linux `gamelib-art://localhost/...` form; Windows serves
  `http://gamelib-art.localhost/...`, which `http:` already admits). `tauriConf.test.ts` pins the one scheme name
  across the shell module, its registration, `CachedImage` and `img-src`.
- `CachedImage`'s opt-in `offlineCache` prop routes an https source through `convertFileSrc(src, 'gamelib-art')`. Five
  surfaces opt in: the library grid/list cover (with its fallback cover), the just-played art, the library logo, the
  game page picture and logo, and the console-mode tile. Discounts, store search, the download manager, EditGameDialog
  and the SteamGridDB picker stay off: their art is browsing, not the user's library.

**The cache's rules.** Cache-first for 7 days, then a refetch with stale-if-error (the stored copy answers on a network
failure, timeout, HTTP error or a non-image answer such as a captive portal page). Only https URLs on DNS host names
(no IP literal, no localhost, no userinfo, port 443 or none) are fetched, and only a 200 `image/*` body is stored, at
most 16 MiB each. The cap is 512 MiB on disk with oldest-first eviction to 3/4 of the cap. Fetches are bounded at 20 s
(5 s when a stored copy exists) and at most 8 run at once. Each serve holds an `info-art` `Shutdown` registrant raced
against the token, so an exit answers in-flight art requests 503 at once. The cache lives at `<userData>/art-cache/`.

**Accepted residuals.**

- Art that never loaded online has nothing to serve offline.
- reqwest, not the webview, now fetches tile art, so a machine whose only route out is a system proxy the webview
  honours and reqwest does not would lose tile art online. This matches every other Rust fetch in GameLib.
- On Windows a refresh can skip replacing an entry while it is being read. The fetched art is served anyway and the
  replace is retried on the next refresh.
- A changed art URL leaves its old entry until eviction.

**Not live-tested.** No offline launch was run. The live check is owed to
`.planning/todos/pending/2026-12-04-offline-cover-art-live-check.md` (`ready: live-gate`).

**Tests (this Windows machine).** `CachedImage` + `tauriConf` went from 46 passed / 18 skipped to 52 passed / 18
skipped (5 new `offlineCache` cases, 1 new scheme-agreement case); `infoPortComplete` stays 202 passed. `cargo test -p
gamelib-info --lib` went from 204 to 220 passed (16 new `art_cache` tests, including the todo's proof: an entry stored
online is served byte-identical when the network fails, with zero requests). `gamelib-shell` gained 2 `art_scheme`
tests.
