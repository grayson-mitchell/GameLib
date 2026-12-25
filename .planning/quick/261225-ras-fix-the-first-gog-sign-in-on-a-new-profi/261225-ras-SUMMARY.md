---
phase: quick-261225-ras
plan: 01
subsystem: gog
tags: [gog, sign-in, gogdl, first-run, 0.16.0-blocker]
status: complete
commits: 2
plan_head_before: 849f811862
key-files:
  modified:
    - src-tauri/crates/gamelib-store/src/atomic.rs
    - src-tauri/crates/gamelib-gog/src/auth/login.rs
    - src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
    - src-tauri/crates/gamelib-gog/tests/login_stub.rs
    - .planning/todos/pending/2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md
actuals:
  tasks: 2
  commits: 2
---

# Quick 261225-ras: first GOG sign-in on a new profile

GameLib now creates `gog_store` with mode 0700 (via `create_dir_private`) before running `gogdl auth --code`, so a first sign-in on a profile without the folder completes.

## Commits

- `b1a1969e68` fix: the four code files (atomic.rs, login.rs, gogdl_stub.rs, login_stub.rs)
- `b25287e7b1` docs: the todo (now `ready: live-gate`, still in `pending/`)

## Failures before the fix (new tests, `cargo test -p gamelib-gog --test login_stub`)

- `a_first_sign_in_without_a_gog_store_folder_creates_it_privately_and_completes`: `assertion left == right failed: {"status":"error"}  left: String("error")  right: "done"` (login_stub.rs:296; one stub run, the stub's plain write hit the missing folder and exited 1 with no stdout, as the live fault).
- `a_sign_in_folder_that_cannot_be_made_answers_error_without_running_gogdl`: `assertion left == right failed: gogdl was not started  left: 1  right: 0` (login_stub.rs:333).
- The extra `store_dir` does-not-exist assertion in the refused-code test passed before the fix, as it should (the guard already ran first).

After the fix: 11/11 in the file pass.

## Mode check

With the call temporarily replaced by `std::fs::create_dir_all`, the first test failed on the mode: `the folder holding the tokens is private  left: 509  right: 448` (0775 against 0700; umask 002). The right call was put back (`create_dir_private(&ctx.paths.store_dir)` at login.rs:97) and the file re-tested green.

## Verify results

- `cargo test -p gamelib-gog --test login_stub`: 11 passed.
- `cargo test -p gamelib-store -p gamelib-gog --locked --no-fail-fast`: 54 suites, all ok, none failed.
- `cargo test -p gamelib-shell --locked auth_gog`: 4 passed.
- `cargo fmt -p gamelib-gog -p gamelib-store -- --check`: clean. `cargo clippy ... --all-targets --locked -- -D warnings`: clean.
- `pnpm planning-gates`: 12/12. The todo has `severity: major`, `platform: any`, `ready: live-gate`, and one "Fixed in code (quick 261225-ras)" section.
- No prettier check for the `.rs` files or the `.planning` todo (no parser, and ignored); `cargo fmt` is the formatter check.

## Epic and Amazon answer

No gap, no code change. GameLib creates nothing for either (it only passes `LEGENDARY_CONFIG_PATH` and `NILE_CONFIG_PATH`), but legendary and nile make their own folders: offline runs of the bundled Linux x64 binaries on an empty fake profile (made while planning) produced `legendaryConfig/legendary` and `nile_config/nile`, parents included. Read this session: the Amazon window flow runs `login_data` (`nile auth --login --non-interactive`, which makes the folder) before `nile register`, and `login()` runs only `register`; Epic's `login()` runs `legendary auth --code` with no other dependency. I did not repeat the measurement.

Limits: measured on Linux x64 only; legendary with `status`, not `auth --code`; the macOS and Windows binaries were not measured.

## Observation outside this task

legendary and nile create their folders and files with the umask's modes (0775 and 0664 measured while planning), and these hold sign-in tokens. Whether the parent `~/.config/GameLib` keeps other local users out was not checked. Nothing changed and no todo opened; the user decides.

## Live checks still owed (third draft)

- Linux: first GOG sign-in with `~/.config/GameLib/gog_store` moved away (not deleted); it must complete, and the new folder must be `drwx------` and hold `auth.json`.
- macOS and Windows: first GOG sign-in on an empty profile.
- CI runs the tests on macOS and Windows after a push (not done here).

## Deviations from Plan

None to the work. Notes: the working tree was on `main` (as the orchestrator directed), so the executor's "refuse to commit on a protected branch" assertion was not applied. `create_dir_private`'s body is unchanged; only `pub` and one doc sentence were added. The new test helper takes the stub's `authFile` as a JSON value, which the stub writes as JSON text.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

Both commits exist (`b1a1969e68`, `b25287e7b1`); the unrelated dirty paths (`.planning/STATE.md`, `.planning/spikes/**`, `src-tauri/binaries/`, `src/backend/`) are still uncommitted and were not edited.
