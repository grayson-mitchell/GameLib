---
quick_id: 261230-bsh
description: "Bottled Steam Setup: silent installer, first run started and watched, progress shown"
date: 2026-12-30
todo: 2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md
---

# Quick 261230-bsh: Bottled Steam Setup hands off after SteamSetup.exe

## Measured first (throwaway CrossOver bottle, deleted afterwards)

- `SteamSetup.exe /S` in a fresh `win10_64` bottle: exit 0 in about 2 s, no window; the wine launcher returns only
  when the install is complete (`steam.exe`, `bin`, `public`, `uninstall.exe`), with and without `--wait-children`.
- The first `steam.exe` run updates itself in two passes and shows its sign-in window after about 55 s.
  `logs/bootstrap_log.txt` holds `Downloading update (X of Y KB)...` several times a second.
- `logs/steamui_login.txt` holds `SetLoginState: WaitingForCredentials`, then `SetLoginState: Success` (real bottle).
- `steam.exe -shutdown` closed the client in 2 s.

## Tasks

1. `bottled/first_run.rs` (new): start `steam.exe`, watch the two logs, publish a phase, raise the sign-in window once,
   and after the sign-in close Steam with `-shutdown` so the first Play starts one that reads the new manifest.
2. `bottled/provision.rs`: `/S`, wait for the installer's exit (bounded), answer an error when `steam.exe` is missing,
   then hand to the first run. `steamBottleStatus` carries `firstRun`.
3. Renderer: the setup is ready only when the first run ended; the notice names each phase and shows a bar.
   The deferred install resumes at that point.
4. Tests, goldens (deltas documented), `en` catalogue and presence baseline, IPC snapshots.

<verify>
cargo test -p gamelib-steambridge; shell crate `steam_bottle` tests; jest for the touched suites; codecheck; lint;
planning-gates; `npx prettier --check` over the exact files written (`public/locales` and `.planning` are ignored by it).
</verify>

## Owed

Live gate on the Mac: a first-time Setup with a real sign-in.
