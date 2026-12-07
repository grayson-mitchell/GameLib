---
status: diagnosed
trigger: "epic-move-no-folder-picker: On an installed Epic game (SOMA, 21 GB, macOS), Move… -> confirm shows the confirmation dialog but then no folder picker opens (UAT test 20, gap G-100-20)"
created: 2026-11-22
updated: 2026-11-22
---

## Current Focus

hypothesis: CONFIRMED (mechanism) - the folder picker IS requested and an NSOpenPanel IS created, but as a sheet on a window that is not the visible main window, so it is never shown and never completes. The renderer's `await window.api.openDialog(...)` therefore never settles. Not Epic-specific, not Phase 100 code.
test: unified log + WindowServer log + CGWindowList + rfd/tauri-plugin-dialog source
expecting: n/a - diagnose-only, goal find_root_cause_only
next_action: return ROOT CAUSE FOUND to caller; no source edits, no commits

## Symptoms

expected: On the game page Install tab, Location row, clicking Move… shows a confirmation dialog; confirming opens the OS folder picker; picking a folder starts the move ("Moving…", footer percent).
actual: "fail: clicking on move, get the confirmation dialog, but then no file explorer opens." (Epic game SOMA, install path /Users/graysonmitchell/Games/GameLib/SOMA, 21 GB.) Earlier (UAT test 6) Move… DID work on a GOG game (Balrum).
errors: None reported
reproduction: UAT test 20
started: Discovered 2026-11-22 during UAT; Phase 100 gap-closure plans 100-11..14 touched this path.

## Eliminated

- hypothesis: Epic/legendary vs GOG store difference in the Move flow
  evidence: LocationRow -> useInstallLocationActions.startMove -> onMoveInstallYesClick -> window.api.requestAppSettings() -> openDialog() is runner-agnostic (runner is only passed to moveInstall AFTER the picker returns). installActionGates shows Move for any managedStore. The picker was in fact requested for SOMA (see Evidence 5), so the flow reached the picker.
  timestamp: 2026-11-22

- hypothesis: Phase 100 gap-closure (100-11 LONG_RUNNING_CHANNELS, 100-13 rowAction/useInstallLocationActions/LocationRow) caused it
  evidence: the frontend code ran through to the picker call; the running app is the installed /Applications/GameLib.app (built 16:20, after the 07:45 100-13 commits) and its gamelib-shell binary already contains moveInstall/changeInstallPath/steamRemoveAllCopies in LONG_RUNNING_CHANNELS. `openDialog` was already LONG_RUNNING (Phase 35 plan 07) and in sidecarRpc UNBOUNDED_RUST_CHANNELS. No timeout/early return exists between the confirm click and the picker call.
  timestamp: 2026-11-22

- hypothesis: stale 'moving' status / gate / remembered last-used folder / default path returns early after confirm
  evidence: the confirm dialog opened (Move not gated), no `moveInstall` or `Moving SOMA` line exists in gamelib.log (the move never started, so no status was set). `defaultPath` = config.defaultInstallPath = /Users/graysonmitchell/Games/GameLib (exists, same value as the Balrum run). onMoveInstallYesClick has no early return before `openDialog`.
  timestamp: 2026-11-22

- hypothesis: openDialog rejected / swallowed error (useOpenDialog catch, showOpenDialog catch -> canceled)
  evidence: gamelib.log has no `openDialog failed` (renderer logError) and no `[host] dialogs.showOpenDialog()` warning; and a swallowed error would have returned promptly - instead the panels are STILL alive 4+ minutes later (Evidence 6), so the call never returned at all.
  timestamp: 2026-11-22

## Evidence

- timestamp: 2026-11-22
  checked: ~/Library/Logs/GameLib/gamelib.log around the SOMA attempt
  found: 19:12:24 `[dialog] current key=3` -> 19:12:26 `[dialog] closed key=3` (confirm Yes clicked, 2 s later); 19:12:36 `[dialog] current key=4` -> 19:12:38 closed (user retried). NO moveInstall / Moving / openDialog-failed / [Shell] dialog line afterwards. Compare Balrum: 18:01:16 dialog key=1 -> 18:01:18 closed -> 18:01:38 `Moving Balrum to .../testmove` (picker was open ~20 s, user chose a folder).
  implication: Yes was clicked both times; nothing downstream ever resolved or failed.

