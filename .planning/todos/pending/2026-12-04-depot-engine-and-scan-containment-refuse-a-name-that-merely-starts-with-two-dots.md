---
created: 2026-12-04T00:00:00.000Z
title: "The depot, bottle-path and scan containment checks still refuse a name that merely starts with two dots"
area: backend
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-depot/src/post.rs (is_contained)
  - src-tauri/crates/gamelib-engine/src/bottles/paths.rs (is_inside)
  - src-tauri/crates/gamelib-scan/src/contain.rs (the first-component check)
---

## Problem

Quick 261204-5kv made the known-fix readers (`reader.rs` `contained`) and the launch override check (`launch.rs`
`escapes`) compare path segments, as `remote.rs` `contained_dest` has since quick 261129-cn2. Three other ported
sites still treat a name that only begins with two dots as traversal. From what planning read:

- `gamelib-depot/src/post.rs` `is_contained` (around line 103): a first relative part beginning with two dots is
  refused, and its doc says it ports the TS `rel.startsWith('..')` quirk on purpose (its caller cites T-73-14). So a
  depot file named like `..foo` at the install root would be treated as traversal.
- `gamelib-engine/src/bottles/paths.rs` `is_inside` (around line 53): a string-based text-prefix test on the
  resolved relative path (`!rel.starts_with("..")`).
- `gamelib-scan/src/contain.rs` (around line 71): realpath-based, and it explicitly refuses a first
  `Component::Normal` beginning with two dots. Its TS twin in bridgeScan was fixed by quick 261026-ku9, so check
  whether the port kept the old rule on purpose.

## Why it is minor

No live consequence is known: no shipped depot, bottle or scan path is known to hold a name that begins with two
dots.

## Fix

Compare path segments as `gamelib-knownfix` `contained`/`escapes` now do (quick 261204-5kv). Before changing each
crate, re-check its goldens, deltas and any TS twin (D-20: a twin changes with its Rust owner and a named delta).
Record any golden change in that slice's `deltas.json` in the same commit.

Not done in 261204-5kv because each site is a different shape with its own goldens and twins, and that item was
scoped to the known-fix crate.
