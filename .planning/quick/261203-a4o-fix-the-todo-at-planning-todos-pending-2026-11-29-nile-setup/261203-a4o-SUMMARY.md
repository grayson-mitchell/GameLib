---
phase: quick-261203-a4o
plan: 01
subsystem: nile / windows post-install
tags: [powershell, quoting, nile, amazon, windows]
status: complete
requires: []
provides:
  - "nile post-install programs start on Windows with exactly the fuel.json Args, from the game folder"
  - "one shared home for the PowerShell quoting builders (backend/utils/powershellLiteral.ts)"
affects:
  - src/backend/storeManagers/nile/setup.ts
  - src/backend/storeManagers/gog/windowsElevation.ts
key-files:
  created:
    - src/backend/storeManagers/nile/windowsPostInstall.ts
    - src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts
    - src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts
    - .planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md
  modified:
    - src/backend/utils/powershellLiteral.ts
    - src/backend/storeManagers/gog/windowsElevation.ts
    - src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts
    - src/backend/storeManagers/nile/setup.ts
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - .planning/todos/completed/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md
decisions:
  - "The path literal (backtick-escaped brackets) is applied to the resolved ABSOLUTE path of a Command that is a file in the game folder, never to a relative Command (measured: a relative path with escaped brackets is not found)."
  - "No -Verb and no -Wait: elevation, waiting and failure reporting are unchanged and the last two are filed as a follow-up todo."
commits: 7
plan_head_before: 8cf6e5062460a5141c4e2f29314062665ee418a1
plan_head_after: 3f40aab08035a525387eb9ff834657f055eb6b7e
---

# Phase quick-261203-a4o Plan 01: Nile post-install quoting Summary

**On Windows, an Amazon game's fuel.json post-install program now starts from the game folder with exactly the Args fuel.json lists, and no Command or Arg can run as PowerShell, via single-quoted literals plus `-WorkingDirectory` and a game-folder-first file lookup.**

## Commits

| Commit | Message |
| ------ | ------- |
| c12e231d9 | test: nile post-install programs do not get their arguments (RED) |
| a7cc15a9a | refactor: share the PowerShell path, argument and argv builders |
| 84750f9b7 | fix: quote nile's post-install command and arguments for PowerShell |
| 5a4756408 | test: a nile post-install command loses to a program of the same name on PATH (RED) |
| d1a0dc84f | fix: start the nile post-install program from the game folder before PATH |
| 84fa2fe10 | docs: close the nile post-install quoting todo (see deviation 2: only the `git mv` rename) |
| 3f40aab08 | docs: resolve the nile post-install todo and file the waiting follow-up |

## Important behaviour change: actions with two or more Args start for the first time

At HEAD, `-ArgumentList` followed by two or more bare words failed with "A positional parameter cannot be found",
exit code 1, and the exit code was ignored, so nothing was logged. Every action with two or more Args never started.
After this fix they start. A program that asks for elevation will now show its own UAC prompt (no `-Verb RunAs` is
added by GameLib; Windows asks when the program's manifest does). Nobody waits for the program (unchanged, see the
follow-up todo).

## RED results (against the untouched source, real powershell.exe 5.1, no elevation)

`setupPostInstall.win32.test.ts`, first run: 6 failed, 2 passed.

