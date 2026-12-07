---
created: 2026-11-25T14:00:00.000Z
title: "os-release: a quoted VERSION_ID and any single-quoted value keep their quotes in the System Information OS line"
area: info
files:
  - src/backend/utils/systeminfo/osInfo/linux.ts:45-54 (stripQuotes is applied to NAME, PRETTY_NAME and VERSION but not to VERSION_ID or VERSION_CODENAME, and only strips double quotes)
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/os-release-quoted-version-id-keeps-its-quotes/result.json
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/os-release-single-quotes-are-kept/result.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-05 system-information golden (D-20: kept as recorded, not fixed there).
When an os-release file has no `VERSION=` line, the OS version is built as `VERSION_ID VERSION_CODENAME` without
stripping quotes, so `VERSION_ID="22.04"` reads `"22.04" jammy`. `stripQuotes` also only knows double quotes, so
`NAME='X'` keeps its single quotes. The spec allows both quoting styles.

## Solution

Not part of the port. After the Rust parser replays the golden, decide the quoting rule (strip both quote styles on
every field) in the Rust parser and the golden together, in one deliberate change recorded in `deltas.json`.

## Resolution

Fixed 2026-11-29 (commits `80e306c5e` and `dafb81bfe`). The TS half has no target:
`src/backend/utils/systeminfo/osInfo/linux.ts` no longer exists and nothing under `src/` parses os-release, so the fix is
in `src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs` only. The quoting rule has three parts:

1. Every field the parser reads (`NAME`, `PRETTY_NAME`, `VERSION`, `VERSION_ID`, `VERSION_CODENAME`) is unquoted. Before,
   only the first three were, so the `VERSION_ID VERSION_CODENAME` fallback printed raw quotes.
2. Unquoting removes exactly one enclosing pair of the same quote character, `"` or `'`, the two styles the os-release
   spec allows. A quote at one end only, or mismatched ends (`"x'`), is kept as written, and the inside is not touched.
3. A field that is empty after unquoting counts as absent, as an unquoted empty value does. Without this, rule 1 would
   turn `VERSION_ID="22.04"` with `VERSION_CODENAME=""` into `22.04 ` (trailing space), and `VERSION=""` would block the
   `VERSION_ID VERSION_CODENAME` fallback.

Exactly two golden cases changed: `os-release-quoted-version-id-keeps-its-quotes` (now `OS: Quoted 22.04 jammy (linux)`)
and `os-release-single-quotes-are-kept` (now `OS: Quoted OS 9 (linux)`). Each goes through its own `os-release-unquoted`
entry in `deltas.json`, with its reason. The case ids name the TS behaviour and stay as recorded, and the `expected/`
files, `cases.json` and `MANIFEST.json` stay as the TS recorded them, because the TS oracle recorder is deleted. The
harness swaps `systemInfo.OS` and the `OS: ` line of the text before it compares, and fails a stale entry. It also fails
any successful read whose OS name or version starts or ends with a quote, over all 94 cases.

Counts: `sysinfo::os_info` 7 (was 4), `gamelib-info` lib 199 (was 196), `golden_sysinfo` 4 tests over 94 cases (adp's
`spawn-failure-falls-back` test brought it from 3 to 4 before this change). rustfmt and clippy `--all-targets -D warnings`
are clean.
