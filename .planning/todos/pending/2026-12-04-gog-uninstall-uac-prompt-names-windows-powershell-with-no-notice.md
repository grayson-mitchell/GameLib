---
created: 2026-12-04T23:00:00Z
title: "GOG uninstall's UAC prompt names Windows PowerShell, and nothing says it is for the game"
area: gog-install
severity: minor
platform: windows
ready: code
files:
  - src/backend/storeManagers/gog/games.ts
  - src/backend/storeManagers/gog/windowsElevation.ts
  - src/backend/storeManagers/gog/setup.ts
found_by: 'Item 7 of the 2026-12-04 Windows live check of 2026-11-29-gog-declined-setup-retry-live-check.md, recorded by quick 261204-vo6'
---

## Problem

In the 2026-12-04 Windows live check (Balrum, GOG id 1769415595, `pnpm tauri:dev`), the operator saw the GOG
uninstall's UAC prompt name `Windows PowerShell`. The uninstall itself worked: at 21:48:21 it ran
`unins000.exe /VERYSILENT ... /KEEPSAVES`, kept `files\saves` and logged `Finished uninstalling`. Only the prompt's
wording is at issue: nothing tells the user the prompt is for removing the game.

## Background

Quick 261204-bjw D-E left uninstall unchanged, expecting the prompt to name the uninstaller because the uninstall
elevates one step directly (`gog/games.ts` ~L1324 runs `runElevatedSteps` with `gogUninstallStep`; `spawnElevated`
in `windowsElevation.ts` ~L107 spawns `powershell` with `Start-Process -FilePath <unins000.exe> ... -Verb RunAs
-Wait`). D-E set the reopen condition this live check met: if the prompt names Windows PowerShell, file a todo for an
uninstall notice.

Why the prompt names PowerShell is not established from the code. At fix time, expand the prompt's details and read
its program location to learn whether the prompt is for `powershell.exe` or for `unins000.exe`.

## Fix direction

An OS notification just before the uninstall's elevated launch, mirroring `announceSetupElevation` and quick
261204-bjw's decisions:

- an OS notification rather than an in-app toast (D-A);
- best effort, so a throw never blocks the uninstall (D-C);
- the title passed unescaped (D-D);
- strings in the `gamelib` namespace via `pnpm i18n` (D-F; `public/locales/` is prettier-ignored shipped source).

Consider the DLC-removal path during update, which takes the same single-step elevation (`gog/games.ts` ~L1471).
Apply the timing lesson of `2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`: a
notice handed off the same second as the prompt was not seen, so share that todo's gap or fix it first.

## Done when

- A GOG uninstall on Windows sends one notice naming the game before its UAC prompt.
- A test pins the notice before the elevated spawn, and that a throwing notice still lets the uninstall run.
- A Windows live run shows the notice before the prompt.

## Links

- The closed live check: `.planning/todos/completed/2026-11-29-gog-declined-setup-retry-live-check.md` (item 7)
- Quick 261204-vo6 (recorded it)
- Quick 261204-bjw (D-E)
- `.planning/todos/completed/2026-11-20-gog-windows-elevation-live-check.md` (why the uninstall keeps its elevation)
