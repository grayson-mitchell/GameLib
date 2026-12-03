---
status: diagnosed
trigger: "phase-91-rust-test-ci-red-three-os: rust-test.yml red on macOS, Linux and Windows for phase/91-epic-legendary-runner (run 47034003952 on 7c38b308d)"
created: 2026-12-03
updated: 2026-12-03
goal: find_root_cause_only
---

## Current Focus

hypothesis: four independent causes, all confirmed (G1 regex feature unification; G2 host-separator join in move destination; G3 relative `./stub.exe` + cwd on a Windows host; G4 pre-existing PowerShell 30 s flake)
bug_class: Bohrbug (G1-G3, deterministic); G4 Heisenbug (timing)
next_action: none - diagnose-only; hand back to orchestrator for gap planning

## Symptoms

expected: macOS, Linux and Windows cargo-test legs of .github/workflows/rust-test.yml all green
actual: run 47034003952 (workflow_dispatch on 7c38b308d) failed on all three legs
errors:
- macOS+Linux: gamelib-legendary --lib parse::progress::tests::a_stray_class_shorthand_does_not_compile panics at progress.rs:389:9 `assertion failed: Regex::new(r"\d").is_err()`
- Windows: 9 targets / 26 tests - gamelib-launch move_install (Done "/new\\app" vs "/new/app"), gamelib-legendary lib (same regex), eos_stub/flows_stub/runner_stub/shutdown_stub/shutdown_install_stub (stub never starts; Ok(Bool(false)) vs Ok(Bool(true)) is eos_stub), golden_move, gamelib-shortcuts golden_windows (a_real_powershell_run_writes_a_lnk_holding_the_launch_url)
reproduction: UAT 91 test 3; macOS: `cd src-tauri && cargo test -p gamelib-legendary --lib parse::progress`; Windows from code + log only
started: first three-OS run of phase 91 (D-32: no pushes overnight)

## Eliminated

- hypothesis: G1 reproduces with `cargo test -p gamelib-legendary` alone (as the trigger states)
  evidence: it PASSES alone locally; it fails only when gamelib-humble or gamelib-shortcuts is in the same cargo invocation
  timestamp: 2026-12-03
- hypothesis: G4 (shortcuts PowerShell test) is caused by phase-91 changes
  evidence: no diff vs merge-base 37bd97629 in gamelib-shortcuts or any of its deps (core, store, safety, i18n, proc, testutil); Cargo.lock diff only adds the two new packages; unified features of every shared dep on x86_64-pc-windows-msvc are identical with and without gamelib-legendary in the -p set; the same test failed with the same message on main run 46124286666 (88.3-21-SUMMARY.md:63) and passed on rerun
  timestamp: 2026-12-03

## Evidence

- timestamp: 2026-12-03 G1 regex
  checked: rust-test.yml line 143 (one `cargo test -p ... -p ...` over 29 packages); `cargo tree -e features -i regex` for that set; regex-syntax 0.8 unicode.rs
  found: gamelib-legendary declares regex default-features=false ["std","perf"], but gamelib-humble and gamelib-shortcuts (same cargo invocation) enable "unicode-gencat"; resolver 2 unifies features across all -p packages. regex-syntax perl_digit is cfg(any(unicode-perl, unicode-gencat)), so `\d` compiles; perl_space needs unicode-perl|unicode-bool so `\s`/`\S` still fail (only line 389 fires). Local: `cargo test -p gamelib-legendary --lib parse::progress::tests::a_stray` PASSES; adding `-p gamelib-humble` FAILS at progress.rs:389:9 (reproduced).
  implication: test premise ("no Unicode tables") only holds when gamelib-legendary is compiled alone; it is a build-graph assertion, not a property of the crate. Same in the shipped gamelib-shell build (humble/shortcuts linked). Identical on all 3 OSes.

- timestamp: 2026-12-03 G2 separator
  checked: gamelib-launch/src/move_install.rs:161-168 `destination_of`; Windows log for gamelib-launch lib and golden_move
  found: `Path::new(new_base).join(name)` uses the HOST separator. On Windows: "/new"+"app" -> "/new\app"; golden_move "<HOME>/Moved"+APP -> "...\home/Moved\a65a..." vs golden ".../Moved/a65a...". All 16/18 golden cases differ only in that trailing separator (mac rsync/mv AND windows robocopy cases - goldens were recorded on a POSIX host). The 4 lib tests (3 move_on_unix, 1 move_on_windows) hard-code "/new/app". gamelib-launch already has a platform-explicit Node `path.join` port, `call_runner::join_path(windows, dir, bin)`, that destination_of does not use. move_install.rs is new in phase 91 (a6e0a61fb).
  implication: one root cause for gamelib-launch --lib (4) and golden_move (5): 9 tests.

- timestamp: 2026-12-03 G3 stub spawn
  checked: Windows log flows_stub install_streams_progress; tests/common/mod.rs; call_runner.rs:768-779,868-880; gamelib-proc spec.rs:310-317; legendary runner.rs resolve_legendary_bin
  found: error text `spawn ./gamelib-legendary-stub.exe: The system cannot find the file specified. (os error 2)`. The stub rigs pin `EnginePlatform::Linux` (tests/common/mod.rs:80, also eos/flows/shutdown rigs via the same helper), so call_runner takes the non-Windows branch: bin = "./gamelib-legendary-stub.exe", cwd = stub dir (resolve_legendary_bin splits altLegendaryBin into dir+basename). gamelib-proc does `Command::new(program).current_dir(dir)`. On Unix the relative program resolves against the new cwd; on Windows Rust std / CreateProcessW resolve it against the PARENT's cwd (std docs on Command::current_dir: relative program + current_dir is platform-specific). Differential: scaffold.rs `stub::*` tests use the same Linux-pinned ctx and stub but `dir: None` + absolute bin, and PASS on Windows.
  implication: one root cause for eos_stub (4), flows_stub (4), runner_stub (5), shutdown_install_stub (1), shutdown_stub (1): 15 tests. The `./bin` program string is pinned by gamelib-launch runner goldens (spawns.json, e.g. commandRunner--...-prefixes-a-relative-bin-with-off-windows), so the fix belongs at spawn time, not in call_runner's program text.

- timestamp: 2026-12-03 G4 shortcuts
  checked: Windows log golden_windows; main runs 47035341586, 46570238327, 46124286666; git diff vs merge-base; unified-feature diff
  found: `Err("powershell did not exit within 30000ms")` (WRITE_SHORTCUT_TIMEOUT, gamelib-shortcuts/src/windows/lnk.rs:35). On main the golden_windows binary takes 18.7 s, 24 s, 25.5 s against the same 30 s cap; main run 46124286666 failed this exact test with this exact message on attempt 1 and passed on rerun. Test comment (golden_windows.rs:~703) records 23-28 s PowerShell 5.1 Add-Type module scans on windows-latest.
  implication: pre-existing environmental timing flake, not caused by phase 91.

## Resolution

root_cause: G1 progress.rs regex-negative test depends on workspace feature unification (humble/shortcuts enable regex unicode-gencat, which makes `\d` compile); G2 move_install.rs destination_of joins with the host separator (Path::join) instead of a platform-explicit Node path.join; G3 Linux-pinned stub rigs make call_runner spawn the relative `./gamelib-legendary-stub.exe` with current_dir, which Windows resolves against the parent's cwd; G4 pre-existing PowerShell 30 s timeout flake in gamelib-shortcuts (not phase 91)
fix:
verification:
files_changed: []
