---
created: 2026-12-22T00:00:00Z
title: Report failed global setting and language writes, and the per-game flip-back
area: settings
severity: medium
platform: any
ready: code
files:
  - src-tauri/src/settings_native.rs
  - src/frontend/hooks/useSettingsContext.ts
  - src/frontend/screens/Settings/components/Tools/index.tsx
---

## Problem

Found in the 98.5 desk review (items 72, 73, 75). The rule "every refused or failed write is reported" holds only in part:

- A failed per-game write pushes `gameSettingWriteFailed` (settings_native.rs 311-316, 394-427), but only the install dialogs show it
  (`InstallModal/settingsSaveFailed.ts`). On the settings screen nothing is shown: the screen re-reads and the control flips back
  (`useSettingsContext.ts` 165-181).
- A failed global setting write is only logged (settings_native.rs 311 skips the push for `default`), so the screen keeps the new value.
- A failed language change is only logged and still answers success (settings_native.rs 228-263).
- Outside the rule: when a tool call fails early the settings button can stay "running" (`Settings/components/Tools/index.tsx` 27-49 has no `finally`).

## Fix direction

Carry a failed or refused write to the screen for global settings, language and the per-game settings screen (a toast or the same
dialog), and add the `finally` to the tools button.

Source: `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-DESK-EVIDENCE.md`.

## Resolution (2026-12-24): every failed write now reaches the screen

Fixed by quick 261224-dt3 (`87585e2536`, `d496991ead`, `4aa8dcf0c3`, with two gate follow-ups `7bd6333ae4` and
`3e8d9ae45d`).

- Every refused or failed `setSetting` (global or per-game) and `changeLanguage` is one `gamelib.log` line and one push of
  the app name and key. An app-wide handler shows one "Settings not saved" dialog from any screen.
- The global settings screen re-reads the stored value, as the per-game one does. The focus row, the changelog and Comet
  flags and the window frame are put back too.
- The UI language stays as picked, and the dialog says which part was not saved. The window reads its language from
  `store/config.json`, which is written separately, so going back to `defaultSettings.language` could switch the window to a
  language the user never picked.
- The event is renamed from `gameSettingWriteFailed` to `settingWriteFailed`, with no shim.
- A failed install-dialog save (`writeConfig`) now only rejects, so its caller's message is the only one.
- The Winecfg and Run EXE buttons stop showing "running" when the tool call fails.

Not done: no live check. The dialog has not been seen in a running app.
