---
created: 2026-11-29T12:00:00.000Z
title: "Steam enrichment pushes the enriched entry to the renderer and persists no steam_library bytes"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/gameMetadata.ts
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
---

## Problem

`enrichOnce` (`gameMetadata.ts`) writes the metadata store, sets the library Map entry and sends `pushGameToLibrary`,
but it never writes `steam_library`. The enriched owner_meta keys reach `steam_library.json` only when something else
persists the Map (a poll, a Refresh). A quit before that loses them from the file, though the metadata store still holds
them.

Found by golden/enrichment (89-04): every enriched case records a `steam_metadata` write and no `steam_library` write,
and the file's sha256 equals the seed's.

## Copied, not fixed (D-20)

`Owner::apply_enrichment` (89-08) copies it: the entry is merged and pushed with `PersistClass::Skip`, so the golden
replays byte for byte. The entry is in the owner's memory, so the next change of any entry writes it.

## Fix

Persist enrichment on the coalescing schedule (`PersistClass::Coalesced`). That changes the bytes of
`golden/enrichment` for every enriched case, so it is a deliberate golden update with a delta naming it, not a quiet fix.
Phase 90 ports `enrichOnce` onto `apply_enrichment`; decide it there.

## Resolution (2026-12-03)

`Owner::apply_enrichment` is on the coalescing schedule, so an enriched entry is in `steam_library.json` after the window and the next boot no longer fetches the game again. Quick 261203-chy, commits 011ee4994 (tests) and 788c2aca6 (fix), with b33d52f6b and 6ef537a13 for the change after shutdown below. The four cases the owner now writes (`enrichment--delisted`, `--existing-entry`, `--metadata-written-during-fetch` and `--install-moved-during-fetch`) are named in `golden/enrichment/deltas.json`; the replay keeps two lists, the cases whose entry differs from the TS and the cases the owner writes, and asserts that together they are exactly the keys of that file.

What the todo had wrong: it understated the effect (an entry that came back from the file without `art_cover` is fetched from the store again at the next boot, `games.ts` `artNeverFetched`; persisting it ends that), and "every enriched case" is four of the five that push: `enrichment--absent-entry` stays as it is, because the owner never creates an entry. `enrichOnce` already calls the owner (89-17), so there was nothing to port in Phase 90.

Write bound: the window closes after 300 ms of quiet and at the latest 2 s after its first change, so a pass of duration T makes at most T / 2 s + 1 library writes while games land less than 300 ms apart, and never more than one per enriched game. Pinned by `persist_window.rs`: 409 games 100 ms apart made 20 library writes in 41 s (ceiling 21), and 10 games 1 s apart made exactly 10.

Change after shutdown: the coalescer ends when the shutdown token is cancelled, while the sidecar lives until the children stage, so an enrichment landing in between would have held `steamlib-persist` to the drain deadline and lost its bytes. A `Coalesced` change after the token is cancelled now writes before its op returns (`Owner::after_op`).

Evidence (run on Windows, `gamelib-steamlib` only; the live app was not run). The new and changed tests failed for the planned reasons before each fix, then passed. After: the whole crate 155 passed with 0 failed, `cargo fmt --check` and `cargo +1.99.1 clippy -p gamelib-steamlib --all-targets -- -D warnings` clean, `cargo check -p gamelib-steamsvc` clean, `steamLibPortComplete.test.ts` 62 passed, and the only golden files changed are three `deltas.json` (no recorded case, no `MANIFEST.json`).
