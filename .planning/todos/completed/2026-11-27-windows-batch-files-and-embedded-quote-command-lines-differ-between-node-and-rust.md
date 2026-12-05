---
created: 2026-11-27T17:00:00.000Z
title: "Windows: batch files and embedded-quote command lines differ between Node and Rust (the direct runner path copies Node)"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (BATCH_REFUSAL, is_batch_file, the refusal before the game and helper split)
  - src-tauri/crates/gamelib-launch/tests/windows_quoting.rs
  - src-tauri/crates/gamelib-launch/tests/batch_refusal.rs
  - src-tauri/crates/gamelib-launch/src/bin/cmdline_echo.rs
severity: minor
platform: windows
ready: human
---

## Problem

Recorded by the 88.2-14 Windows cross-check (D-20: a runtime difference, not fixed in the port). Two things differ
between the runtime the TS runner used (Node's `child_process`, libuv) and the one the Rust runner uses (`std::process`):

1. **Batch files.** Node 18.20.2 and later (the project needs 22) refuses to start a `.bat` or `.cmd` without a shell:
   `spawn` throws `spawn EINVAL`. Rust's std runs the file through cmd.exe. `call_runner`'s direct (non-PowerShell) path
   now refuses a program ending in `.bat` or `.cmd` with Node's text, so the outcome of a call matches. The
   PowerShell form (`Start-Process`) does run a batch file and is unchanged. A runner or sideload game whose launch
   target is a batch file therefore fails with `spawn EINVAL` on the direct path, in the TS runner as well as the Rust one.
2. **Embedded quotes.** For an argument that holds a `"`, libuv wraps the whole argument in quotes and escapes inside
   (`"a\"b"`) where Rust's std escapes in place (`a\"b`). Both parse to the same argument in the child (the cross-check
   asserts that, on a real exe, for every row), so no runner argument is mangled; only the bytes of the command line
   differ. The program name differs the same way (Rust always quotes it).

## Solution

Decide whether a batch-file launch target should be supported (run through `cmd.exe /c` with an argument check, or kept
refused like Node). If supported, it needs its own quoting, because cmd.exe's rules are not CommandLineToArgvW's.
The test table in `windows_quoting.rs` records, per row, what Node did and what Rust's std did with the same
`echo.bat` and `echo.cmd`, so the decision can read the output of the Windows leg. Nothing to do for item 2 unless a
program is found that parses its own command line instead of using the CRT.

## Resolution (quick 261204-qmr, 2026-12-04)

Closed 2026-12-04 by quick 261204-qmr (commits b72ea4a93, 42166540f).

**Decision (item 1, the user's, 2026-12-04, D-01).** Batch-file launch targets stay refused on the direct path,
matching Node. They are not run through cmd.exe and not rerouted to the PowerShell form, because cmd.exe's argument
rules are not CommandLineToArgvW's and are an injection surface (T-88.2-20). The direct path is taken on Windows only
when powershell.exe is not on PATH (`use_powershell`, cached per runner context), so on a stock install the
`Start-Process` form still runs a batch file, unchanged.

**What changed.** The result text stays `spawn EINVAL` (`BATCH_REFUSAL`, pinned to Node's text by
`windows_quoting.rs`). `Run::refuse_batch_file` now writes `batch_refusal_explanation`, which names the batch file by
its file name only, as one ERROR line to gamelib.log, immediately before `Error running command "...": spawn EINVAL`,
and to the caller's writers (the game's launch log). Those are the surfaces because `error_handler` opens no modal for
`spawn EINVAL` (it opens one only for a deleted game, a legendary `.py` traceback or missing credentials), so the logs
are where a user actually sees the refusal; before this the launch log carried nothing after `Game Output:`. The
result is untouched, so D-01 and the `windows_quoting.rs` pin hold. The tests are in `tests/batch_refusal.rs`: the
explanation in the general log (file name only, no directory), in the game's launch log, and absent off Windows, on
the PowerShell form and for an executable.

**Item 2 (embedded quotes): no code change.** libuv's `"a\"b"` and Rust std's `a\"b` differ only in command-line
bytes. `windows_quoting.rs` asserts on a real exe, for every row, that the CRT parses both to the same argument, so no
runner argument is mangled. Reopen only if a launch target is found that parses its own command line instead of using
the CRT.
