---
phase: quick-261204-pn0
plan: 01
subsystem: library-ui / gamelib-info / shell
tags: [offline, art-cache, uri-scheme, tauri, csp, cachedimage]
status: complete
requires: []
provides:
  - gamelib-info art_cache (serve, url_from_request_path, ArtReply, ArtCacheState)
  - gamelib_info::spawn_art_serve
  - shell gamelib-art asynchronous URI scheme (src-tauri/src/art_scheme.rs)
  - CachedImage offlineCache opt-in
affects:
  - src/frontend/screens/Library/components/GameCard/index.tsx
  - src/frontend/screens/Game/GamePicture/index.tsx
  - src/frontend/screens/ConsoleMode/components/ConsoleCard/index.tsx
tech-stack:
  added: []
  patterns:
    - cache-first plain-file store keyed by SHA-256 of the URL, temp-then-rename writes
    - asynchronous Tauri URI scheme handler that never blocks and replies exactly once (ReplyOnce drop guard)
    - Shutdown registrant raced (biased) against the token for in-flight art work
key-files:
  created:
    - src-tauri/crates/gamelib-info/src/art_cache.rs
    - src-tauri/src/art_scheme.rs
    - .planning/todos/pending/2026-12-04-offline-cover-art-live-check.md
  modified:
    - src-tauri/crates/gamelib-info/src/lib.rs
    - src-tauri/crates/gamelib-info/src/ctx.rs
    - src-tauri/crates/gamelib-info/src/steamgrid.rs
    - src-tauri/src/main.rs
    - src-tauri/tauri.conf.json
    - src/backend/__tests__/tauriConf.test.ts
    - src/backend/__tests__/infoPortComplete.test.ts
    - src/frontend/components/UI/CachedImage/index.tsx
    - src/frontend/components/UI/CachedImage/__tests__/index.test.tsx
    - src/frontend/screens/Library/components/GameCard/index.tsx
    - src/frontend/screens/Game/GamePicture/index.tsx
    - src/frontend/screens/ConsoleMode/components/ConsoleCard/index.tsx
    - .planning/todos/completed/2026-11-25-offline-library-shows-no-cover-art.md (moved from pending/)
decisions:
  - "The stored content type is the media type without parameters (`image/webp; q=1` -> `image/webp`), so a CDN that sends parameters still caches"
  - "A non-storable upstream answer maps 4xx -> same status (404 stays 404), everything else -> 502"
  - "spawn_art_serve wraps the reply in a ReplyOnce guard whose Drop answers 503, so even a task the runtime drops unrun answers the webview"
  - "Eviction always keeps the newest entry, even when it alone is over 3/4 of the cap"
metrics:
  duration: ~13 min wall clock (plus background shell test compile)
  completed: 2026-12-04
estimate:
  tokens: 115000
  tasks: 3
actuals:
  tokens: 15500
  tasks: 3
  commits: 4
plan_head_before: 6aa833745306e1145371e36a33285d8e0d69515c
plan_head_after: bf7e19a9dfa0366cf013c3809d15ca87b3eef031
---

# Quick 261204-pn0 Plan 01: Offline library cover art Summary

Library art now loads through a GameLib-owned, cache-first Rust art cache (`gamelib-info` `art_cache`) served on the
shell's `gamelib-art` URI scheme. Art that loaded once online is served from `<userData>/art-cache/` on an offline
launch, for every store.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 (tracer) | GameCard cover loads through gamelib-art and is served from disk when the network fails | f131c6a82 | art_cache.rs, lib.rs, steamgrid.rs, art_scheme.rs, main.rs, tauri.conf.json, tauriConf.test.ts, CachedImage + test, GameCard |
| 2 | Weekly refresh, stale-if-error, 8-permit bound, 512 MiB cap with eviction | 879fcfbd0 | art_cache.rs, ctx.rs |
| 3 | Every library art surface opts in; todo closed; live check filed | f3d9ddf7c, bf7e19a9d | GameCard, GamePicture, ConsoleCard, infoPortComplete.test.ts; the three todo paths |

