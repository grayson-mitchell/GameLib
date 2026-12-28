---
phase: quick-261229-c3g
plan: 01
status: complete
completed: 2026-12-29
requirements-completed: [QUICK-261229-c3g]
commits: 4
plan_head_before: 460a86a9e3
plan_head_after: 66645f9e5f
key-files:
  modified:
    - src-tauri/crates/gamelib-app/src/quit.rs
    - src-tauri/crates/gamelib-app/src/links.rs
    - src-tauri/src/quit_native.rs
    - src-tauri/src/links_native.rs
    - src-tauri/src/wake_lock.rs
    - src-tauri/src/app_shell_native.rs
    - src-tauri/src/launch_dispatch.rs
---

# Quick 261229-c3g: quit and sleep fixes

A quit now asks before it ends a move or an uninstall and names a bridged game beside a download, a link launch that the
exit cut short shows no box, and the OS holds one sleep assertion per kind until its last owner lets go.

## Commits

- `9c1f41ef1d` fix: ask before quitting during a move or an uninstall
- `eb2a6c7d75` fix: no failed-launch box for a link launch the exit ended
- `a5906be671` style: `cargo fmt` and one clippy fix on the two commits above
- `66645f9e5f` fix: hold one sleep assertion per kind until its last owner lets go

## Tests

Seen to fail before the fix:

| Area | Failed / passed before |
| --- | --- |
| `gamelib-app` `quit.rs` | 6 / 14 |
| shell `quit_native` (with `uninstall_native`, `app_update_native`) | 3 / 77 |
| `gamelib-app` `links.rs` | 1 / 153 |
| shell `links_native` (with `launch_native`) | 1 / 39 |
| shell `wake_lock`, `app_shell_native` | 3 / 153 |

After:

- `cargo test -p gamelib-app`: 248 passed, 0 failed.
- `cargo test -p gamelib-shell`: 2214 passed, 0 failed, 2 ignored.
- Meta jest: 347 passed (task 1 files) and 417 passed (task 3 files); the two sets overlap.
- `lint-translations:gamelib` 0 hard failures; the baseline gained the two new keys only.
- clippy clean for the host and `x86_64-pc-windows-gnu` (shell with `-A dead_code`); the Windows dead-code list is the same
  four functions as before. `cargo fmt --check` clean.
- No recorded golden case changed except `quit/deltas.json`.

The Linux wake-lock arm was read, not compiled.

## What the todos had wrong

- Sleep blocker: its symptom was already fixed (cf284bd121). What was left is that the second owner held nothing.
- Download beside a bridged game: the case was already recorded (`download-and-bridge-yes`). The fault was the box's words.
- Link box: the path is not `Err(_)` in `launch_installed`; the exit reaches a link as `Ok(Some("error"))`.

## Plan check addition 2: does a reloaded renderer restore its running games before `unlock`?

No. `libraryStatus` starts empty and is not persisted (`libraryState.ts`), and the sleep subscriber fires as soon as it is
registered, so a reloaded page's first call is `unlock`. Games re-adopted at GameLib's start are announced again after
`frontendReady`; I found no re-announce for games launched in this session.

So, after a reload, the only hold for funnel games is the funnel's one slot. With two games running, ending the first one
(the slot's owner) can let the display sleep while the second runs. A Steam game, which only the renderer holds, has no
hold after a reload until its next status change. Both were true before this change, which was not widened.

## Deviations

- Commits are attributed to Claude Sonnet 5.6, the model that did the work, not to the Opus 5.6 line in the dispatch.
- A fourth commit holds formatting and one `unwrap_or_default` lint in tasks 1 and 2, found by task 3's checks.
- To make tests fail on assertions and not on compile errors, the new types went in first as stubs without the behavior.
  Some added tests are guards that passed before the fix (the Steam uninstall registrant, the `launch_native` status, the
  failed bridge read, three of the registry cases).
- `uninstall_native`'s fake `route_steam` reads `held()`, not `drain()`, so the route does not cancel the test's token.
- `graphify update .` was not run: this worktree has no `graphify-out`.

No file outside `files_modified` changed.

## Live checks for the operator

None of them blocks the merge. Start the app with `pnpm tauri:dev` after a restart. A box that asks to quit closes GameLib
when it is answered Yes.

macOS:

1. Move a large game to another folder and press Cmd+Q while it runs. One box says that a game is being moved. No: the move
   goes on. Press Cmd+Q again, Yes: GameLib closes, no "move failed" message flashes before it exits, and `gamelib.log` has
   `exit finished in … ms` below 5000. Start GameLib and move the same game again: it finishes.
2. Uninstall a large game and quit while the page says Uninstalling. The box says that a game is being uninstalled. Repeat
   with a Steam game and "Delete Steam games directly in GameLib" on.
3. Uninstall a Steam game with that setting off, confirm in Steam's own box, then quit GameLib: no box, Steam goes on.
4. Start a GOG game from a `gamelib://launch` link, quit GameLib while it runs, Yes: no "couldn't start" box flashes.
5. Start a bridged Steam game and a download, then quit: one box names the download and the game that runs through the Steam
   bridge.
6. `pmset -g assertions | grep -i gamelib` shows one `PreventUserIdleDisplaySleep` while a game runs. Start a second game
   and stop the first: still one. Stop the second: none.

Windows:

1. Checks 1, 2 (with the Steam client closed) and 4 from above; quit from the tray and with the window's close button.
   Check 1 includes: no "move failed" message flashes after the Yes.
2. In an elevated prompt, `powercfg /requests` lists GameLib under DISPLAY while a game runs and not after it has ended.

Linux:

1. Checks 1 and 4 from above. Check 1 includes: no "move failed" message flashes after the Yes.
2. `systemd-inhibit --list` shows one GameLib entry "a game is running" with one game, still one after the first of two games
   has ended, and none after the second.

## Noted, not changed

- A quit does not ask about a Wine download, a Winetricks run, an import or a repair. An update does.
- A move that a quit cut short is not offered again at the next start; moving the same game again goes on from what is there,
  except after the plain `mv` fallback.
- The launch funnel has one sleep slot for all its games. The renderer's own hold covers a second game, except after a
  reload (see above).

## Self-Check: PASSED

The four commits above are ancestors of HEAD and the modified files are in them.
