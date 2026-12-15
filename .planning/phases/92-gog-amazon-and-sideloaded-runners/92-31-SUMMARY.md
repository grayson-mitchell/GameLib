---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 31
subsystem: rust-port
tags: [rust, gog, golden, install, host-paths, windows, test-rig, gap-closure, d-15]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-27 gamelib_gog::testing::{host_form, host_form_value, PATH_PLACEHOLDERS, HOST_WINDOWS, plain_root}"
provides:
  - "install_golden: the world's root is plain_root of the canonical temp dir"
  - "LifecycleMover bound to the profile: Windows-form profile destinations mapped back, any other destination refused and recorded (refusals())"
  - "golden_install and golden_setup compare through host_form_value on both sides (identity on macOS and Linux)"
  - "install_stub and lifecycle_stub build the expected install path with join_path(windows_paths, ..)"
affects: [92-36]

actuals:
  tokens: 4200   # chars/4 over the added lines of the net diff in src-tauri (about 16.8k chars)
  tasks: 3
  # MEASURED: git rev-list --count 01243d63a9..HEAD is 3, all 92-31 commits. The docs commit follows.
  commits: 3
plan_head_before: 01243d63a9614a4e68beed7f64e67b1833052024
plan_head_after: bba1c202c0b44514977801a55f736557468f0ff7

tech-stack:
  added: []
  patterns:
    - "A scripted spawner that fakes a filesystem effect is bound to the case's profile root: it maps what it can into the profile, refuses the rest, and records the refusal for the replay to fail on"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-gog/tests/install_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_install.rs
    - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
    - src-tauri/crates/gamelib-gog/tests/install_stub.rs
    - src-tauri/crates/gamelib-gog/tests/lifecycle_stub.rs

key-decisions:
  - "A win32 move case on a non-Windows host drops exactly one line from the Rust side's logs, the library's own `gog library: install folder missing for <app>` (see Deviations); nothing else is filtered and no fixture or floor changed"
  - "golden_setup and golden_install each carry their own `same` (the two binaries share no module), both wrapping host_form_value; the decoded-command and mover-call comparisons fall back to host_form over the Debug text only when the values differ"
  - "The setup tests spell the expected `/DIR=` with a host join (`host_join`), not `format!` with `/`"

requirements-completed: [STO-02]
---

# Phase 92 Plan 31: Install family host-independent, the lifecycle mover bound to its profile Summary

The install rig now roots in a plain path and cannot write outside its temp profile, the 46 stray backslash-named folders are gone, and golden_install, golden_setup, install_stub and lifecycle_stub no longer depend on the host's separator or the verbatim `\\?\` prefix. macOS is byte-exact; the Windows proof is 92-36's CI run.

## Root cause of the strays

