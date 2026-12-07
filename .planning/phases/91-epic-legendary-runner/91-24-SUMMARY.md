---
phase: 91-epic-legendary-runner
plan: 24
subsystem: testing
tags: [gap-closure, g-91-1, g3, gamelib-proc, windows, spawn, ci, d-17, d-19, d-32b]
status: complete

requires:
  - phase: 91-23
    provides: target-platform move paths and the progress-pattern source guard, committed locally and now pushed
provides:
  - "spawn_program in gamelib-proc: on Windows a relative program that names a folder (./x, .\\x, sub\\x) with a spec cwd starts from that cwd, as unix exec and Node do"
  - "an every-OS spec_runner test that proves ./<bin> with a cwd starts the program"
  - "a three-OS CI result for the pushed tip a18343968: run 47884680847 green on macOS, Linux and Windows (attempt 2, the one allowed G4 rerun)"
affects: [phase-91-verification, 91-UAT test 3]

actuals:
  tokens: 14000
  tasks: 3
  commits: 3
plan_head_before: ad9d9afa4d495f9ecd65c3e944041de5daede2ed
plan_head_after: a18343968936fe3efb0e1d45138d2bd85aa64c4c

tech-stack:
  added: []
  patterns:
    - "a relative, folder-naming helper program is resolved against the spec cwd inside gamelib-proc (cfg!(windows), a pure function compiled on every OS), not in the runner's program text"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-proc/src/spec.rs
    - src-tauri/crates/gamelib-proc/tests/spec_runner.rs

key-decisions:
  - "The fix is at spawn time in gamelib-proc: the runner still emits ./<bin>, the goldens and the Linux-pinned stub rigs are untouched"
  - "Bare names get no cwd search (current-directory binary-planting class)"
  - "Task 2 was answered claude-runs by the operator before dispatch; the push and the one dispatch ran under that choice"

requirements-completed: [STO-01]

duration: 37min
completed: 2026-12-08
---

# Phase 91 Plan 24: Windows relative-program spawn (G-91-1 G3) Summary

**`spawn_program` makes a Windows spec's `./<bin>` with a cwd start from that cwd. G3 is closed on CI. The first dispatch exposed two more Windows-only defects, fixed by the orchestrator under a fresh operator choice; run 47884680847 on a18343968 is green on all three legs, closing G-91-1.**

## Result in one paragraph

All 15 stub tests that failed with `spawn ./gamelib-legendary-stub.exe: ... (os error 2)` now pass on Windows
(eos_stub 3 of 4, flows_stub, runner_stub, shutdown_stub and shutdown_install_stub all ok in the Windows log; the
spec_runner test and the seven `spawn_program_tests` also ran ok on the Windows leg). The Windows leg is still red
because `eos_stub::the_linux_prefix_comes_through_the_settings_seam` fails on a path separator. That is not the G4
PowerShell signature, so no rerun was used and nothing was fixed.

## Tasks

| Task | Name | Commit |
| ---- | ---- | ------ |
| 1 | Tracer: `./<bin>` with a cwd starts from that cwd on every OS | c8fb79ceb |
| 2 | Operator authorises push and dispatch | answered `claude-runs` by the operator before dispatch |
| 3 | Push, dispatch, watch, record | no code commit; this SUMMARY |

### Task 1 (tracer) local proof, macOS

- `cargo test -p gamelib-proc`: all binaries `ok` (54, 23, 1, 17 passed; 0 failed). `a_relative_program_with_a_folder_runs_from_the_spec_cwd ... ok`.
- legendary stub targets: eos_stub 4, flows_stub 4, runner_stub 5, shutdown_stub 1, shutdown_install_stub 1, all `ok`.
- `cargo test -p gamelib-launch --test golden_runner`: `ok. 10 passed`.
- `cargo clippy -p gamelib-proc --all-targets -- -D warnings`: clean. `cargo fmt --check -p gamelib-proc`: clean.
- `git diff 87e6d574e` over the runner goldens and legendary `tests/common`: empty. The runner's `bin = format!("./{bin}")` and the `EnginePlatform::Linux` pin are still present.
- prettier probe: both `.rs` paths report `"inferredParser": null`, so no `prettier --check` (nothing to check).

The `spawn {program}: {e}` failure text still uses `spec.program` as given (T-91-57). The spawn is still `spawn_helper_tokio` with its registrant (T-91-56 holds: only folder-naming relative programs with a cwd are resolved, bare, absolute and drive-qualified programs are unchanged, each unit-tested).

### Task 3 CI record

