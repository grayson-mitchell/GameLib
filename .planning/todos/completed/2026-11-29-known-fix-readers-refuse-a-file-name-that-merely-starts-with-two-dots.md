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

## Resolution (2026-12-04)

Closed by quick 261204-5kv (commits 9ad95b821 for the Rust owners and c6f98a09f for the TS twin).

- The rule. `reader.rs` `contained` refuses an empty relative path or any segment that is not `Component::Normal`
  (`..`, `.`, a root or a prefix), and keeps nested names, as the TS did. `launch.rs` `escapes` refuses the install
  folder itself, a first `/` segment that is exactly `..`, or an absolute path. Both compare segments as
  `remote.rs` `contained_dest` does; unlike `contained_dest`, `contained` still accepts a nested name. So
  `..dots-gog.json` is read and an `exeOverride` of `..patched.exe` inside the install folder is used.
- The twin changed too, per D-20: `knownFixTwins.ts` `readFixesFileWithin` and `escapes` test
  `split(sep)[0] === '..'`, so on POSIX `..\x-gog.json` is one name, as in Rust on POSIX, and on win32 `..\x` is
  still a `..` segment, as in Rust on Windows.
- The one golden change. The todo's planning note was wrong on one case: reader `traversal-backslash` (`..\x`) was
  recorded on POSIX, where `..\x-gog.json` is one name, and the old text rule refused it with 12 warnings. Under the
  segment rule the POSIX legs warn nothing; the Windows legs still match the recording. It is recorded as the delta
  `two-dot-name-is-inside-the-layer`, derived on the want side in both replays (`golden_reader.rs`
  `two_dot_name_is_inside` and the vectors test's `twoDotNameIsInside`/`wantReader`) with an explicit host flag, and
  pinned on both arms on any host. `backslash-appname-is-host-dependent` was corrected, because it claimed the POSIX
  recording warned nothing. No recorded golden JSON was edited, and no launch_overrides case changed.
- RED at HEAD (Rust, `cargo test -p gamelib-knownfix --lib`: 56 passed, 4 failed):
  `normalize_resolves_dots_and_stays_at_the_root` (`left: None`, `right: Some("/d/..x.json")`),
  `a_file_name_that_merely_starts_with_two_dots_is_read_and_a_traversal_still_warns` (unwrap on None),
  `an_override_named_with_two_leading_dots_inside_the_install_folder_is_used` (`left: None`, right the install's
  `..patched.exe`), and `relative_text_walks_up_and_down_like_node` (on `!escapes("..patched.exe")`). All green now.
- Guard mutation: passing `true` in place of `!cfg!(windows)` in `every_reader_golden_replays` failed it on this
  Windows host with `1 of 125 cases differ:` / `traversal-backslash: events`. Restored and re-run green.
- RED at HEAD (TS, against the HEAD twin): 2 failed, `reads a file whose name only begins with two dots and warns
  nothing` and `uses an exeOverride named ..patched.exe inside the install folder`. Green now.
- Run on this Windows host: the whole gamelib-knownfix crate (10 ok lines, 0 failed; lib 60, golden_reader 8,
  golden_launch_overrides 3) including both pin arms, gamelib-knownfix-cli (0 failed), gamelib-launch
  `golden_builders` (5 passed), rustfmt and clippy on 1.99.1 (clean), the vectors file
  (`Tests: 267 skipped, 12 passed, 279 total`), and the related-suites jest diff (0 new failing suites; 19
  pre-existing Windows-local failures before and after).
- Owed, not observed here: the POSIX arm of `every_reader_golden_replays` on the macos-latest and ubuntu-latest legs
  of `rust-test.yml`, and the `describeSkipOnWindows` twin replays on ubuntu jest.
- The three other ported sites are filed as
  `2026-12-04-depot-engine-and-scan-containment-refuse-a-name-that-merely-starts-with-two-dots.md`.