A `move--win32--` case builds its destination in Windows form (`join_path(true, ..)` over a macOS temp path gives `\var\folders\...\home\moved\Hero_of_the_Kingdom_TLT3.app`). The scripted robocopy succeeds, and `LifecycleMover::spawn` called `create_dir_all` on that destination. On macOS and Linux a path starting with `\` is a single relative name, so the folder was made under the test's working directory, the crate directory. They are empty and untracked, so `git status` never showed them. 46 were present when this plan ran (30 when the plan was written); all were removed and a full golden_install run leaves none.

## The mover rule (`LifecycleMover`)

It now holds the profile root. Before creating a move's destination it maps it:

- a Windows-form spelling of a path under the root (the `root.replace('/', "\\")` form `Roots::normalise` already recognises, followed by a separator or the end) goes back to its host form inside the profile and is created there;
- anything else must be absolute, free of `..`, and under the root. If not, nothing is created and the destination is pushed on `refusals()`.

The lifecycle replay compares `mover refused destinations` to `[]`, so a case that would write outside the profile fails naming the destination. `RaceMover` delegates to the inner mover, so it is covered; its `LifecycleMover::new` call takes the world's root. New test `the_lifecycle_mover_makes_folders_only_inside_its_profile` hands the mover a relative backslash destination, an outside absolute one, a `..` climber and a Windows-form profile path: the first three are refused in order and nothing exists afterwards, the fourth is made at its host path.

## Windows causes found

- **Verbatim root (as predicted):** `tmp.path().canonicalize()` answers `\\?\C:\...` on Windows; a recorded `<HOME>/Games/...` expanded under it mixes `/` into a verbatim path (os error 123, the `canonicalize-failed` guard answer). The root is now `plain_root(canonical)`. This is the cause named for the `gog_install:failed` and `gog_update:failed` answers; I could not run Windows, so those three named tests are covered by this reading and unconfirmed until 92-36.
- **Separator in expectations (CI log of run 49049417490, golden_setup):** the setup tests compared `/DIR=<root>/Games/Some Game` built with `format!` against the production's host-joined `\` path; the redist commandParts and `--path <TOOLS>\redist\gog` against the recording's `/`; `setup_scummvm_keeps_the_host_paths` checked `/DIR=<HOME>/Games` against `<HOME>\Games`. Fixed as the plan said (host join, host_form on both sides).
- **install_stub / lifecycle_stub:** the expectation used `Path::join` (`\` on Windows) where the Mac context's production uses `join_path(false, ..)` (`/`).

## Floors printed (macOS)

- `golden/install compared 25 floor 25` (install and update)
- `golden/install lifecycle compared 32 floor 32`
- `golden/install setup-- and redist-- compared 15` and `golden/install setup-/redist- compared 18 floor 18`
- install `MANIFEST.json` floor 72 (`.floor >= 72 and .count >= .floor` true). The floor-gate loop against `b0f6d4c663` prints nothing: no `*_FLOOR` constant is lower than there. No floor, fixture or delta was edited.
- Test results: `golden_install` 15 passed (the new mover test is the fifteenth), `golden_setup` 22, `install_stub` 4, `lifecycle_stub` 15. Backslash-named entries in the crate directory after the runs: 0.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A win32 move on a non-Windows host: the library warned the moved folder missing**
- **Found during:** Task 1 verify (`move--win32--robocopy` and `move--win32--robocopy-exit-0` failed on the `logs` facet)
- **Issue:** the strays had also been hiding a real mismatch. A Windows-context move records its install path in Windows form (`\var\...`); on a non-Windows host that is a relative path, so the library's own `install folder missing` check (`library/overlay.rs`) finds nothing, now that the mover (correctly) makes the folder inside the profile and not in the working directory. The recording is a POSIX oracle run and never had the line; the old pass depended on the stray folder in the crate directory.
- **Fix:** in the lifecycle replay, on a non-Windows host and only for a case whose destination is in Windows form, the Rust side's logs drop the single line `gog library: install folder missing for <app>` before comparison. Every other line, every case on a Windows host and every non-win32 case compare unfiltered. The production check is untouched. The alternatives (a profile-relative cwd, or editing the recording) would have reintroduced a cwd write or edited a fixture.
- **Files modified:** tests/golden_install.rs
- **Commit:** 434bce3b59

### Verification-environment notes

**2. [Scope boundary] `cargo clippy -p gamelib-gog --all-targets -- -D warnings` is red at HEAD in files this plan does not own** (`src/game/import.rs:47` `enum_variant_names`, and `tests/http_requests.rs:164` `dead_code`, as 92-27 recorded). Clippy was run over exactly the test targets this plan touches (`golden_install`, `golden_setup`, `install_stub`, `lifecycle_stub`, with `--all-features --no-deps -- -D warnings -A clippy::enum_variant_names`) and was clean; `cargo fmt --check -p gamelib-gog` clean. The plan's `--all-targets` verify command was not run as written for that reason.

**3. The plan's floor-gate loop** was run with `const $n usize` as written (the read already carries the colon); my first attempt added a second colon and printed false positives, which I discarded.

## Known Stubs

None.

## Threat Flags

None. The change tightens a test rig (T-92-156 mitigated: destinations mapped into the profile, others refused and failing the case; post-run backslash entries 0). T-92-157 and T-92-158 hold: both sides normalised through the placeholder list only, identity off Windows, no fixture or floor edited.

## Self-Check: PASSED

- install_golden/mod.rs, golden_install.rs, golden_setup.rs, install_stub.rs and lifecycle_stub.rs exist and are modified as listed.
- Commits 434bce3b59, ff9fc25b05 and bba1c202c0 are ancestors of HEAD.
- `grep -c plain_root install_golden/mod.rs` is above 0; `host_form` appears in golden_install.rs and golden_setup.rs; `join_path` appears in install_stub.rs and lifecycle_stub.rs.
