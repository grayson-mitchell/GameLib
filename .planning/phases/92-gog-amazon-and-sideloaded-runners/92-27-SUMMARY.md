---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 27
subsystem: rust-port
tags: [rust, gog, golden, host-paths, windows, wr-04, wr-06, gap-closure, d-13, d-15]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-14 run_gogdl idle bound and the activity table; 92-10 golden/runner; the 91 D-47 slash_after_placeholders precedent in gamelib-legendary"
provides:
  - "gamelib_gog::testing::{PATH_PLACEHOLDERS, HOST_WINDOWS, slash_after_placeholders, host_form, host_form_value, plain_root}: the one host-path helper set (contract below)"
  - "tests/host_paths.rs: 11 tests, both host arms of every helper on every OS, with the strings windows-latest printed in run 49049417490"
  - "tests/common/mod.rs: host_contexts(), kill_pid(), pid_alive() answered through gamelib_proc::probe::is_alive (zombie-aware)"
  - "golden_runner compares both sides through host_form_value"
  - "runner::resolve_in with an Option public directory (WR-04 fail-closed)"
  - "runner activity table keyed by owner and a 64-bit argv hash; only a record's creator finishes it (WR-06)"
  - "tests/activity_registry.rs: 3 tests in their own process; runner::{activity_records_live, activity_table_dump} behind the testing feature"
affects: [92-29, 92-30, 92-31, 92-32, 92-36]

actuals:
  tokens: 6900   # chars/4 over the added lines of the net diff in src-tauri (27671 chars)
  tasks: 3
  # MEASURED: git rev-list --count b12ac2cd12..HEAD is 3, all 92-27 commits. The docs commit follows.
  commits: 3
plan_head_before: b12ac2cd124c714943705ad42e7067f7dad0f830
plan_head_after: dd175fab8d9aeceb4a1847acbc014001336fa955

tech-stack:
  added: []
  patterns:
    - "A host-dependent comparison is a pure function taking the host as a bool (host_form(text, placeholders, host_windows)), never a #[cfg(windows)] block: both arms compile and are tested on every OS, and the darwin clippy ratchet sees every line"
    - "A test that asserts a real host path builds its expectation with Path::join in the host's form; only replays of other-OS recordings are normalised"
    - "A process-static table that serves joined callers keys by a hash of the argv, and only the call that created a record holds its finish guard"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/tests/host_paths.rs
    - src-tauri/crates/gamelib-gog/tests/activity_registry.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/testing.rs
    - src-tauri/crates/gamelib-gog/src/runner.rs
    - src-tauri/crates/gamelib-gog/src/game/keep_saves.rs
    - src-tauri/crates/gamelib-gog/tests/common/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_runner.rs

key-decisions:
  - "Decision A (host_form on a Windows host only): identity off Windows, so macOS and Linux stay byte-exact; on a Windows host both sides of a golden comparison read every backslash after a path placeholder as a slash, up to the next quote or newline (whitespace does not end it: `Application Support` has a space)"
  - "slash_after_placeholders and host_form share one private slash_tails walker that differs only in the character that ends a path (quote or whitespace, versus quote or newline); the 91 D-47 behaviour is unchanged"
  - "resolve_with was replaced by resolve_in (the only caller was resolve_bin); with None and a non-empty alternative it reuses resolve_runner_bin with an empty directory and a never-true exists, so the alternative handling (rejoin_alt) stays the info crate's"
  - "The WR-06 hash is std DefaultHasher over each argv word (str's Hash ends every word, so word boundaries count). A 64-bit collision would only share an idle bound between two runs of one owner; documented in the table's doc comment"
  - "Registry stays on for every unobserved run, not only bounded ones (documented): an idle-bound caller that joins an unbounded spawner must find the record the spawner's output stamps"

patterns-established:
  - "RED against the real code before the fix: the WR-04 tests were run once with the old None fallback put back (the relative probe was seen), and the WR-06 tests failed against the text-keyed table (the marker was in the dump; a dropped joiner made a second record)"

requirements-completed: [STO-02]

# Helper contract as built (for 92-29, 92-30, 92-31, 92-32)
---

# Phase 92 Plan 27: Host-path helpers, WR-04 and WR-06 Summary

One shared host-path helper set in `gamelib_gog::testing`, golden/runner replayed through it, the host-path unit tests in the host's form, gogdl and comet resolution that fails closed with no public directory (WR-04), and an activity table that holds no argv text (WR-06).

## Helper contract as built

In `src-tauri/crates/gamelib-gog/src/testing.rs` (behind the `testing` feature; the dev-dependency enables it for every integration test):

