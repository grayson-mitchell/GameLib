---
created: 2026-11-29T12:00:00.000Z
title: "runNileSetup hands PowerShell the post-install command and its arguments as bare words"
area: windows
files:
  - src/backend/storeManagers/nile/setup.ts:184-197 (runNileSetup Windows branch)
severity: minor
platform: any
ready: code
---

## Problem

Found while planning quick 261129-adq. On Windows, `runNileSetup` spawns powershell with
`Start-Process -FilePath <action.Command> -ArgumentList <action.Args...>` as bare argv words. powershell.exe rebuilds its
script from argv without quotes (measured 2026-11-20, recorded in the `windowsElevation.ts` header). So a fuel.json
Command or Arg holding a space splits, and `$`, `;`, a backtick or a parenthesis in one is read as PowerShell syntax.
No failure has been reported, and the values are publisher-supplied.

## Solution

Build the statement with literal-safe quoting. Use `toPowerShellLiteral` from `backend/utils/powershellLiteral` (quick
261129-adq). Move `toPowerShellPathLiteral` and `toWindowsArgument` from `gog/windowsElevation.ts` beside it, because
nile cannot import gog. Add a jest case that runs on any OS and a win32 real-PowerShell round trip.

## Resolution (2026-12-03)

Closed by quick 261203-a4o (commits c12e231d9, a7cc15a9a, 84750f9b7, 5a4756408, d1a0dc84f).

- The defect was wider than the todo says. At HEAD any action with two or more Args never started: `-ArgumentList`
  followed by two or more bare words fails with "A positional parameter cannot be found", exit code 1, and the exit code
  was ignored, so nothing was logged. A game folder holding `[x]` made every program fail to start, because
  Start-Process resolves the program as a wildcard path. And a bare Command lost to a program of the same name on PATH
  (a game's own `where.exe` lost to System32's).
- `postInstallPowerShellArgs` (`nile/windowsPostInstall.ts`) builds one statement. Command, every Arg and the game folder
  go through single-quoted literals, so no fuel.json value runs as PowerShell, and `-WorkingDirectory` carries the game
  folder as a path literal. `toPowerShellPathLiteral`, `toWindowsArgument`, `toStartProcessArgumentList` and
  `powershellCommandArgs` moved to `backend/utils/powershellLiteral.ts` (nile cannot import gog).
- The path literal is applied to the RESOLVED ABSOLUTE path of the Command when that is a file in the game folder, and not
  to Command itself. Measured 2026-12-03: the literal `'redist`[x`]\tool.exe'` is NOT found when relative, while
  `'redist[x]\tool.exe'` starts, so the todo's own proposal would have broken a case that works today. A Command that is
  no file in the game folder (a program on PATH, an extension-less name) is handed over as fuel.json wrote it.
- Proved by `setupPostInstall.win32.test.ts` (11 cases, real `setup()` through the real powershell.exe, win32 only, no
  elevation, fake HOME) and `windowsPostInstall.test.ts` (18 builder cases, any OS). RED at HEAD: two Args exit 1 with the
  positional-parameter error; a hostile folder and command exit 1 with a parse error; the typographic-quote folder exits 1
  with "The string is missing the terminator"; an ASCII-quote Arg and a `$(...)` Arg each wrote their marker file; a
  U+2019 Arg exits 1 with the terminator error; a copy of node named `where.exe` never ran. The no-argument case and the
  bracket-and-backtick and extension-less cases passed at HEAD and stay as guards. GREEN: 9 suites, 106 passed, 0
  failed, 0 skipped (the seven planning-baseline suites are 77 passed, unchanged).
- Elevation, waiting and failure reporting are unchanged: no `-Verb` and no `-Wait` is added, and `setup()` still resolves
  when a program could not be started. Because actions with two or more Args start for the first time, a program that asks
  for elevation now shows its own UAC prompt. The waiting and failed-start part is filed as
  `2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start`.
- Not run: no live Amazon install, no program that asks for elevation, and the win32 round trips only on this host (CI
  jest is ubuntu-only, so it runs the builder cases).
