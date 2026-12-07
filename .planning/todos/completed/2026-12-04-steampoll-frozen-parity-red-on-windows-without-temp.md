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

## Resolution (2026-12-04)

Closed by quick 261204-l6u (commit 20ac345d7).

- What changed:
  - Both steampoll-cli test files (cli.rs, frozen_parity.rs) spawn through `tests/support/cleared_env.rs` `clear`. It
    clears the environment and then, on Windows only, passes back `TEMP`, `TMP` and `SystemRoot` from the test process
    (`WINDOWS_KEPT`). It passes no profile variable, and on Linux and macOS it adds nothing. It is included by
    `#[path = "support/cleared_env.rs"]`, the gamelib-depot precedent, so no Cargo.toml or Cargo.lock change.
  - A guard test in cli.rs (`the_cleared_cli_environment_keeps_only_the_windows_temp_basics`) asserts that shape at
    runtime: no child key is one of the eight fake-home keys (case-insensitive), every key is in `WINDOWS_KEPT` and
    set, `TEMP` and `TMP` equal the test process's values on Windows, and the set is empty elsewhere.
- The cause, confirmed:
  - The Windows temp-dir lookup reads `TMP`, then `TEMP`, then `USERPROFILE`, then falls back to the Windows directory.
    With all three cleared, the replay's `tempfile::tempdir()` (replay.rs:608) went to `C:\Windows`.
  - Probes on the built binary (at planning, `env -i`): empty environment exit 2; `SystemRoot` alone exit 2; `TEMP`
    and `TMP` alone exit 0; all three exit 0.
  - So `SystemRoot` is not needed by the replay. It is passed as the item asked, as a system variable, not a profile
    one.
- RED and GREEN on this non-elevated Windows host (`cargo test -p gamelib-steampoll-cli --locked --no-fail-fast`):
  - HEAD df3545311: `ok. 0 passed`, `FAILED. 5 passed; 4 failed`, `FAILED. 0 passed; 1 failed` (5 failing names).
  - RED step (`clear` only clears): `FAILED. 5 passed; 5 failed` and `FAILED. 0 passed; 1 failed` (6 failing names):
    the guard (`TEMP is not passed back to the child`, `left: None`) plus the same five, still `Access is denied ...
    C:\Windows\.tmp…`.
  - After: `ok. 0 passed`, `ok. 10 passed`, `ok. 1 passed`, 0 failing names. All 29 frozen timelines replay equal to
    `expected-ts` except the ledgered records (the existing assertion).
  - Leak gate: after a full cli.rs plus frozen_parity.rs run (exit 0), 0 `.tmp*` directories newer than a marker in
    `%TEMP%`, so 0 leftover `libraryfolders.vdf` (33 or more would mean a leak).
  - rustfmt `--check` clean, clippy 1.99.1 `--all-targets` 0 warnings. Cargo.toml, Cargo.lock, the CLI's `src/` and
    the fixtures unchanged.
- The census of every `env_clear` in src-tauri:
  - The 11 CLI test files, run with `--test cli` (and `--test frozen_parity`): engine-cli 8, info-cli 11,
    knownfix-cli 9, launch-cli 8, scan-cli 5, steamcm-cli 7, steamfiles-cli 4, store-cli 9 and wine-cli 5 passed;
    steampoll-cli cli.rs `5 passed; 4 failed` and frozen_parity.rs `0 passed; 1 failed`. Only steampoll-cli was red,
    so only it changed.
  - The other nine stay green because those tests create no temp dir: store-cli passes `--scratch`, info-cli's drift
    tests do not reach `Profile`, and a FakeHome's `USERPROFILE` would come first anyway (lookup order, not measured).
  - The non-CLI sites are unix- or macOS-gated (gamelib-launch spawn_async_real.rs, gamelib-shortcuts
    run_sh_quoting.rs, gamelib-steampoll dispatch.rs and monitor.rs, gamelib-proc children.rs and kill_tree.rs), or are
    production code with an explicit env (gamelib-launch game/spawn.rs, gamelib-proc spec.rs).
- Where the helper lives: crate-local, because one crate needed it. If a second crate's tests need it, it moves to
  gamelib-testutil beside `FakeHome`. That crate's `apply` doc already leaves the environment clear to the caller.
- The latent trap, honestly: any of the nine CLIs whose test starts creating a temp dir with no FakeHome applied will go
  red the same way on a non-elevated Windows host.
- Enforcement, honestly: CI's windows-latest is elevated, so it passed before this fix and cannot catch a regression of
  the red itself; the guard test catches dropping `TEMP`/`TMP` on any leg. On Linux and macOS the helper is a no-op by
  construction, and the guard test asserts an empty set there. Those legs are owed to CI (rust-test.yml:143) and were
  not run here.
- Phase 83 deferred-items.md:8 is marked resolved, and the 9n8 Resolution's "the same 5 failures" now has a cause and
  a fix.