- `pub const PATH_PLACEHOLDERS: &[&str]` is `<HOME>`, `<CONFIG>`, `<BIN>`, `<ARCH>`, `<TOOLS>`, `<SCRATCH>`, `<INSTALL>` (measured over `tests/fixtures/golden`: `<HOME>` 1903, `<CONFIG>` 471, `<BIN>`/`<ARCH>` 305, `<TOOLS>` 105, `<SCRATCH>` 6, `<INSTALL>` 3; the other angle-bracket tokens there are redactions, not paths).
- `pub const HOST_WINDOWS: bool` is `cfg!(windows)`.
- `slash_after_placeholders(text, placeholders) -> String`: the 91 D-47 semantics (a path ends at a quote or whitespace; `\\` and `\` both become `/`).
- `host_form(text, placeholders, host_windows) -> String`: identity when `host_windows` is false; otherwise every `\\` and `\` after a placeholder becomes `/` up to the next `"`, `'`, newline or the end of the text.
- `host_form_value(&Value, placeholders, host_windows) -> Value`: `host_form` over every string, keys untouched.
- `plain_root(path) -> String`: `\\?\X:\...` becomes `X:\...`, `\\?\UNC\srv\share` becomes `\\srv\share`, anything else unchanged.

In `tests/common/mod.rs` (additive; 92-32 consumes; no wave-2 plan edits this file):

- `host_contexts() -> (EnginePlatform, InfoPlatform, Platform, &'static str)`: Windows and `"windows"` on a Windows host, else Mac and `"osx"`.
- `kill_pid(pid)`: `kill -KILL` on unix, `taskkill /F /PID` on Windows, errors ignored.
- `pid_alive(pid)`: `gamelib_proc::probe::is_alive`, so a zombie counts as gone.

## Floors printed

- `golden/runner replay compared 33 floor 33` (HEAD: 33 / 33)
- `real transcripts through run_gogdl compared 16 floor 16`
- No `*_FLOOR` constant is lower than at `b0f6d4c663` (checked with the plan's loop) and every `MANIFEST.json` floor is at or above its 92-end value. No floor was edited.

## Dispositions

- **WR-04: fixed.** `runner::resolve_in` takes the public directory as an `Option`. `None` answers a non-empty alternative, otherwise the fixed `runner binary not found`, and `exists` is never called. `resolve_bin` no longer turns a missing directory into an empty path. Two new unit tests (a recording `exists` closure sees no probe, for both `None` and `Some("")` alternatives; a non-empty alternative still answers).
- **WR-06: fixed.** `ACTIVITY` is keyed by the owner address and a 64-bit hash of the argv; no `--code` or `--password` text is held. `activity_for` reports whether it created the record and only the creator holds `FinishOnDrop`, so a cancelled joiner cannot mark a live run finished.
- **IN-01: accepted** (a judgment call; the seam is owed to a later op, D-13). WR-06 removes its secret cost: the table no longer holds argv text.
- The six host-path unit tests (five in `runner.rs`, one in `keep_saves.rs`) now build their expected paths with the host's `join`, so they pass on windows-latest; production join behaviour is unchanged.

## Deviations from Plan

### Auto-fixed Issues

None in the code. Three verification-environment notes:

**1. [Scope boundary] The plan's clippy gate is red at HEAD on this toolchain, in files this plan does not own**
- **Found during:** Task 1 verify (`cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings`)
- **Issue:** `clippy::enum_variant_names` on `Failure` in `src/game/import.rs:47` (92.1-05), and a `dead_code` error on `Site.prefix` in `tests/http_requests.rs:164`. Neither file is touched by 92-27. rustc is 1.99.1.
- **Action:** not fixed (out of scope). Clippy was run over exactly the targets this plan touches (`--lib` and the test binaries `host_paths`, `golden_runner`, `runner_stub`, `shutdown_stub`, `launch_stub`, `idle_bound`, `activity_registry`, `login_stub`) with `-A clippy::enum_variant_names`, and was clean. Logged in `deferred-items.md`.

**2. [Plan verify script] The floor loop's grep pattern**
- The plan's loop (`const $n usize`, with `$n` already carrying the colon) is correct as written; a first hand run of mine doubled the colon and printed false `FLOOR-LOWERED` lines. The plan's exact form prints nothing.

**3. [Process] Verification ran under shared-target contention**
- Another session was building in the same `src-tauri/target`, so cargo runs were slow (several minutes each); results were not affected.

## Known Stubs

None.

## Threat Flags

None. The threat register's T-92-146 (WR-04), T-92-147 (WR-06), T-92-148 (host_form identity off Windows, both sides normalised, placeholders only, vectors in `host_paths.rs`) and T-92-149 (floors) are each mitigated as planned.

## Verification

- `cargo test -p gamelib-gog --test host_paths --test golden_runner`: ok (11 and 4 passed).
- `cargo test -p gamelib-gog --test runner_stub --test shutdown_stub --test launch_stub`: ok.
- `cargo test -p gamelib-gog --lib -- runner:: game::keep_saves::`: 17 passed. `cargo test -p gamelib-gog-cli`: ok.
- `cargo test -p gamelib-gog --test activity_registry --test idle_bound --test runner_stub --test golden_runner --test login_stub`: ok.
- `cargo fmt --check -p gamelib-gog`: clean. No prettier check: every changed path is `.rs` (prettier reports no parser).
- The windows-latest proof of these tests is 92-36's CI run (not run here).

## Self-Check: PASSED

- Files: `testing.rs`, `host_paths.rs`, `activity_registry.rs`, `common/mod.rs`, `golden_runner.rs`, `runner.rs`, `keep_saves.rs` all present.
- Commits: b84250376a, a41c312c15, dd175fab8d are ancestors of HEAD.
