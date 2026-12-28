# Quick Task 261228-ue7: Steam uninstall fixes - Context

**Gathered:** 2026-12-28
**Status:** Ready for planning

<domain>
## Task Boundary

Four todos in `.planning/todos/pending/` (read each in full):

1. `2026-12-25-steam-uninstall-on-windows-leaves-the-client-listing-it.md` (medium)
2. `2026-12-22-first-uninstall-of-a-steam-game-fails-with-directorynotempty.md` (minor)
3. `2026-12-03-steam-uninstall-running-check-misses-a-game-only-steam-error-16-catches.md` (minor)
4. `2026-12-22-cancelled-steam-install-leaves-no-downloads-history-entry.md` (minor)

Out of scope: `2026-12-20-quit-during-a-move-or-uninstall-does-not-ask.md` (batch 2), the files of the open Phase 100 plans
100-22 to 100-26, and `2026-12-25-steam-game-end-not-seen-on-windows.md`.
</domain>

<decisions>
## Implementation Decisions (operator, locked)

### Uninstall on Windows and Linux (decided 2026-12-27)
- While the Steam client is running, GameLib hands the uninstall to it (`steam://uninstall/<appid>`), also with "Delete Steam games
  directly in GameLib" on. Steam's own box confirms, so GameLib shows none (told to the operator 2026-12-28).
- With Steam closed, GameLib deletes the game itself as today, after its own confirmation.
- macOS keeps its helper route.

### Folder not empty (decided 2026-12-28)
- Wait about a second, try the folder removal once more, and write the names of any leftover files to the log. If the second try
  fails too, the error shows as today.

### Cancelled downloads in the history (decided 2026-12-28)
- For every store: a cancelled download that had started is listed as cancelled, also when it was paused when cancelled.
- One that was still waiting its turn and never started leaves no entry.

### Linux leftovers (decided 2026-12-28)
- When GameLib deletes a game itself, `compatdata/<appid>` and `shadercache/<appid>` both stay, as today. Saves may be in the first.

### Claude's Discretion
- Todo 3 may already be fixed: `41f68fc03c` (2026-11-18, quick 261118-uma) added a process scan by executable path to the on-demand
  running read, after the finding of 2026-11-07. Prove it with a test before changing anything; if a gap is left, close it.
- How "Steam is running" is read on each platform (reuse the check the launch and adoption code uses).
- The setting's help text, if it needs to say what happens on Windows and Linux.
</decisions>

<specifics>
## Specific Ideas

- The delegate route exists end to end: `gamelib-steamlaunch/src/uninstall_route.rs` (mode `delegate`), `gamelib-steaminstall/src/uninstall.rs`
  (`delegate_to_steam`), the uninstall poll with its "Steam did not start the uninstall" notice, and the renderer's route query
  (`delete_route_answer` in `src-tauri/src/steamlaunch_dispatch.rs`, `steamUninstallConfirm.ts`). The query and the uninstall must read the
  same rule, and the case where Steam starts or quits between the two must stay safe.
- The folder removal is `remove_copy` in `gamelib-steampoll/src/acf_copies.rs`; it is shared by native, bottle and bridge copies.
- History entries are written only by `add_to_finished` at the end of a run (`gamelib-downloads/src/actor.rs`); `cancel` writes none.
</specifics>
