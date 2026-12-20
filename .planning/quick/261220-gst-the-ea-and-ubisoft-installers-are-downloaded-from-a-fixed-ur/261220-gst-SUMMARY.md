---
phase: quick-261220-gst
plan: 01
subsystem: legendary
status: complete
tags: [epic, ea, ubisoft, authenticode, installer, security]
requires: []
provides:
  - "EA/Ubisoft installer is removed and downloaded fresh on every install"
  - "Windows-only Authenticode signer check before the installer runs"
key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/game/signature.rs
  modified:
    - src-tauri/crates/gamelib-legendary/src/game/install.rs
    - src-tauri/crates/gamelib-legendary/src/game/mod.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/testing.rs
    - src-tauri/crates/gamelib-legendary/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json
decisions:
  - "Signer names are matched exactly (ASCII case aside), per launcher"
  - "Revocation is not checked (WTD_REVOKE_NONE)"
  - "The signature check is Windows only; macOS and Linux ask for none"
metrics:
  completed: 2026-12-20
actuals:
  tokens: 11500
  tasks: 3
  commits: 4
commits: 4
plan_head_before: c8d9b33a9e130f2bdb18d695c9207ae97897248d
plan_head_after: 1de3062bbab88d70eea2b72bd4d650b8bfae196d
---

# Quick 261220-gst: EA and Ubisoft installer check Summary

The EA and Ubisoft installer is now removed and downloaded again on every install, and on Windows it runs only after
`WinVerifyTrust` accepts its signature and the signer is on the launcher's list.

## Commits

- `7ab0e7a5e2` test: expect the installer re-downloaded and its signer checked (RED, 7 tests failing)
- `ed508b1654` fix: remove, re-download and signer gate in `install_launcher` (GREEN)
- `65f555dc20` feat: Windows production signer check over WinVerifyTrust
- `1de3062bba` docs: delta `legendary-third-party-installer-is-checked-before-it-runs`

## Verification (on macOS)

- `cargo test -p gamelib-legendary`: every suite `test result: ok`.
- `cargo clippy -p gamelib-legendary --all-targets -- -D warnings`: clean.
- Windows cross-target clippy (`x86_64-pc-windows-gnu`, `--lib` and the two golden flow tests): clean.
- `cargo fmt --check`: clean. `deltas.json` parses and its keys are sorted.
- `Cargo.lock` gains one line, `windows-sys 0.61.2` under `gamelib-legendary`.
- `CARGO_TARGET_DIR` was `GameLib-batch-target`, per the batch brief, not the plan's `GameLib-gate-target`.

## Not run

- The Windows arm has not run anywhere. Clippy type-checks it without linking or executing it.
  `the_production_signer_check_refuses_an_unsigned_file` first runs on the Windows leg of `rust-test.yml`.
- `the_production_signer_check_reads_a_signed_program` is `#[ignore]`.
- Neither was added to `.planning/WINDOWS.md` (the batch brief bars GSD commands).

## Phase 99 hand-off

Run the ignored test with `--ignored`, and do one live EA and one live Ubisoft install on a Windows host.

## Deviations from Plan

- Task 1 is two commits (RED, then GREEN). The unit test of `signer_is_allowed` went in with GREEN, as it cannot
  compile before the function exists.
- [Rule 1] In `LaunchInstaller::signer`, `spawn_blocking` is called inside the returned future. Called outside it,
  as a first draft had it, the Windows test's `block_on(installer.signer(..))` would panic with no runtime, and no
  check available on this host would have shown it.
- Task 2's `cfg(windows)` tests have no RED run: they cannot execute on macOS.

## Out of scope, not fixed

Per the plan (not re-measured here): at the plan's starting point, `--all-targets --target x86_64-pc-windows-gnu`
already fails on `tests/third_party.rs` (`names_in_config_dir` unused on Windows).

## Decisions for the user

The four in the plan's "Decision for user" section stand as implemented: exact signer names, Windows-only check,
no revocation check, built ahead of Phase 99.

## Known Stubs

None.

## Self-Check: PASSED

`signature.rs` exists, and the four commits are in `c8d9b33a9e..1de3062bba`.
