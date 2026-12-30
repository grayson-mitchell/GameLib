---
quick_id: 261230-bsh
status: complete
date: 2026-12-30
live_check: passed
---

# Quick 261230-bsh: Bottled Steam Setup hands off after SteamSetup.exe

Closes the three open items of `2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md` in code. The
measurements are in the PLAN.

## What changed

- The installer runs with `/S` and is waited for (bound 5 min). No `steam.exe` afterwards is an error with Try again.
- `bottled/first_run.rs` starts Steam, follows `bootstrap_log.txt` and `steamui_login.txt`, raises the sign-in window
  once, and after `SetLoginState: Success` closes Steam with `-shutdown`. A closed window or 30 minutes without a
  sign-in ends as `skipped`, which is not an error: the first Play asks.
- `steamBottleStatus` carries `firstRun { phase, percent? }`. The notice names each step and shows a download bar.
- The deferred install now resumes after the first run, not when `steam.exe` appears.

## Decisions

- Steam is closed after the sign-in because a running client is not expected to notice a manifest GameLib writes, so
  `-applaunch` on it could miss the game. Not re-measured here. It never stops the bottle, and is skipped while a
  bottled game is live.
- The installer window's raise loop is gone with the window. `INSTALLER_SCRIPT` stays for the recorded goldens only.
- The provision goldens are read through the silent installer change; it is written out in the test's module doc.

## Checks

- `gamelib-steambridge`: all suites pass (1325 unit tests at the first full run, both bottled golden suites); clippy
  clean. Shell crate: the `steamlaunch_dispatch` tests pass (37); its other tests were not run.
- codecheck, lint, planning gates (12/12), IPC contract, translation guards and prettier pass.
- jest: one failure, not from this change: `genI18nGateScope` A-17, `ScriptsCard.tsx` in
  `meta/i18nForkTouchedFiles.json` is stale against main's history.

## Live run

Passed 2026-12-30 with Asguaard (332380): a first-time Setup with a real sign-in, the window raise, the `-shutdown`, the
resumed install and the first Play. Times are in the completed todo.
