# Phase 100 deferred items

## From plan 100-17 (2026-12-27): main-window lookups that likely fail after a store visit

Read from source, not reproduced live.

- tauri 2.11.5 `get_webview_window(label)` returns `None` while the window holds a webview whose label
  differs from the window's (`Window::is_webview_window`).
- The store embed is added to the main window with `add_child` (`src-tauri/src/store_embed/open.rs`), and
  leaving the store route only hides it (`src/frontend/screens/WebView/useStoreEmbedHost.ts`). It is closed
  at app teardown.
- `src-tauri/src` still has 14 `get_webview_window(MAIN_WINDOW_LABEL)` sites (`main.rs`, `tray.rs`,
  `app_lifecycle.rs`, `login_window/owned_modal.rs`, `single_instance/windows_pipe.rs`). After a store
  visit these would see no main window: raise-before-dialog, tray show, second-instance focus, login sheet
  ownership.
- Cheap check: open a store page, go back to the Library, hide GameLib to the tray, then use the tray Show
  item. The fix, if confirmed, is `get_window(MAIN_WINDOW_LABEL)`, as `dialogs.rs` now does.

## From plan 100-20 (2026-12-27): the invoke-timeout branches have no producer

- `sidecar_invoke` (`src-tauri/src/relay_commands.rs`) awaits the native handler with no bound, and nothing in
  `src-tauri/` produces the `sidecar invoke timed out: <channel>` string. The 60 s bound went with the Node
  sidecar.
- So `isInvokeTimeout` never returns true in the running app. Its users are the move row
  (`useInstallLocationActions.ts`, CR-02) and, from 100-20, the shortcut, Show in Steam and Runs for me rows.
  Unit and render tests are the only exercise of those branches.
- A handler that never answers now leaves a switch pulsing at its requested position until the page remounts.
- Decide: delete the branches, or bound `invoke` again. If a bound returns, also reword the `runRowAction`
  hand-off log line, which speaks of "the game" and reads oddly for Runs for me.

## From plan 100-26 (2026-12-29): one Meta test needs a downloaded file

- `meta/__tests__/downloadHelperBinaries.test.ts`, the case named "the real committed public/bin/.release_tags still
  parses", reads a file that is gitignored (`public/bin/.gitignore`) and written by `pnpm download-helper-binaries`.
- It fails with ENOENT in a fresh checkout or worktree until that command has run. The test name says "committed".
  Not caused by phase 100. CI's own setup was not checked.