- timestamp: 2026-11-22
  checked: process list / app bundle
  found: the running app is /Applications/GameLib.app/Contents/MacOS/gamelib-shell pid 13378 (installed bundle v0.11.0, built Nov 22 16:20, started 18:00:55), NOT `pnpm tauri:dev`. Hardened runtime, no get-task-allow, so no debugger attach. `strings` on its shell shows LONG_RUNNING_CHANNELS contains openDialog, moveInstall, changeInstallPath, steamRemoveAllCopies.
  implication: the build includes 100-11; frontend ran the same code for Balrum (works) and SOMA (fails).

- timestamp: 2026-11-22
  checked: macOS unified log (`/usr/bin/log show --info`) for pid 13378 and com.apple.appkit.xpc.openAndSavePanelService (pid 13674) at 19:12:26-19:12:42
  found: at 19:12:26.865 gamelib-shell connects to openAndSavePanelService; 19:12:27.095 `-[NSOpenPanel beginSheetModalForWindow:completionHandler:] canChooseFiles:0 canChooseDirectories:1`; 19:12:27.138 service logs `Displaying <NSOpenPanelServicePanel>`; the same sequence repeats at 19:12:38.597/38.620 for the second Move. WindowServer: `adding window 62735 ... updated window 62735 from "none" to "hidden"` and NO OrderWindowGroup / main-appearance / visible-window-list events for panel windows f50f-f512 (62735-62738). For the successful Balrum panel at 18:01:18 the same log shows the panel window made active main (f4a6) and `Window Server visible window list changed`.
  implication: the picker WAS requested and WAS created on the first attempt, but as a SHEET (beginSheetModalForWindow) and it never became visible.

- timestamp: 2026-11-22
  checked: CGWindowListCopyWindowInfo for pids 13378 and 13674 at ~19:17
  found: four 'Open' windows (62735/62737 owned by GameLib, 62736/62738 by Open and Save Panel Service), layer 2147483628 (CGShieldingWindowLevel, set by rfd), bounds 880x448 at (100,1240), none on-screen. The visible GameLib main window 62625 is on-screen at (1925,272) 1280x800 and is NOT where either panel is. Also present: a hidden 464x592 window titled "https://www.epicgames.com" (62643, the Epic OAuth login window created 18:06:40, ordered out 18:07:27 but never destroyed), plus four 3440x30 windows at (0,0) created before the main window.
  implication: both panels are still pending ~4 minutes later; they will never complete on their own. They are not attached to the visible main window.

- timestamp: 2026-11-22
  checked: `sample` of gamelib-shell and of the panel service
  found: shell main thread idle in NSApplication run loop (not inside a runModal); no dialog worker visible but several unsymbolicated threads parked on dispatch semaphores/`read`/`accept`; panel service idle in its run loop.
  implication: consistent with `blocking_pick_folder` workers parked waiting for a completion that never fires (cannot name them without symbols).

- timestamp: 2026-11-22
  checked: tauri-plugin-dialog 2.7.2 and rfd 0.16.0 sources in ~/.cargo/registry (versions from src-tauri/Cargo.lock)
  found: `rpc_dialog_open` (src-tauri/src/dialogs.rs:161) builds `app.dialog().file()` and never calls `set_parent`. The plugin's `pick_folder` -> `AsyncFileDialog::pick_folder()` -> rfd `ModalFuture::new(win=None, ...)`, which does `win = app.mainWindow().or_else(|| app.windows().firstObject())` and, if the app is running and a window exists, `beginSheetModalForWindow` on THAT window (rfd macos/modal_future.rs). `blocking_pick_folder` is `sync_channel(0)` + `rx.recv().unwrap()` with no timeout. rfd also sets the panel level to CGShieldingWindowLevel, matching the observed layer.
  implication: the shell hands the picker's placement to AppKit's `mainWindow`/first-window guess; a sheet on a window that is hidden (or not the visible main window) is never presented and its completion never runs, so the blocking call never returns.

