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

## Resolution (2026-12-04)

Closed by quick 261204-7jd (commits c42cb6457 for depot and its TS twin, ef3c365f8 for the engine and its twin,
837829a4b for scan).

- The rule per site. All three now compare segments, as gamelib-knownfix `contained` and `escapes` do since
  261204-5kv.
  - depot `post.rs` `is_contained` keeps the root-prefix test and refuses a relative part that is exactly `..`. A
    file named `..foo` or `a/..b` resolves inside the install root, and a `..foo` symlink target beside its link is
    accepted.
  - engine `bottles/paths.rs` `is_inside` refuses an empty remainder or a `/` segment that is exactly `..`. A
    directory named `..x` under the pinned-engine root is inside.
  - scan `contain.rs` `contained_real` refuses any relative component that is not `Component::Normal` (after the
    canonicalize, strip_prefix and empty-remainder checks). A scanned exe named `..foo` is answered with its real
    path.
- Twins (D-20). depotPaths.ts `resolveContainedPath` and twin.ts `isInside` changed in the same commits as their
  owners, both as `relative(...).split(sep)[0] === '..'` (the knownFixTwins.ts form).
  - depotPaths.ts counts as a twin because bridge/originalRestore.ts and the shared-redist installscript path act on
    files the Rust depot job writes: if only the Rust changed, TS would refuse a `..foo` file Rust had written.
  - Scan had none. drmScanExe.ts `containedReal` was deleted in 63-14, and `stubRustScan` already answers with
    bridgeScan's `isContainedWithin`, a segment rule since 261026-ku9. The port kept the old rule only as 63-01's
    quirk parity, so after this the Rust agrees with its test double.
- Goldens and deltas: none changed in any of the three crates, because no recorded case holds a two-dot segment
  (planning grep, 0 hits; the engine's only two-dot strings are sanitiser vectors that never reach `is_inside`). So
  no deltas.json was written. `git status` over each crate's `tests/` stayed empty.
- RED at HEAD:
  - depot, `cargo test -p gamelib-depot --test post`: `FAILED. 51 passed; 1 failed`,
    `contain::a_name_that_only_begins_with_two_dots_is_inside` (unwrap on `PathTraversal { message:
    "downloadDepotFiles: rejected path-traversal filename \"..foo\" (escapes /install/root)" }`).
  - depotPaths.test.ts: `1 failed, 12 passed, 13 total`, `accepts a file whose name only begins with two dots (quick
    261204-7jd)` (threw `rejected path-traversal filename "..foo"`).
  - engine, `--lib bottles::paths`: `FAILED. 3 passed; 1 failed`,
    `inside_means_strictly_below_the_root_after_resolving` at paths.rs:111 (the flipped `..x/y` line).
  - scan, `--lib contain`: `FAILED. 8 passed; 1 failed`, `a_child_whose_name_only_begins_with_two_dots_is_inside`
    at contain.rs:177 (`r.real.is_some()`).
  - twinVectors `-t 261204-7jd`: `1 failed, 24 skipped, 2 passed, 27 total`, `keeps a wineserver under <root>/..x`
    (`Received: null`).
- Depot guard mutation: with `is_contained`'s segment test made never to refuse, `traversal_rejected` failed at
  tests/post.rs:399, the root-`..` line (`resolve_contained_path(Path::new(".."), "../x").is_err()`), so that
  assertion reaches the new branch. Restored from a scratchpad copy and re-run green (`ok. 52 passed`).
- Run on this Windows host, all green: gamelib-depot (18 ok lines; lib 84, post 52, golden 1), gamelib-engine (21 ok
  lines, 0 failed; lib 174, twin_vectors 9; every golden_* binary runs 0 here), gamelib-scan and gamelib-scan-cli (5
  ok lines, 0 failed; scan lib 95), rustfmt and clippy 1.99.1 over the three crates, depotPaths.test.ts (`13 passed,
  13 total`), the new twinVectors describe (`3 passed`), the shim schedule (`34 passed, 34 total`), and both
  related-suites diffs (0 new failing suites: depot 118 suites with 17 pre-existing Windows-local failures before and
  after; twin 161 suites with 26 before and after).
- Owed, not observed here: the engine's cfg(unix) golden_* binaries and the `bottle_twin` replay on rust-test.yml
  macos-latest and ubuntu-latest; scan's unix-only symlink tests; the twinVectors bottle replays (6 red here before
  and after for host-path reasons) on ubuntu jest.
- The TS-only sites that still use the two-dot text-prefix test (23 non-test lines at the census, led by
  rendererPathGuard `assertContainedPath`) are filed as
  `2026-12-04-ts-containment-checks-refuse-a-name-that-merely-starts-with-two-dots.md`.
