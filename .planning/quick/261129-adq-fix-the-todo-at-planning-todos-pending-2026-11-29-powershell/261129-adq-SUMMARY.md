---
phase: quick-261129-adq
plan: 01
subsystem: windows-powershell-quoting
tags: [powershell, quoting, windows, golden, redaction]
requires: [261129-adr, 261129-adt]
provides:
  - "src/backend/utils/powershellLiteral.ts: the one TS PowerShell literal builder (five single-quote characters doubled)"
  - "call_runner.rs windows_argument: CommandLineToArgvW quoting, always wrapped, inside the verbatim literal"
  - "delta powershell-windows-quoted-arguments and the RECORDED_POWERSHELL_WORDS guard"
affects: [gog elevation, steam installer launch, rust powershell runner branch]
key-files:
  created:
    - src/backend/utils/powershellLiteral.ts
    - src/backend/utils/__tests__/powershellLiteral.test.ts
    - .planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md
  modified:
    - src/backend/storeManagers/gog/windowsElevation.ts
    - src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts
    - src/backend/storeManagers/steam/clientSetup.ts
    - src/backend/storeManagers/steam/__tests__/clientSetup.test.ts
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/tests/windows_quoting.rs
    - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
    - src-tauri/crates/gamelib-launch/tests/ps_oracle/mod.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
decisions:
  - "TS: one shared module (backend/utils/powershellLiteral.ts) instead of two patched copies, because no-cross-store-manager forbids steam importing gog"
  - "Rust: always wrap each argument in double quotes, so a part with no backslash and no double quote is byte for byte the old word and the redact_wrapped frame does not move"
metrics:
  completed: 2026-11-29
  tasks: 3
status: complete
commits: 3
plan_head_before: 049ed3ae5309ac71acabe6d1d9be7204867bca06
plan_head_after: 966230cabfeb4e38b1f4928476a1487d2ad53c93
actuals:
  tasks: 3
  commits: 3
---

# Phase quick-261129-adq Plan 01: PowerShell literal and runner quoting Summary

One shared TS PowerShell literal doubles all five single-quote characters (proved through the real powershell.exe), and the Rust PowerShell runner form quotes each argument by the CommandLineToArgvW rules so backslashes and double quotes reach the runner intact, with no recorded golden or redaction file touched.

## Commits

- `91a1eb977` fix(quick-261129-adq): one shared PowerShell literal doubles all five single-quote characters (Task 1)
- `84d679696` fix(quick-261129-adq): the PowerShell runner form Windows-quotes each argument (Task 2)
- `966230cab` docs(todo): close the PowerShell smart-quote and runner-quoting todos and file the Nile setup follow-up (Task 3)

## Measured baselines (on HEAD 049ed3ae5, after adr/adt landed)

- jest, the five Task 1 suites at HEAD (windowsElevation, clientSetup, setupElevation.win32, uninstallSafety, plus the new literal file which did not exist): the planning figure of 58 passed over the four existing suites was not re-run in isolation before editing; after the change the five suites are 67 passed, 0 failed, 0 skipped (58 + 6 literal cases + 2 round trips + 1 clientSetup case = 67, so the 58 base held).
- `cargo test -p gamelib-launch --lib runner::` is 78 passed after the change, 2 of them new (`each_argument_is_quoted_by_the_command_line_rules`, `a_part_with_no_backslash_or_double_quote_keeps_the_old_word`), so the baseline at HEAD was 76 (derived, not run separately before the edit; adr/adt moved it from the 57 recorded at 21p).
- `windows_quoting`: 3 passed at HEAD (the new test was added first and was the only failure).
- Recorded PowerShell words in the runner goldens: measured by the Rust guard at 236, the same as the planning count, so `RECORDED_POWERSHELL_WORDS = 236` with no discrepancy to explain.

## RED at HEAD

Task 1 (real Windows PowerShell 5.1, win32):
- U+2019 injection round trip failed at `expect(existsSync(marker)).toBe(false)`: Received true. The payload `<U+2019>; New-Item -ItemType File -Path <U+2019><marker><U+2019>; #` closed the literal and the New-Item ran. This is the real injection.
- Smart-folder round trip (probe and cwd under a folder holding U+2019, U+2018, U+201A and U+201B) failed at `expect(res.code).toBe(0)`: Received 1.
- The per-character literal cases and the clientSetup case could not pass at HEAD (the shared module did not exist; clientSetup left U+2019 undoubled).

