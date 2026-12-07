---
created: 2026-12-05T12:00:00.000Z
title: "Steam bridge allowlist ships an empty knownBad list, so only CEG known-bad verdicts are reachable"
area: steam
files:
  - src/backend/storeManagers/steam/bridge/bridge-allowlist.json
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (the bundled allowlist read)
severity: minor
platform: any
ready: human
---

## Problem

The bundled `knownBad` list in `bridge-allowlist.json` is empty, so the bundled non-DRM known-bad reasons cannot be reached and the route's known-bad rows are exercised only through CEG. The Rust route reads the same file (D-18).

Source: 90.2-01 quirk 10; every recorded known-bad route case is the CEG one. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether the bundled list should carry entries (or the row be retired). If entries are added, record golden cases for a bundled non-DRM known-bad verdict.

## Resolution (2026-12-05)

Retired, not filled, in quick 261205-ugd, by user decision (2026-12-05): the user will test and debug every Windows game
in their library, and each one ends as a seed entry with `playVerified`, a known fix, or a debug todo. A curated
known-bad list would duplicate "verified", so the bundled list is gone. One source of truth for "does this title run"
remains: seed with `playVerified`, a known fix, or a debug todo.

`bridge-allowlist.json` keeps `"version": 2` with no knownBad key (D-04). The JSON is compiled into the same build as
all of its readers, so no reader of another version exists, and every reader ignores unknown keys (serde's default,
zod `z.object`'s strip mode, the census's plain `JSON.parse`). A bump to 3 would have edited three version checks
(`route.rs`, `gamelib-steamsvc/src/refresh_inputs.rs`, `allowlist.ts`) and the steamsvc version-1 rejection test, and
protected against nothing. `refresh_inputs.rs` never read the field; its test literal with a stray knownBad key stays,
as proof the reader tolerates an extra key.

Readers removed: the Rust route (`KnownBadEntry`, the `AllowlistFile`/`Allowlist` list fields,
`allowlist_known_bad_reason`, the bundled reason on `BridgeRouteInput` and the bridge-row known-bad notice flag); the
TS allowlist (the schema member, `KNOWN_BAD_REASONS` and `knownBadReason()`; `seedIds()` and `has()` remain); the TS
resolver's bundled-reason input in `bridgeRoute.ts`; and `meta/bridgeCensus.ts` (`loadKnownBad()`, the input field and
its row-1 branch; every known-bad row is now the CEG row and is not routed). The three list-only reasons went from Rust
`KnownBadReason`, TS `SteamBridgeKnownBadReason`, the `launchReplies` reply validator (a reply carrying one is now
rejected) and the three UI maps, and the strings `steam.bridge.knownBad.{doesNotRun,p2pRequired,win64Only}` went from
all 49 `gamelib.json` catalogues and all 48 `gamelib.mt.json` sidecars.

`drm-wrapped` stays, derived from the scan's CEG verdict or a known fix's `drm: "ceg"`, and route row 4 still sends it
to the bottle with its notice. `RouteReason::KnownBad`, the `known-bad` wire string and the `knownBadReason` field are
unchanged and now mean DRM only.

Evidence (macOS): `golden_route` 5 passed with `golden route: compared 105 floor 105` and
`golden route bridge-route: compared 53 floor 53`, unchanged. The new Rust test
`route_bundled_allowlist_still_reads_every_seed` passes (the `route::` filter is 12 passed, 11 before) and the whole
`gamelib-steamlaunch` crate is green (lib 70 passed); clippy `-D warnings` and fmt are clean. Jest: allowlist,
bridgeRuntime and bridgeRoute 75 passed; launchReplies, SteamBridgeRouteNotice, bridgeRouteDisplay,
steamBridgeRouteLine and bridgeRoute 294 passed (the new rejected case was red before the enum narrowed); bridgeCensus
and the four meta i18n suites 403 passed. `lint-translations:gamelib`: `23328 findings, 0 hard failures`, unchanged;
`i18n-churn-guard`: clean. `pnpm codecheck` is clean.

Commits: `e36b464b1` (the knownBad field and its readers), `d17113a57` (the reason taxonomy narrowed to drm-wrapped),
`62faf5158` (the catalogue strings and the census read).

Owed, not run: nothing live. Routing outputs are byte-identical (the bundled list was empty, so no recorded golden case
and no live title ever took a list-only reason).