- timestamp: 2026-11-22
  checked: hang propagation up the stack
  found: dialog_open is on sidecarRpc UNBOUNDED_RUST_CHANNELS (comment: bounded 60 s would wrongly report cancel); `openDialog` is on shell LONG_RUNNING_CHANNELS; useOpenDialog only catches rejections, and none occurs. useInstallLocationActions.onMoveInstallYesClick awaits `openDialog` inside `moveRow.run`, so `phase` stays 'busy' forever. LocationRow drives the Move button's busy look from `is.moving` (game status), not `moveRow.phase`, so a stuck picker shows NOTHING. dialogs.ts `showOpenDialog` also (unlike showMessageBox/showErrorBox) does not call `raiseMainWindowIfHiddenByGameLib()` first, and the shell logs nothing when a picker opens or returns.
  implication: a never-shown picker is silent in the UI and in every log - exactly the reported symptom and the empty log.

- timestamp: 2026-11-22
  checked: what changed in the session between the working Balrum Move (18:01:18) and the failing SOMA Move (19:12:26)
  found: (a) an Epic login happened at 18:06:40-18:07:27 (leaves hidden window 62643 in NSApp.windows); (b) at 19:10:46.485 macOS created a `TextInputUI CursorUIViewService` remote view for GameLib (keyboard focus deferred to a `viewbridge-key-window`), and WindowServer shows the main window f4a1 `resign key/main appearance` at 19:10:46.509 with NO later `set active` for f4a1 until it went inactive at 19:12:42 even though the user clicked it at 19:11:34, 19:11:36, 19:11:37, 19:12:24, 19:12:26. At 18:01:18 the main/key window was in a normal active state when the picker was created.
  implication: the picker's parent is chosen at call time from AppKit's main/first window, so whether the picker appears depends on window/focus state. The exact parent NSWindow could not be read back (hardened runtime blocks lldb; Accessibility not granted), so "which window it attached to" is inferred, not observed.

## Resolution

root_cause: The folder picker is presented as an NSOpenPanel SHEET on a window GameLib never chooses. `rpc_dialog_open` (src-tauri/src/dialogs.rs) calls tauri-plugin-dialog `blocking_pick_folder()` with no parent; rfd 0.16.0's macOS `ModalFuture` then picks `NSApp.mainWindow`, falling back to `NSApp.windows.firstObject`, and calls `beginSheetModalForWindow` on it. On the failing attempt the sheet's parent was not the visible main window (the panel windows were created `hidden`, never ordered on screen, and are still parked off-screen), so AppKit never presented it and its completion handler never fires. `blocking_pick_folder` is a rendezvous `recv()` with no timeout, `dialog_open`/`openDialog` are deliberately unbounded, so the sidecar invoke and the renderer's `await window.api.openDialog(...)` in `onMoveInstallYesClick` never settle: no folder chooser, no move, no error, no log line. Not Epic-specific (the frontend path is runner-agnostic, picker was requested for SOMA) and not caused by Phase 100 plans 100-11..14. It is state dependent: it worked for Balrum at 18:01 when the main window was normally active; by 19:10:46 the main window had resigned key/main to a macOS CursorUI remote-view window and never regained it, and an Epic login window had left a hidden NSWindow behind, so AppKit's main-window lookup no longer yielded the visible main window.
fix: (diagnose-only, none applied)
verification: (none - diagnose-only)
files_changed: []

Suggested fix direction (not applied):
- In `rpc_dialog_open` pass an explicit parent: `app.get_webview_window(MAIN_WINDOW_LABEL)` -> `builder.set_parent(&window)` so rfd targets the visible main window instead of guessing; if the main window is hidden (tray), show/raise it first (the sidecar already has `raiseMainWindowIfHiddenByGameLib`, used by showMessageBox/showErrorBox but not showOpenDialog). Alternative with precedent in this file: call rfd directly (as `rpc_dialog_message` does) with the parentless `runModal` path, which always displays.
- Make a never-shown picker diagnosable: shell log lines when dialog_open presents and returns, and consider a watchdog that notices a sheet which was never ordered on screen.
- Consider making the Location row's busy look reflect `moveRow.phase` while the picker is up, so a stuck picker is not silent.
- Cheap discriminating checks for the operator: quit and relaunch GameLib (the two orphaned panels die with the process), then retry Move on SOMA; and/or retry Move on Balrum in the CURRENT session (expected to hang too if the cause is window state rather than the game). Other picker entry points (Settings browse buttons, Locate) share `rpc_dialog_open` and should show the same behaviour in the bad state.
