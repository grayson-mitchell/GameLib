---
created: 2026-11-29T12:00:00.000Z
title: "The PowerShell runner form hands the runner doubled backslashes and splits an argument holding a double quote"
area: launch
severity: minor
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (powershell_command)
  - src-tauri/crates/gamelib-launch/tests/windows_quoting.rs
---

## Problem

Measured 2026-11-29 through the real powershell.exe. Start-Process joins `-ArgumentList` with spaces, and the inner
`"value"` wrapping with every backslash doubled is not CommandLineToArgvW quoting. So `C:\dir\x` reaches the runner as
`C:\dir\x`, `C:\my dir\` as `C:\my dir\`, and an argument `a"b` followed by `c` as the single argument `ab c `.

This is ported TS behaviour that quick 261129-21p kept on purpose, so that a working call did not change at the runner.
No caller passes a `"` today.

## Solution

Windows-quote each argument (`src/backend/storeManagers/gog/windowsElevation.ts` `toWindowsArgument` is the in-repo
pattern), record it as a delta, and extend the end-to-end PowerShell test in `windows_quoting.rs` with rows holding
backslashes and double quotes (the current test deliberately has none).

## Resolution (2026-11-29)

Closed by quick 261129-adq (commit 84d679696).

- `windows_argument` in `call_runner.rs` quotes each argument by the CommandLineToArgvW rules and `powershell_command`
  wraps that word in the same verbatim literal. It always wraps, unlike `toWindowsArgument`, so a part with no backslash
  and no double quote is byte for byte the old word: no recorded golden changes and the frame `redact_wrapped` matches
  does not move.
- New end-to-end test `windows_quoting.rs::the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact`
  runs `call_runner` through the real powershell.exe with 12 parts (drive and UNC paths, a trailing backslash, quotes
  around a word, a backslash before a quote, a lone quote). RED at HEAD: the stub received doubled backslashes for the
  paths, and `a"b` followed by `c` merged with the parts after them (`ab c say`, `hi" a\b`, ...), so the argv did not
  equal the parts. GREEN: the argv equals the 12 parts exactly.
- The delta `powershell-windows-quoted-arguments` is named in `golden/runner/deltas.json`. The guard
  `no_recorded_powershell_word_holds_a_backslash_or_a_double_quote` pins `RECORDED_POWERSHELL_WORDS` at 236 and asserts
  none holds either character. A backslash added to one recorded word makes it fail.
- Redaction is unchanged: `redact.rs` and the redaction goldens are not edited and `golden_redaction` is green. The
  hostile `--password` unit test gains values holding backslashes and double quotes with a no-fragment check.
- Checked on this Windows machine only. The windows-latest leg of `rust-test.yml` runs `windows_quoting.rs` on the next
  push; that run was not observed here.
