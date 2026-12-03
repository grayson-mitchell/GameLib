---
created: 2026-12-04T00:00:00.000Z
title: "frozen_parity clears the replay CLI's environment, so on Windows the CLI's tempdir falls back to C:\\Windows and the test is red without write access there"
area: testing
files:
  - src-tauri/crates/gamelib-steampoll-cli/tests/frozen_parity.rs (replay() calls env_clear)
severity: minor
platform: windows
ready: code
---

## Problem

`cargo test -p gamelib-steampoll-cli --test frozen_parity` is red on the operator's Windows machine before any change
(measured during quick 261204-bjt planning and again at its execution): `replay install-bottle-handoff-1026-incomplete
failed`, `left: Some(2)`. Run directly, the CLI says `replay: tempdir: Access is denied. (os error 5) at path
"C:\\Windows\\.tmp…"` and exits 2.

The cause: `replay()` calls `env_clear()` before spawning the CLI. With no `TEMP` or `TMP` in the environment, Rust's
`std::env::temp_dir()` on Windows falls back to the Windows directory, which an ordinary user cannot write to, so the
CLI's tempdir cannot be created.

With only `SystemRoot`, `TEMP` and `TMP` passed (no profile variable), all 29 frozen streams replay equal to
`expected-ts` (quick 261204-bjt ran the comparison that way, before and after its change).

Not verified: whether CI's windows-latest leg is green (its runner may set something that survives, or the job may run
elevated). The engine, info, knownfix and launch CLI tests also call `env_clear` and were not measured.

## Solution

After `env_clear`, pass `TEMP` and `TMP` (and `SystemRoot`) back on Windows. That still sets no profile variable, so the
isolation `env_clear` is there for holds. Re-run `frozen_parity` on this machine, and measure the other `env_clear` CLI
tests the same way.