Task 2 (`windows_quoting::the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact` through the real powershell.exe):

```
 left: ["C:\\\\dir\\\\x", "C:\\\\my dir\\", "\\\\\\\\server\\\\share\\", "\\", "ab c say", "hi\" a\\b", "x y\\\\", "\" --password=a\\b", "pa$$word'\\ "]
right: ["C:\\dir\\x", "C:\\my dir\\", "\\\\server\\share\\", "\\", "a\"b", "c", "say \"hi\"", "a\\\"b", "x y\\\\", "\"", "--password=a\\\"b", "pa$$\"word'\\"]
```

Doubled backslashes, and `a"b` followed by `c` merged into one argument and swallowed the parts after it (9 argv entries against 12 parts).

## GREEN

- jest, the five Task 1 suites: 67 passed, 0 failed, 0 skipped. The six suites importing any changed file (adds steamAuthFlows, games): 757 passed, 115 skipped (skips are in other, untouched suites), 0 failed.
- `windows_quoting`: `ok. 4 passed`, 0 SKIP lines, on real powershell.exe. The double-quote parts all arrive intact, so the "stop and report" condition did not trigger.
- `--lib runner::` 78 passed. `golden_runner` + `golden_redaction`: 14 + 28 passed. Whole `cargo test -p gamelib-launch --no-fail-fast`: 26 `test result: ok` lines, 373 passed, 0 failed. `cargo test --bin gamelib-shell launch_dispatch`: 66 passed.
- Clippy on the pinned 1.99.1: 0 warnings. `cargo fmt --check`: clean. `pnpm codecheck`, `pnpm boundaries`, eslint (0 errors; 2 pre-existing warnings in lines this change did not touch), `prettier --check` over the six TS paths: clean. `pnpm planning-gates`: 12/12.
- `git diff --stat 049ed3ae5 -- golden/runner/expected golden/runner/cases.json golden/redaction redact.rs` prints nothing.
- Guard mutation: a backslash added to one recorded word in a spawns.json fails `no_recorded_powershell_word_holds_a_backslash_or_a_double_quote`; the fixture was restored and `git status` shows no fixture change but deltas.json.

## Design choices

1. Shared TS module `src/backend/utils/powershellLiteral.ts`, importing nothing. The defect existed because the literal was hand-copied twice; the dependency-cruiser `no-cross-store-manager` rule forbids steam importing gog, so the one copy lives in a neutral place. `windowsElevation.ts` no longer exports `toPowerShellLiteral`; its test imports it from the new module.
2. Rust `windows_argument` always wraps. Wrapping only when needed (as `toWindowsArgument` does) would have changed all 55 recorded strings and broken the `'"<flag>"','"` / `"'` frame `redact_wrapped` matches. Always wrapping is valid CommandLineToArgvW quoting and keeps the old word byte for byte for any part with no backslash and no `"`.
3. The runner word (`'"<runner path>"'`) is unchanged.

## Deviations from Plan

None in behaviour. Notes:
- The sibling tasks' work (adr chunk_oracle, adt ByteWindow, their deltas and the count pins) is intact; the new delta key and test sit beside theirs.
- The pre-edit lib-test baseline for `runner::` and the Task 1 four-suite count were derived from post-change counts minus the added tests, not run separately first.
- The shell layer used by this run rewrites backslash pairs and `\u` escapes in command text, so every non-ASCII character in the new TS test files was converted to `\uXXXX` escapes after writing (the plan asks for ASCII source) and Rust test strings holding backslashes are raw strings. Verified by grep: no non-ASCII byte in the new/changed TS test files.

## Follow-up filed

`.planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md` (severity minor, platform any, ready code): `runNileSetup`'s Windows branch hands powershell `Start-Process` its command and args as bare words.

## Owed to CI or live checks

- The windows-latest leg of `rust-test.yml` runs `windows_quoting.rs` on the next push; not observed. Nothing was pushed.
- The win32 jest round trips run on this machine only (CI jest is ubuntu-only, so they are skipped there); the pure literal cases run everywhere.
- No elevated (`-Verb RunAs`) run was done; the round trips use `elevate: false`.

## Self-Check: PASSED

Created files exist (powershellLiteral.ts, its test, the Nile todo), commits 91a1eb977, 84d679696 and 966230cab are on main, and the working tree holds only this SUMMARY, the orchestrator's STATE.md edit and the pre-existing untracked files.