| Case | At HEAD |
| ---- | ------- |
| two arguments (`/q`, `/norestart` after the probe's two) | exit 1: `A positional parameter cannot be found that accepts argument 'out.json'` |
| hostile folder (`o'brien [x] U+2019 $HOME`), relative command with space, `;`, `(`, `)`, `$x`, U+2019, 16 hostile Args | exit 1: `Unexpected token 'l' in expression or statement` and `The string is missing the terminator: '.` |
| folder holding all four typographic single quotes, U+201C/U+201D and `[y]` | exit 1: `The string is missing the terminator: '.` |
| ASCII-quote injection Arg (`; New-Item ... ; #`) | the marker file WAS written (injection ran) |
| U+2019 injection Arg | exit 1: `The string is missing the terminator: '.` (parse error, nothing ran) |
| backtick and `$(New-Item ...)` injection Arg | the marker file WAS written (injection ran) |
| injection payload in the Command | passes at HEAD (a quote in the Command is a parse error) and stays as a guard |
| `Args: []` and no `Args` key, via `.cmd` files | passes at HEAD, guards the empty `-ArgumentList` |

Task 2 RED (`5a4756408`): 1 failed, 10 passed. The `where.exe` copy in the game folder never ran (System32's won;
`the program never wrote ...out.json`). The bracket-and-backtick path case and the extension-less `redist\tool` case
passed at HEAD and stay as guards.

## Tests actually run

- Final: 9 suites, **106 passed, 0 failed, 0 skipped** on this win32 host: the seven planning-baseline suites
  (`powershellLiteral`, `windowsElevation`, `setupElevation.win32`, `uninstallSafety`, `setup.engine`,
  `storeLaunchHooks`, `fakeHomeIsolation`: 77 passed, identical to the baseline before and after the move, no assertion
  changed) plus `setupPostInstall.win32.test.ts` (11) and `windowsPostInstall.test.ts` (18).
- `pnpm codecheck`, `pnpm boundaries` (no dependency violations, 1338 modules), `pnpm backend-di-ceilings`,
  `pnpm find-deadcode` and `pnpm planning-gates` (12/12) pass. `cargo fmt -p gamelib-launch --check` exits 0.
- `npx eslint` clean and `npx prettier --check` clean over exactly the `.ts` paths written.
- After the runs: no `gl-a4o-*` folder left in the temp directory and no `tool.exe` or `where.exe` process running.
- No UAC prompt was raised by any test.

The hostile values covered by the tests: the five single-quote characters (U+0027, U+2018, U+2019, U+201A, U+201B), U+201C
and U+201D, `$`, `$(...)`, `;`, backticks, newlines, trailing backslashes (single and doubled), embedded `\"`, an empty
string, `-Verb`, `@(1)`, commas, parentheses, brackets, in the game folder name, the Command and the Args.

## Deviations from Plan

1. **[Rule 3 - tooling] Escapes in tool input.** Bash heredoc and Edit inputs collapsed `\\` and `\uXXXX` in two
   places (the moved header comment and the regex in `powershellLiteral.ts`, and one test block). Caught by the
   diff review and the failing builder cases, fixed before any commit that carried them. The shipped regex is
   byte-identical to the original (`git diff` shows only the move).
2. **Commit split.** In Task 3 a `git add` listing the already-renamed pending path failed with a fatal pathspec error
   after the rename was staged, and the following `git commit` ran anyway, so `84fa2fe10` holds only the `git mv`
   rename. The remaining files went into `3f40aab08`. The two together are the single docs commit the plan wanted. No
   amend, per the brief.
3. **Empty Command guard.** `filePathLiteral` also checks `command.length > 0` before asking `isFile`, in addition to
   the plan's `isFile` rule, so an injected `isFile` that says yes to everything still cannot turn an empty Command into
   the game folder. A builder case covers it.
4. **More cases than listed.** The win32 file has 11 cases (the plan listed fewer groups): extra hostile folder case with
   every typographic quote, a third injection payload (backtick and `$()`), and an injection payload in the Command.

## Owed (could not be run on this host)

- A live Amazon install on Windows with a real post-install program.
- A program that asks for elevation (its own UAC prompt now appears for actions with two or more Args).
- CI runs jest on ubuntu only: it runs the 18 builder cases and skips the 11 win32 round trips.

## Known Stubs

None.

## Threat Flags

None. No new network endpoint, auth path or schema. Threat register mitigations T-261203-a4o-01 to -04 and -07 are
covered by the round trips above; nothing was installed (`package.json`, `pnpm-lock.yaml`, `Cargo.lock` untouched).

## Follow-up filed

`.planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md`
(severity medium, platform windows, ready code): no `-Wait`, dropped `spawnAsync` result, unread `ValidReturns`,
`AlwaysRun` and `HideWindow`.

## Self-Check: PASSED

All created files exist, all seven commits are in `git log`, `commits: 7` measured from the ledger.
