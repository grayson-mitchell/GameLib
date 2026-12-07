---
created: 2026-11-27T09:30:00.000Z
title: "The Windows PowerShell argument wrapper builds an expandable string, so $ and backtick in a value are expanded"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs:267-286 (each part becomes "`"<part>`"", only backslashes doubled)
severity: medium
platform: windows
ready: code
---

## Problem

88.2 code review WR-06, deferred in 88.2 UAT test 2 (ported TS behaviour, D-20). Each argument is wrapped as a
PowerShell double-quoted (expandable) string. Inside one, `$name`, `$(...)` and backtick escapes are interpreted. A GOG
private-branch `--password` containing `$` or a backtick, or a path with `$`, reaches `gogdl` mangled, or runs a
subexpression. Windows-only path.

## Solution

Not part of the port. Build single-quoted (verbatim) PowerShell strings, doubling `'` inside the value, or pass the
argument list without PowerShell interpolation. Record it as a delta and re-record the Windows quoting goldens; check
it on windows-latest with `windows_quoting.rs`.

## Resolution (2026-11-29)

Closed by quick 261129-21p (commits `d3cd80c08` and `225235c54`).

- `powershell_command` (`call_runner.rs`) now writes the runner path and every argument as a single-quoted (verbatim)
  PowerShell literal, through a private `powershell_literal`. `$name`, `${...}`, `$(...)` and backtick escapes arrive at
  the runner unexpanded and a `$(...)` does not run. Every character Windows PowerShell 5.1 reads as a single quote
  (U+0027 and U+2018 to U+201B, measured 2026-11-29) is doubled, so no value can close the literal; U+201C is left alone.
- The inner `"value"` wrapping and the doubled backslashes are kept, so for every argument the old form passed intact
  Start-Process receives the same bytes. A runner directory named `bin $HOME 'q'` now starts (the old form failed with
  `The system cannot find the file specified`).
- `redact_wrapped` (`redact.rs`) matches the new shape in the same commit as the wrapper, so no commit wrote an
  unredacted credential. A composed unit test builds the line with `powershell_command` and a hostile `--password`.
- The delta `powershell-verbatim-literals` is named in `golden/runner/deltas.json` and the new
  `golden/redaction/deltas.json` and applied by the test-side oracle `tests/ps_oracle/mod.rs` (it calls no
  `gamelib_launch` function). No recorded golden JSON is edited. Pinned counts: 55 recorded strings in 9 win32 runner
  cases, and 15 PowerShell `redact` vectors (29 argv elements, 15 lines).
- New end-to-end test `windows_quoting.rs::the_powershell_form_hands_the_runner_every_part_verbatim` runs `call_runner`
  through the real powershell.exe with 13 hostile parts. At HEAD it failed: the `$(Set-Content ..)` part wrote its
  sentinel file ("a $(...) in a part ran as PowerShell: ...pwned was written") and the stub received `paword`, the
  profile directory for `$HOME`, the PATH for `$env:PATH` and empty strings for the `${env:USERNAME}` and `$(...)`
  parts. After the change the stub's argv equals the 13 parts exactly and no sentinel is written.
- Checked on this Windows machine only (Windows PowerShell 5.1). The windows-latest leg of `rust-test.yml` runs
  `cargo test -p gamelib-launch`, which includes `windows_quoting.rs`, on the next push; that run was not observed here.

Follow-ups filed from what this change measured: `2026-11-29-powershell-literal-builders-do-not-double-smart-quotes`
and `2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes`.
