---
created: 2026-12-23T12:00:00.000Z
title: "scripts/verify-branding.cjs still reads the deleted storeManagers/gog/presence.ts"
area: tooling
files:
  - scripts/verify-branding.cjs (lines 193-200, the presence.ts read and its application_type check)
  - src-tauri/crates/gamelib-gog/src/http.rs (application_type "GameLib" now lives near line 417)
severity: minor
platform: any
ready: code
---

## Problem

From 92.1-REVIEW IN-01, validated open in 92.1-VALIDATION (Manual-Only). The script reads
`src/backend/storeManagers/gog/presence.ts`, deleted in 92.1-16, and asserts it does not contain `'Heroic Games Launcher'`.
`readText` swallows the missing file and records a failed `readable:` check. The script is wired into no `package.json` script
or workflow and already fails on other deleted files (`electron-builder.yml`, `paths.ts`, `tray_icon.ts`), so this is one more
stale entry in a script that no longer works.

## Fix

Preferred: delete the script, after confirming nothing references it. Otherwise repoint the check at
`src-tauri/crates/gamelib-gog/src/http.rs` and assert `application_type: "GameLib"`.

## Done when

No reference to the deleted `presence.ts` path remains in `scripts/`, or the script is gone.

## Resolution (2026-12-23)

Deleted `scripts/verify-branding.cjs`. A grep of the repo (outside `.planning/`, `node_modules` and worktrees) found no reference to it in
`package.json`, workflows, scripts or knip config, and the script already failed on other deleted files. The `application_type: "GameLib"`
fact it meant to guard lives in `src-tauri/crates/gamelib-gog/src/http.rs` and is covered by the gamelib-gog tests.