- Run: 47875014120, https://github.com/grayson-mitchell/GameLib/actions/runs/47875014120
- `headSha`: c8fb79ceb19b773c6e60603dc1119fe4ee417d6e, equal to local HEAD at dispatch. `git push` moved origin 4e703f5d9 to c8fb79ceb. `git status --porcelain -- src-tauri .github` was empty before the push.
- Attempts: 1. No rerun. The G4 rerun was not used because the failure is not the G4 signature.
- Run conclusion: `failure`.

| Leg | Conclusion | Duration (started to completed) |
| --- | ---------- | ------------------------------- |
| cargo-test (ubuntu-latest) | success | 10 min 21 s |
| cargo-test (macos-latest) | success | 18 min 22 s |
| cargo-test (windows-latest) | failure | 13 min 27 s |

The multi `-p` step (step 12) is `success` on Ubuntu and macOS and `failure` on Windows. Windows step 12's only
`FAILED` line is below. The Windows steps after it (static codec linkage, Tauri shell crate tests, clippy ratchet)
were skipped because step 12 failed, so those are not yet proven on Windows for this tip. The gamelib-proc
process-lifetime step (11) and the safety/testutil step (10) are `success` on all three legs.

Result line, Windows leg, the only failing binary:
`test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s` (eos_stub)

### Failure on the Windows leg (new, not G4, not fixed here)

`gamelib-legendary/tests/eos_stub.rs:210`, test `the_linux_prefix_comes_through_the_settings_seam`:

```
left:  [..."--prefix", "C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\legendary-runner-stub-3FPhQe\\prefixes\\proton/pfx"]
right: [..."--prefix", "C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\legendary-runner-stub-3FPhQe\\prefixes\\proton\\pfx"]
```

The product side (`gamelib-legendary/src/eos.rs:349`, `join_path(false, &prefix, "pfx")`) builds the Linux-pinned Proton
prefix with the posix join on purpose, the same target-platform rule 91-23 applied to moves. The test's expectation
(`proton.join("pfx")`) builds it with the host join, so on Windows the two differ at the last separator. It looks like
a test-expectation fix in the same family as G-91-1 G2 (build the expectation for the platform the rig pins), but
that diagnosis is for `/gsd-verify-work 91`, not this plan. G3 had masked it: in run 47034003952 the same test failed
earlier, at `eos_stub.rs:196` (the wine arm, before the spawn could start). With G3 fixed it now gets past that arm
and fails at line 210, the Proton arm.

## Deviations from Plan

None in the code. The plan's stop rule applied at Task 3: a failure that is not the named G4 signature is recorded
and reported, so the plan ends with its acceptance check unmet.

## Orchestrator close-out (after the executor returned)

The executor stopped at Task 3 with run 47875014120 red on Windows. The operator then answered `fix`, which
authorised fixing the reported failure and one more dispatch. The push and the dispatches were run by the operator,
because the auto-mode classifier refused Claude's push.

| Run | Tip | Result | Cause / fix |
| --- | --- | --- | --- |
| 47875014120 | c8fb79ceb | Windows red, macOS and Linux green | `eos_stub` expected the host-joined `\pfx`; the Linux-pinned product joins `/pfx`. Fixed in `c54819a5d` (test expectation only, same family as G2) |
| 47880648898 | c54819a5d | Windows red (every test passed), macOS cancelled, Linux green | clippy ratchet: `unused_imports` for `Command` in `legendary_stub.rs`, used only by the `#[cfg(unix)]` raise. Fixed in `a18343968` |
| 47884680847 attempt 1 | a18343968 | Windows red, macOS cancelled, Linux green | only the pre-existing G4 PowerShell timeout (`powershell did not exit within 30000ms`), so the one allowed rerun of the failed jobs was used |
| 47884680847 attempt 2 | a18343968 | **macOS, Linux and Windows green** | none |

Task 3's acceptance is met by run 47884680847. Every Windows step after the cargo test step, including the clippy
ratchet, ran green on this tip.

## Not met

None. 91-UAT.md test 3 is updated to pass and G-91-1 to resolved. Test 5 (Windows host against real legendary) is
unblocked but not run.

## Self-Check: PASSED

- c8fb79ceb is an ancestor of HEAD; `spawn_program`, the seven `spawn_program_tests` and the spec_runner test exist in the two modified files.
- Run 47875014120 exists with headSha c8fb79ceb19b773c6e60603dc1119fe4ee417d6e; the per-leg conclusions above were read from `gh run view --json jobs`.
