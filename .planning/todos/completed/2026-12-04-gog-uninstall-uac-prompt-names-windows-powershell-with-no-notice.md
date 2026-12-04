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

## Resolution (quick 261205-bgm, 2026-12-05)

**Cause.** The uninstall's Windows branch elevates one step directly (`runElevatedSteps` with `gogUninstallStep`) and
sent nothing first. The live check saw its prompt name Windows PowerShell, which is quick 261204-bjw D-E's reopen
condition. Why the prompt names PowerShell is still not established from the code: one step elevates `unins000.exe`
through `Start-Process -Verb RunAs`. The live check's program-location item answers it.

**Change.** `src/backend/storeManagers/gog/setup.ts` exports `announceUninstallElevation` and
`announceDlcRemovalElevation`, beside `announceSetupElevation`. All three are one call of a private
`sendPermissionNotice`, which holds the try / `notify` / catch; `announceSetupElevation`'s strings, return values and
warning text are unchanged. `GOGGame.uninstall`'s Windows branch and each DLC uninstaller in `update()`'s removal loop
now resolve the game's title, send the notice, wait `waitForPermissionNotice` only when it went out, then run their
unchanged `runElevatedSteps` step. The four keys are `notify.gog.uninstallElevation.title`,
`notify.gog.uninstallElevation.body`, `notify.gog.dlcRemovalElevation.title` and `notify.gog.dlcRemovalElevation.body`,
written by `pnpm i18n`.

**Decisions.**
- D-01: one notice on the uninstall's Windows branch, right before the elevated launch and only when `unins000.exe`
  exists, because only then does a prompt come. bjw D-A (an OS notification), D-C (best effort), D-D (the title
  unescaped) and D-F (the `gamelib` namespace) are applied unchanged. The body says the prompt "may" name Windows
  PowerShell, which stays true whatever the program location turns out to be.
- D-02: the lead is quick 261205-arm's, shared, with no second mechanism: the same `SETUP_PERMISSION_NOTICE_LEAD_MS`
  (name kept) and the same unref'd `waitForPermissionNotice` on the boot clock. A notice that throws gets no wait.
- D-03: the helpers live in `setup.ts` beside the lead; `windowsElevation.ts` stays free of UI and i18n.
- D-04: DLC removal during an update gets the notice too, one per DLC uninstaller prompt (see below).
- D-05: four `gamelib` keys, and the presence baseline regenerated once (see Catalogue).

**DLC removal.** It takes the same single-step elevation as the uninstall, so its prompt names whatever the
uninstall's names. The user chose Apply in Modify Install, an update rather than a removal, so nothing on screen says
what the prompt is for, and the update's own `Update Started` notification goes out the same second as the prompt,
which 261205-arm showed is not seen. One notice per prompt keeps the uninstall's pairing; the loop itself is
unchanged. Its wiring is pinned by a grep and an order gate rather than an integration test: there is no
`GOGGame.update` harness, and `update()` reaches `GOGUser.getCredentials` before the DLC loop. The helper's wording and
return values are pinned cross-platform in `setupFailure.test.ts`.

**Catalogue.** The baseline regeneration also recorded quick 261204-l6w's `box.quit.gameRunningNamed` and
`box.quit.gamesRunning`, which had been unrecorded since `cb8871f13` (96 hard failures at `9b7bb36fa`). The gamelib
lint now reports 0 hard failures, and no other key was recorded.

**Verified.** Commits `a9a0166c1` (RED), `14689e1b7` (GREEN, uninstall), `2546e5308` (RED) and `39d3a782e` (GREEN,
DLC removal). `setupFailure.test.ts` passes 13 (9 before); `uninstallSafety.test.ts` passes 16 (13 before); all 14
files in `gog/__tests__/` pass 191 with the same 3 pre-existing Windows-local `gogImportGame` comet failures; the
seven source pins that read `gog/games.ts` pass 148 with the same pre-existing `runnerLaunchClass` T-88.2-29 failure.
The win32 order cases (notice, gap, spawn with the unchanged argv; the spawn held until the lead elapses, with no
keep-alive reason; a throwing notice with no gap and a completed uninstall) ran on this Windows machine. CI is ubuntu
and skips them, so the CI-run guard is `setupFailure.test.ts`: both helpers' wording, unescaped title and return
values. `find-deadcode` (308 baselined), eslint (0 errors), prettier and `pnpm i18n --fail-on-update` pass.

**Not verified live.** Whether the uninstall banner is on screen before its prompt, what the prompt's program location
is, and the DLC path. Those are owed by
`.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`.
