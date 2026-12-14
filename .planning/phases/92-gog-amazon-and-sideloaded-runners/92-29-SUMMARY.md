---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 29
subsystem: gog-golden-replays
tags: [gog, golden, windows, host-form, gap-closure]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-27's gamelib_gog::testing host-path helpers (host_form_value, host_form, slash_after_placeholders, PATH_PLACEHOLDERS, HOST_WINDOWS)"
provides:
  - "golden_auth, golden_library, golden_library_init, golden_library_reads (via the shared rig) and golden_presence_playtime compare every Rust value against its recording through the host-form helper on both sides"
  - "golden_auth and the library rig no longer carry a private copy of the placeholder-slash helper"
affects: [92-36]

requirements-completed: [STO-02]

actuals:
  tokens: 1045   # chars/4 over the added lines of the net diff in src-tauri (4179 chars)
  tasks: 3
  # MEASURED: git rev-list --count 80b615144f..HEAD is 3, all 92-29 task commits. The docs commit follows.
  commits: 3
plan_head_before: 80b615144fa1bf8a470040f28a5d6184b87ef1ab
plan_head_after: 739eeb688a62299a1c18eddebade198c028b726a

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-gog/tests/golden_auth.rs
    - src-tauri/crates/gamelib-gog/tests/library_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_presence_playtime.rs

key-decisions:
  - "Every comparison point goes through the helper, not only the one CI named: `same` in each file wraps both sides in host_form_value, so the stores, disk, memory, emits, extra, log, result and runner-call comparisons that never ran on Windows are covered"
  - "The library rig's timeline and log-line comparisons (plain string lists, outside `same`) use host_form on both sides; the delta-extra-log match does too"
  - "presence_playtime's `same_file` (store documents compared as compact bytes, key order counting) reads both sides' compact text through host_form, preserving the byte-order check"
  - "The library rig's own slash_after_placeholders copy was replaced by the testing:: one as well (same 91 D-47 semantics), beyond the plan's golden_auth-only requirement"

patterns-established:
  - "A golden comparison of other-OS recordings wraps both sides; a string-list or byte-text comparison outside `same` uses host_form directly"
---

# Phase 92 Plan 29: Auth, library and presence/playtime goldens host-independent Summary

The auth, library (three binaries over one rig) and presence/playtime replays now compare through the 92-27 host-form helper on both sides, so a darwin recording replayed on windows-latest compares equal; macOS and Linux stay byte-exact (the helper is the identity off Windows).

## Comparison points changed per file

- `tests/golden_auth.rs`: `same` (every field of the case, including all four `check_call` fields, stores, `loginWindow`, emits and the `logs` tuple list, which all route through it) wraps both sides in `host_form_value`; the private `slash_after_placeholders` is deleted and `Roots::normalise` calls `gamelib_gog::testing::slash_after_placeholders`.
- `tests/library_golden/mod.rs` (the rig behind golden_library, golden_library_init and golden_library_reads, also refresh_flight and mirror): `same` wraps both sides (this covers result, runner calls, `delivered`, sleeps, emits, runnerLog, store.after, memory, disk, extra, `extra.libraryFile`); the timeline lists and the log-line tuples are compared after `host_form` on both sides, including the delta extra-log match; the rig's private placeholder-slash copy is replaced by the `testing::` one. The `replace('\\', "/")` disk-key normalisation stays.
- `tests/golden_presence_playtime.rs`: `same` wraps both sides (timeline, log, runner calls, stores' changed-file list); `same_file` compares compact store text through `host_form`. `DELTAS` and `PENDING_DELTAS` untouched.
- `golden_library.rs`, `golden_library_init.rs`, `golden_library_reads.rs`: no edit needed. Their Rust-versus-recording comparisons all run through the rig; the remaining `==` sites compare names, counts or hand-written delta strings (golden_library_reads.rs:544 compares a recorded count line, no path).

## Floors printed (macOS)

- `golden/auth replay compared 49 floor 49`
- `golden/library core replay compared 32 floor 32`
- `library init compared 14 floor 14`
- `library reads compared 47 floor 47`
- `presence_playtime compared 65 floor 65`
- No `*_FLOOR` constant is lower than at `b0f6d4c663` (the plan's loop prints nothing); MANIFEST floors auth 49, library 93, presence_playtime 65 hold with count >= floor; no fixture changed.

## Verification

All five binaries green on macOS (auth 14 tests, library 16, init 13, reads 24, presence_playtime 7); refresh_flight and mirror, which share the library rig, also green (11, 7). Clippy `-D warnings` clean over every touched test binary and the rig's other consumers; `cargo fmt --check -p gamelib-gog` clean. Windows proof is 92-36's CI run.

## Deviations from Plan

### Auto-fixed Issues

None in the code. One verification-environment note, repeated from 92-27/28:

**1. [Scope boundary] The plan's clippy gate is red at HEAD in files this plan does not own**
- **Found during:** Task 1 verify (`cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings`)
- **Issue:** `clippy::enum_variant_names` on `Failure` in `src/game/import.rs:47` and the `dead_code` error in `tests/http_requests.rs:164` (already in deferred-items.md).
- **Action:** not fixed. Clippy was run per touched binary (`--test golden_auth`, `golden_library`, `golden_library_init`, `golden_library_reads`, `golden_presence_playtime`, `refresh_flight`, `mirror`) with `-A clippy::enum_variant_names`, and was clean.

**2. [Plan reading] Task 2's files_modified lists four paths; only `library_golden/mod.rs` needed an edit** (see above). The three binaries carry no comparison outside the rig that touches a path.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- FOUND: 2a9bd48756, 7efe2dc60a, 739eeb688a (git merge-base --is-ancestor against HEAD)
- FOUND: the three modified test files, and `host_form_value` in each
