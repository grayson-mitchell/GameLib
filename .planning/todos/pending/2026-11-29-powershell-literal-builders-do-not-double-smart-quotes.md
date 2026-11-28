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
