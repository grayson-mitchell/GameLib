# Quick Task 261230-l5r: Remove all Steam installs - Context

**Gathered:** 2026-12-30
**Status:** Ready for planning

## Task Boundary

Source todo: `.planning/todos/pending/2026-12-28-remove-all-copies-deletes-while-steam-runs.md`. The sweep is
`src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs`, reached by `steamRemoveAllCopies`
(`src-tauri/src/steam_bridge_native.rs`), the button in `InstallTab/DangerZone.tsx` with `useUninstallActions.ts` and
`installActionGates.ts`.

A title has up to three Steam installs: native (Steam library), the shared `GameLibSteam` bottle, and its own bridge bottle.

## Operator decisions (locked, 2026-12-30)

1. **Say exactly what goes.** Rename the button to "Remove all Steam installs…" (title, failure and notice texts follow, including
   `copySurvives`). The confirmation lists each folder and each bottle that will be deleted, and says that mods and anything else inside
   them go too, and that copies kept elsewhere stay.
2. **Show it only when GameLib finds more than one of the three Steam installs.** Modded copies never count. So it never shows on
   Windows or Linux.
3. **The native copy goes the way Uninstall removes it**: through Steam where possible (helper, or Steam's own dialog when "Delete Steam
   games directly in GameLib" is off), with the running-game check. GameLib deletes the bottle and bridge copies itself.

GameLib does not look for modded copies and never deletes one it finds elsewhere.

## Orchestrator constraints (safety)

- Reuse `native_rule` / the existing native terminals; no second copy of the rule. Trap: `uninstall_native` reads `install_path` from the
  library entry, which with several copies may name the bridge or bottle copy. The native leg must use the native copy's own ACF path.
- The running check comes before anything is deleted; a running game refuses the whole sweep.
- Delete only what the confirmation listed: a copy that appeared since the box opened is not deleted.
- The list shown must match the deletion: say so when the per-game bottle goes with the bridge copy, and do not claim a bottle goes
  when the copy sits in the shared bridge bottle.
- A native copy handed to Steam is not yet removed: neither a failure nor counted as removed. Avoid a misleading "a copy survives" notice.
- An unreadable probe never makes the button appear and never widens a deletion. All existing guards stay.
- The button's query must not start processes or block page rendering, and must refresh after an install or uninstall.
- English strings only, by the repo's i18n conventions. Goldens recorded from the retired TypeScript: record deliberate differences the
  way the crate already does; do not silently re-record.

## Out of scope

Uninstall deleting a bridge bottle that holds other things: its own todo,
`2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md`.
