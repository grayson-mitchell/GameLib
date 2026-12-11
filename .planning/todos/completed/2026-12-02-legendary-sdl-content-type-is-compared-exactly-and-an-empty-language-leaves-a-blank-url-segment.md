---
created: 2026-12-02T07:00:00.000Z
title: "The SDL fetch needs the content type to be exactly `application/json`, and an unset language puts an empty segment in the store-content URL"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:831-866 (getGameSdl)
  - src/backend/storeManagers/legendary/games.ts:162-175 (getExtraFromAPI)
  - src-tauri/crates/gamelib-legendary/src/extra.rs (game_sdl, language)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/extra/extra--getGameSdl--json-with-a-charset-is-not-application-json.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/extra/extra--getExtraInfo--no-language-configured-leaves-an-empty-path-segment.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-21: `extra::game_sdl` compares the media type (`application/json` alone or followed by `;` and parameters, any case), so a `; charset=utf-8` document answers its list, and `extra::language` falls back to `en-US` when no language is stored, so the store-content URL has no empty segment. The two goldens that recorded the quirks replay under the named delta `legendary-sdl-content-type-is-compared-exactly-and-an-empty-language-leaves-a-blank-url-segment` in golden/extra/deltas.json (the charset case answers its list with no info line, the no-language case asks for `/api/en-US/content/`)."
resolves_phase: "91.1"
---

## Problem

Two quirks recorded by the 91-10 extra golden and copied by 91-18 (D-15). `getGameSdl` compares `response.headers['content-type']` with `application/json` by strict equality, so a real JSON document served with `; charset=utf-8` answers an empty list and the install dialog shows no selective-download choices for that title (the current server sends the bare type, which is why it works today). `getExtraFromAPI` reads `configStore.get('language', '')`, so a profile that never stored a language requests `.../api//content/products/<slug>`, which the store-content API may refuse.

## Solution

Accept a content type that starts with `application/json` followed by nothing or `;` (compare the media type, not the whole header), and fall back to `en-US` when no language is stored. Both change recorded answers: update the two goldens and their `recorded/extra` exchanges (the second needs a recorded `en-US` request) rather than hand-editing them.
