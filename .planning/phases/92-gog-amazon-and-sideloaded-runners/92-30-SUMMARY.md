---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 30
subsystem: rust-port
tags: [rust, gog, golden, host-paths, windows, launch, hooks, saves, gap-closure, d-15]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-27 gamelib_gog::testing::{host_form_value, PATH_PLACEHOLDERS, HOST_WINDOWS, plain_root}"
provides:
  - "launch_golden::same_on_host: the one rig comparison, both sides through host_form_value"
  - "golden_launch, golden_hooks and golden_saves compare host-independently (identity on macOS and Linux)"
  - "saves_stub expects the plain (not verbatim) form of the canonicalised save folder"
affects: [92-36]

actuals:
  tokens: 1000   # chars/4 over the added lines of the net diff in src-tauri (4018 chars)
  tasks: 3
  # MEASURED: git rev-list --count 58e4cfde46..HEAD is 3, all 92-30 commits. The docs commit follows.
  commits: 3
plan_head_before: 58e4cfde46e344e6475236feebcfae0cf3d0d483
plan_head_after: 0bf16e9b08ee9bfb679bedd5ae8e5995217a22c2

tech-stack:
  added: []
  patterns:
    - "A rig that drives several replays owns one comparison helper (same_on_host); each replay calls it at every Rust-versus-golden check, and the failure text keeps the raw values"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-gog/tests/launch_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_launch.rs
    - src-tauri/crates/gamelib-gog/tests/golden_hooks.rs
    - src-tauri/crates/gamelib-gog/tests/golden_saves.rs
    - src-tauri/crates/gamelib-gog/tests/saves_stub.rs

key-decisions:
  - "golden_saves wraps inside its single `same` function rather than at each call site: every Rust-versus-golden facet there already goes through it"
  - "saves_stub's `seed` returns the plain form of the canonicalised folder, so every expectation in the file (and the locations it feeds back to gog_default_save_paths and gog_sync_saves) is the one plain shape; production's answer is untouched"

requirements-completed: [STO-02]
---

# Phase 92 Plan 30: Launch, hooks and saves comparators through the host-path helper Summary

The launch, hooks and saves replays now compare Rust and recording through `host_form_value` on both sides, and the saves stub expects the plain save folder, so these four test binaries no longer depend on the host's path separator or the verbatim `\\?\` prefix.

## Comparison points changed

- **`tests/launch_golden/mod.rs`:** new `pub fn same_on_host(got, want) -> bool` over `host_form_value(.., PATH_PLACEHOLDERS, HOST_WINDOWS)` on both sides, with a doc comment naming D-15 and run 49049417490.
- **`tests/golden_launch.rs`:** six checks use it: the answer, the gogdl run results, the runner calls, the delivered output, every facet in the facet loop (launcherCalls, wineCommands, spawnAsync, rust, statusUpdates, dialogs, bus, logs, writerLines, storeWrites, comet, http), and the timeline order (as a JSON array of strings). The `case` id check, the known-keys check and the shutdown drain are not path comparisons and are unchanged.
- **`tests/golden_hooks.rs`:** the same six checks, including the facets at the old line ~584.
- **`tests/golden_saves.rs`:** `same` wraps both sides in `host_form_value`; it carries every facet (result, logTargets, winepath, log, stores). `%APPDATA%\..\LocalLow/Oracle` is not after a placeholder, so it keeps its recorded backslashes. The other asserts in the file compare values the tests build themselves, not goldens, and are unchanged.
- **`tests/saves_stub.rs`:** `seed` returns `PathBuf::from(plain_root(canonicalize(saves)))`; on macOS and Linux `plain_root` is the identity.

## Floors printed (macOS)

- `launch compared 56 floor 56` (`golden_launch`: 12 passed)
- `hooks compared 29 floor 29` (`golden_hooks`: 8 passed)
- `saves compared 61 floor 61` (`golden_saves` 9 passed, `saves_stub` 3 passed)
- The floor loop against `b0f6d4c663` printed nothing; the `hooks`, `launch` and `saves` `MANIFEST.json` files hold `floor >= 29 / 56 / 61` and `count >= floor`. No fixture was edited and no floor changed.

## Deviations from Plan

### Auto-fixed Issues

None in the code. One verification-environment note, already recorded for 92-27/28/29:

**1. [Scope boundary] The plan's clippy gate is red at HEAD on this toolchain, in a file this plan does not own**
- **Found during:** Task 1 verify (`cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings`)
- **Issue:** `clippy::enum_variant_names` on `Failure` in `src/game/import.rs:47` (92.1-05) fails the lib; `tests/http_requests.rs:164` has the `dead_code` field. Neither file is touched by 92-30 (both are in `deferred-items.md`).
- **Action:** clippy was run over exactly the targets this plan touches (`--test golden_launch --test golden_hooks --test golden_saves --test saves_stub`, `--all-features --no-deps`) with `-A clippy::enum_variant_names`; it printed no warning or error. `cargo fmt --check -p gamelib-gog` is clean. No prettier check: every changed path is `.rs` (no parser).

## Known Stubs

None.

## Threat Flags

None. T-92-154 (both sides normalised, placeholders only, identity off Windows, failure text prints raw values, no fixture edited) and T-92-155 (floors held, checked against `b0f6d4c663`) are each mitigated as planned.

## Verification

- `cargo test -p gamelib-gog --test golden_launch`, `--test golden_hooks`, `--test golden_saves --test saves_stub`: ok at the floors above.
- The windows-latest proof (the 50 launch and 18 hooks cases that differed by separators, the saves variable case, and the `\\?\` stub assertion) is 92-36's CI run; not run here.

## Self-Check: PASSED

- Files modified exist: the five paths above (FOUND).
- Commits `1f2d071069`, `3e6dfeb9ad`, `0bf16e9b08` are ancestors of HEAD (FOUND).
