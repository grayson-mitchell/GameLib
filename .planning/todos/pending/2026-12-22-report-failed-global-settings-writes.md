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
