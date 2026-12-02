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
