---
phase: quick-261230-vqa
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/user_args.rs
  - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/bottled/launch.rs
  - src/frontend/screens/Settings/components/LauncherArgs.tsx
  - public/locales/en/gamelib.json
autonomous: true
requirements: []
must_haves:
  truths:
    - "The user's launch arguments reach a Steam game last, after Steam's own and the known fix's, on every route"
    - "A native Steam launch with arguments opens steam://run/<id>//<encoded>/; with none it opens the same URL as before"
    - "Arguments with an unclosed quote or a lone trailing backslash refuse the Play with a notification"
    - "No log line carries the arguments"
---

# Quick 261230-vqa: per-game launch arguments for Steam games

Todo: `2026-12-30-per-game-launch-arguments-do-nothing-for-steam-games.md`.

Decision (user, 2026-12-30): a launch through the Steam app sends the arguments in the `steam://` link; the field is not hidden.

## Tasks

1. `user_args`: read `launcherArgs` with the lexer every other store uses. Refuse a Play whose arguments do not split.
   Append the words in `start_direct` (Mac, Windows, Linux, Proton), in the bridge head (normal, DRM and without-Steam arms)
   and after `-applaunch <id>` in bottled Steam.
2. The native URL and the adoption gate's relaunch carry them, percent-encoded. That URL is opened in front on macOS, because
   Steam may ask the user to confirm. The log keeps the bare URL and a count.
3. The field's help says so for a Steam game. File a todo for the live check. Close this todo.

## Verify

- `cargo test -p gamelib-steamlaunch -p gamelib-steambridge` and `cargo check` of the shell
- the LauncherArgs jest suite, `pnpm codecheck`, `cargo fmt --check`, `npx prettier --check` on the written TS and JSON
- `.planning/` paths: prettier only where `--file-info` says it is not ignored
