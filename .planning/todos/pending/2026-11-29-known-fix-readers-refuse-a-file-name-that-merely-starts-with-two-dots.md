---
created: 2026-11-29T00:00:00.000Z
title: "The known-fix reader's `contained` and the launch `escapes` still refuse a name that merely starts with two dots"
area: backend
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-knownfix/src/reader.rs (contained)
  - src-tauri/crates/gamelib-knownfix/src/launch.rs (escapes)
---

## Problem

After quick 261129-cn2 the fetcher writes `<fixes>/..dots-gog.json`. `reader.rs` `contained` (around lines 122-138)
still applies the two-dot text-prefix test to the joined relative path, so every layer refuses to read that file and
warns as if it escaped.

`launch.rs` `escapes` (line 78) applies the same test, so an `exeOverride` named like `..patched.exe` inside the
install folder is refused.

## Why it is minor

No store id starts with two dots, and such an exe name is unusual.

## Fix

Compare path segments, as `remote.rs` `contained_dest` now does. At planning, no reader or launch-overrides golden case
used a two-dot name, but re-check before changing either, and record any golden change in that slice's `deltas.json` in
the same commit.

## Same quirk ported elsewhere (seen by grep, not examined)

- `gamelib-depot/src/post.rs` `is_contained` (line 108; its doc says it ports the TS quirk on purpose);
- `gamelib-engine/src/bottles/paths.rs` (line 53);
- `gamelib-scan/src/contain.rs` (line 71). Its TS twin in bridgeScan was fixed by quick 261026-ku9, so check whether
  the port kept the old rule on purpose.