## Verification (this Windows machine)

- `cargo test -p gamelib-info --lib art_cache`: 16 passed. `--lib spawn_art_serve`: 4 passed. Full `cargo test -p
  gamelib-info --lib`: 220 passed (204 before).
- `cargo test -p gamelib-shell art_scheme::`: 2 passed (ran in the background, exit 0).
- `cargo clippy -p gamelib-info --all-targets -- -D warnings`: clean. `cargo fmt -p gamelib-info --check`: clean.
  `rustfmt --edition 2021 --check src/art_scheme.rs`: clean. The filtered `cargo fmt -p gamelib-shell --check` shows no
  `Diff in` outside `ipc_contract.rs`. `git diff --quiet -- Cargo.lock`: unchanged.
- jest: `CachedImage` + `tauriConf` + `infoPortComplete` = 254 passed / 18 skipped (baseline 46 + 202 = 248; +5
  CachedImage `offlineCache` cases, +1 scheme-agreement case). After Task 3, `infoPortComplete` + `CachedImage` = 216
  passed.
- `npx prettier --check` over every TS/JSON path written: clean. `pnpm exec eslint` over them: 0 errors (4 warnings,
  all pre-existing on lines this plan did not touch: GameCard 189/190/204, GamePicture 8).
- `pnpm codecheck`: exit 0. `pnpm planning-gates`: 12/12 passed.
- RED runs: Task 1 with `serve` stubbed to 500 gave 8 of 10 failing (the decode and post-shutdown cases pass without
  serve); Task 2's tests failed to compile before `ArtCacheState` / `ART_FRESH_MS` existed.

## Deviations from Plan

### Auto-fixed / judgment calls

**1. [Rule 2 - Correctness] Content type stored without parameters.** The plan's header rule rejects whitespace in the
type; a CDN answering `image/jpeg; charset=...` would then never cache. `image_type` takes the media type before `;`,
trimmed, and validates that. Tested (`serve_stores_the_media_type_without_its_parameters`). Commit f131c6a82.

**2. [Rule 2 - Correctness] ReplyOnce drop guard in `spawn_art_serve`.** Beyond the explicit paths, a `Drop` guard
answers 503 if the spawned task is ever dropped unrun, so the "exactly once on every path" guarantee holds even then.
Commit f131c6a82.

**3. Upstream non-200 mapping.** The plan named only 404 -> 404. Implemented: any 4xx passes through, any other
non-storable answer (5xx, 200 non-image, empty body) is 502. Tested for 404, 403, 500, 503.

**4. Task 1 `Entry` carried no `fetched_at_ms`** (it was written to the header but not read until Task 2), to keep
clippy `-D warnings` green at the Task 1 commit. Task 2 added the field.

**5. Commit trailer.** Commits end with `Co-Authored-By: Claude Sonnet 5.5`, as the orchestrator instructed (the plan
text said Opus 5.5).

## Known Stubs

None.

## Threat Flags

| Flag | File | Description |
| ---- | ---- | ----------- |
| threat_flag: scheme-reach | src-tauri/src/main.rs | `register_asynchronous_uri_scheme_protocol` applies to every webview the app builds, including embedded store webviews. A remote page there could request `gamelib-art` URLs and so cause art-cache writes; bounded by the same validation, 16 MiB per entry and 512 MiB total cap, and it adds no network reach the page lacks. |

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-info/src/art_cache.rs, src-tauri/src/art_scheme.rs,
  .planning/todos/completed/2026-11-25-offline-library-shows-no-cover-art.md,
  .planning/todos/pending/2026-12-04-offline-cover-art-live-check.md
- FOUND commits: f131c6a82, 879fcfbd0, f3d9ddf7c, bf7e19a9d
