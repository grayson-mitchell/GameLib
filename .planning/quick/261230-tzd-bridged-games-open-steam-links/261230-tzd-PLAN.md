---
phase: quick-261230-tzd
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steambridge/src/head/steam_links.rs
  - src-tauri/crates/gamelib-steambridge/src/head/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/ports.rs
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
  - src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs
autonomous: true
requirements: [QUICK-261230-tzd]

must_haves:
  truths:
    - "A bridge launch registers the steam URL protocol in the game's bottle when the bottle has no handler"
    - "A bottle that has a steam handler is left alone and costs no wine session"
    - "A failed or wedged write never stops or indefinitely delays the launch"
---

<objective>
Todo 2026-12-30-bridged-games-cannot-open-steam-links. Measured before the change, in two throwaway bottles (CrossOver
and Wine-Staging 11.20): `start steam://openurl/...` fails with no handler, and reaches Mac Steam once
`HKLM\Software\Classes\steam` names `winebrowser.exe`, as the bottle's own `http` and `https` keys do.
</objective>

<tasks>
<task type="auto">
  <name>Task 1: Register the protocol at the launch hook</name>
  <files>the files above</files>
  <action>After the DLL overrides in `fire`: read the bottle's `system.reg`; with no open command under
  `Software\Classes\steam`, run two bounded `reg add`s, the open command last so a cut-short pair is retried.</action>
  <verify>cargo test -p gamelib-steambridge; cargo fmt --check; clippy; npx prettier --check on the todo (the plan and
  summary are checked with --file-info first)</verify>
  <done>New tests pass, every recorded golden replays unchanged</done>
</task>
</tasks>
