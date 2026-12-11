---
created: 2026-11-29T22:00:00.000Z
title: "Adding a third-party game twice records it twice, and an add to a corrupt list overwrites the rest"
area: legendary
files:
  - src/backend/storeManagers/legendary/thirdParty.ts:addInstalledGame
  - src-tauri/crates/gamelib-legendary/src/disk/third_party.rs (add_installed_game, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--thirdparty--add-twice-duplicates-the-entry.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--thirdparty--add-to-a-corrupt-file-overwrites-it.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-18: `third_party::add_installed_game` skips an exact [appName, platform] entry already listed, and moves a list that cannot be read aside to `third-party-installed.json.corrupt` before it starts a new one. Named delta: `third-party-add-duplicates-and-overwrites-a-corrupt-list` in golden/flows/deltas.json and golden/library/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). There is no de-duplication on add, and a list that
cannot be parsed is replaced by a list of the one new entry (a warning is logged). Both are harmless to the reader
because `installedGames` is keyed by name, but the file grows and a corrupt list loses its other entries.

## Solution

Not part of the port. Skip an entry already listed, and move a corrupt file aside instead of overwriting it.
