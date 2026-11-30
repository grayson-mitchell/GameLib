---
created: 2026-11-29T12:00:00.000Z
title: "The TS PowerShell literal builders double only the ASCII apostrophe, so a typographic apostrophe closes the literal"
area: windows
severity: medium
platform: any
ready: code
files:
  - src/backend/storeManagers/gog/windowsElevation.ts:27-29 (toPowerShellLiteral)
  - src/backend/storeManagers/steam/clientSetup.ts:54 (toPowerShellLiteral)
---

## Problem

Found while fixing the Rust runner's PowerShell form (quick 261129-21p). Both `toPowerShellLiteral` builders write
`'${value.replaceAll("'", "''")}'`: they double only U+0027. Windows PowerShell 5.1 also ends a single-quoted string at
U+2018, U+2019, U+201A and U+201B (measured 2026-11-29: `'a<U+2019>b'` fails with "The string is missing the
terminator"; `'a<U+2019><U+2019>b'` is a three-character string; U+201C is not special). So an install path or a
GOG-supplied string holding one, a typographic apostrophe in a title folder for instance, closes the literal: at best the
elevated statement fails to parse, at worst text after it runs in an elevated PowerShell.

## Solution

Double all five characters, as `gamelib-launch` `powershell_literal` (`call_runner.rs`) does since quick 261129-21p, with
one jest case per character. Verifiable on any machine. `windowsElevation.ts` was another batch item's file when this
was found, so it was not edited there.

## Resolution (2026-11-29)

Closed by quick 261129-adq (commit 91a1eb977).

- One shared builder, `src/backend/utils/powershellLiteral.ts` (`toPowerShellLiteral`), doubles U+0027 and U+2018 to
  U+201B. `windowsElevation.ts` and `clientSetup.ts` both import it and both private copies are deleted. It is a neutral
  module because the `no-cross-store-manager` rule forbids steam importing gog. `pnpm boundaries` passes.
- `powershellLiteral.test.ts` has one jest case per single-quote character (it.each over the five) and a case showing
  U+201C, `$` and the backtick are left alone. `clientSetup.test.ts` gains a case with U+2019 in the installer path.
- Two real-PowerShell 5.1 round trips (win32 only, not elevated, through `createRealRunner()`). RED at HEAD: the
  injection case wrote its marker file (a U+2019 payload ending in `; #` ran `New-Item`), and the smart-folder case
  (probe and working directory under a folder holding U+2019, U+2018, U+201A and U+201B) exited 1. GREEN: the marker
  is not written, argv and cwd arrive verbatim. The five suites went from 58 passed to 67 passed, 0 failed, none
  skipped.
- Checked on this Windows host only. CI is ubuntu-only for jest, so the win32 round trips are skipped there and the pure
  cases run everywhere.
