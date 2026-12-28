---
phase: quick-261227-hqf
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
requirements: [QUICK-261227-hqf]
files_modified:
  - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
  - src-tauri/crates/gamelib-gog/tests/credentials_stub.rs
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs
  - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
  - src-tauri/crates/gamelib-gog/src/launch/comet.rs
  - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
  - src-tauri/crates/gamelib-gog/src/auth/user.rs
  - src-tauri/crates/gamelib-gog/tests/golden_auth.rs
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/auth/deltas.json
  - src-tauri/crates/gamelib-gog/src/game/mod.rs
  - src-tauri/crates/gamelib-gog/src/game/move_install.rs
  - src-tauri/crates/gamelib-gog/src/game/own_folder.rs
  - src-tauri/crates/gamelib-gog/src/library/mod.rs
  - src-tauri/crates/gamelib-gog/tests/lifecycle_stub.rs
  - src-tauri/crates/gamelib-gog/tests/golden_install.rs
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
  - src-tauri/crates/gamelib-app/src/game.rs
  - src-tauri/crates/gamelib-app/tests/golden_game.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/game/deltas.json
  - src-tauri/src/gog_dispatch.rs
  - src-tauri/src/inprocess_args.rs
  - src-tauri/src/game_native.rs
must_haves:
  truths:
    - "A GOG token is used only until its own end (loginTime + expires_in), however late in its life GameLib fetched it, so presence no longer fails with 401 every second hour"
    - "A token fetched in its last minute costs one gogdl auth, not one per call, until it ends"
    - "No line GameLib writes for Comet (start, abort, failure, per-game log header) holds the GOG user name or user id"
    - "Changing the install path of an installed GOG game is recorded in installed.json and in the library, and survives a restart"
    - "A GOG path change that cannot be recorded is a rejection the page shows as failed, never a success; that includes a write installed.json refused and a folder that is not the game's own"
    - "A folder is recorded for a GOG game only when it exists and is shown to be that game's own folder, so a later uninstall never deletes a folder the user picked by mistake (a parent such as D:\\Games)"
    - "A move whose files moved but whose new path could not be written puts the files back and tells the user it failed"
  artifacts:
    - path: "src-tauri/crates/gamelib-gog/src/auth/credentials.rs"
      provides: "Token lifetime counted from loginTime"
      contains: "loginTime"
    - path: "src-tauri/crates/gamelib-launch/src/runner/redact.rs"
      provides: "SENSITIVE_FLAGS with Comet's two account flags"
      contains: "--username"
    - path: "src-tauri/crates/gamelib-gog/src/game/mod.rs"
      provides: "The gog_change_install_path op"
      contains: "gog_change_install_path"
    - path: "src-tauri/crates/gamelib-gog/src/game/own_folder.rs"
      provides: "The check that a folder is this GOG game's own"
      contains: "gameinfo"
    - path: "src-tauri/crates/gamelib-app/src/game.rs"
      provides: "changeInstallPath answers an op for gog"
      contains: "gog_change_install_path"
  key_links:
    - from: "src-tauri/crates/gamelib-gog/src/launch/comet.rs"
      to: "src-tauri/crates/gamelib-launch/src/runner/redact.rs"
      via: "the shared runner builds every logged command through SENSITIVE_FLAGS"
    - from: "src-tauri/src/game_native.rs"
      to: "src-tauri/src/gog_dispatch.rs"
      via: "run_runner_op sends the op change_install_path_op names to rpc_gog_op"
    - from: "src-tauri/src/gog_dispatch.rs"
      to: "src-tauri/crates/gamelib-gog/src/game/mod.rs"
      via: "generated_decode, max_args and the crate's SLICE.ops"
    - from: "src-tauri/crates/gamelib-gog/src/game/mod.rs"
      to: "src-tauri/crates/gamelib-gog/src/game/move_install.rs"
      via: "record_install_path"
    - from: "src-tauri/crates/gamelib-gog/src/game/mod.rs"
      to: "src-tauri/crates/gamelib-gog/src/game/own_folder.rs"
      via: "the op asks for evidence on the final path before it records; the move flow does not"
    - from: "src-tauri/crates/gamelib-gog/src/game/move_install.rs"
      to: "src-tauri/crates/gamelib-gog/src/library/mod.rs"
      via: "write_installed answers whether installed.json holds the list; false is RecordFailure::NotWritten"
---

# Quick 261227-hqf: GOG token expiry, account in the log, changed install path

<objective>
Fix three GOG todos, one task each, with regression tests.

Purpose: GOG presence, playtime and achievements stop failing for part of every second hour; the GOG account stays out of `gamelib.log`
and the per-game logs; "Set install folder" does what it says for GOG.
Output: Rust changes in `gamelib-gog`, `gamelib-launch`, `gamelib-app` and the shell, and their tests. No text the user reads changes, so
no locale file is touched.

None of the three is fixed today. Causes, confirmed in the code at `ac268dd1d9`:

| Todo                                                               | Cause                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `2026-12-25-gog-token-kept-past-its-expiry-every-second-hour.md`    | `gamelib-gog/src/auth/credentials.rs:165-172` (`put_fenced`) stamps the token with the time of the fetch, and `:138-143` (`fresh_at`) keeps it `expires_in` minus one minute from then. `gogdl auth` renews only a token that has already ended, so it can answer one with seconds left, which GameLib then keeps for another 59 minutes. The answer's `loginTime` (seconds, a float) is never read.                                                             |
| `2026-12-25-gog-user-name-and-id-are-written-to-the-log.md`         | `gamelib-gog/src/launch/comet.rs:247-258` puts `--user-id` and `--username` on Comet's command line, and `SENSITIVE_FLAGS` (`gamelib-launch/src/runner/redact.rs:28`) holds neither. The shared runner prints the command in the start line (`call_runner.rs:1203`), the abort line (`:768`), the failure line (`:783`), the per-game log header (`:1215`) and the result's `full_command`. `gamelib-gog/src/runner.rs` itself logs no command.                    |
| `2026-12-13-gog-change-install-path-has-no-rust-op.md`              | `change_install_path_op` (`gamelib-app/src/game.rs:744-760`) answers an op for `legendary` and `nile` only. For `gog` it is `None`, so `shape_change_install_path` (`:772-814`) logs "changeGameInstallPath is not routed to Rust for GOG" and answers null: nothing is recorded, and the page sees a success. The body exists (`record_install_path`, `gamelib-gog/src/game/move_install.rs:85-137`, used by a move) but no op reaches it.                         |

(Crate paths in this table are under `src-tauri/crates/`.)

How the siblings answer a changed path: Epic through `legendary_change_install_path` (`gamelib-legendary/src/lib.rs:541`,
`library.rs:835`), Amazon through `nile_change_install_path` (`gamelib-nile/src/library/mod.rs:181`, `install_info.rs:274`). Both check
the app name and that the path is absolute, then record it. GOG gets the same.
</objective>

<context>
@.planning/todos/pending/2026-12-25-gog-token-kept-past-its-expiry-every-second-hour.md
@.planning/todos/pending/2026-12-25-gog-user-name-and-id-are-written-to-the-log.md
@.planning/todos/pending/2026-12-13-gog-change-install-path-has-no-rust-op.md

Rules for the whole plan:

- Paths are relative to the checkout root; commands start there. Pass output through the filter shown, not the full log.
- Golden fixtures recorded from the retired TypeScript stay byte for byte. A difference is named in that suite's `deltas.json` and
  expected by a literal in the test. `vectors.json`, the `game` and `auth` case files and every MANIFEST are not edited.
- No new spawn, timer or exit work (Rust shutdown contract). No back-compat code: there are no users yet.
- Never put a real token, GOG name or id in a test, a commit or the SUMMARY. The fixtures' `gamelib-stub-*` values are the ones to use.
- Do not edit the todo files, STATE.md, ROADMAP.md, `src-tauri/src/app_update_native.rs`,
  `src-tauri/crates/gamelib-app/src/app_update.rs` or `.github/workflows/release-tauri.yml`.
- Prettier sees none of these files: they are Rust, or fixtures that `npx prettier --file-info` reports as ignored (measured for the
  four `deltas.json`). `cargo fmt -- --check` is the formatter check here.
- The shell binary embeds `build/`, which git ignores. In a fresh worktree run `pnpm exec vite build` once before the first
  `gamelib-shell` command (Task 3). Do not share a `CARGO_TARGET_DIR` with another worktree.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Count a GOG token's lifetime from its own start</name>
  <files>src-tauri/crates/gamelib-gog/src/auth/credentials.rs, src-tauri/crates/gamelib-gog/tests/credentials_stub.rs</files>
  <read_first>credentials.rs in full (header "TTL" paragraph 4-6, `EXPIRY_SAFETY_MARGIN_MS` 45, `GogCredentials::expires_in` ~84, `fresh_at` 138, `put_fenced` 165, `seed_from_login` ~192-220, unit tests at the end); credentials_stub.rs 1-110 and its `timed_rig`; `scripted_case` in tests/common/mod.rs:312; tests/fixtures/transcripts/auth-refresh/chunks.json for the shape `gogdl auth` prints.</read_first>
  <behavior>
    With L = loginTime in ms, `expires_in` 3600 and E = L + 3 600 000:
    - Fetched 10 minutes into its life: fresh at L + 3 539 999, stale at L + 3 540 000 (one minute before E, not 59 minutes after the fetch).
    - Fetched with 10 s left: fresh now and at E - 1 ms, stale at E, stale five minutes later.
    - Fetched before the last minute, read inside it: stale, so one new `gogdl auth` runs; what that run answers is then kept to E.
    - loginTime in the future of the clock, missing, or not a number: the lifetime counts from the fetch, as today.
    - `expires_in` missing or not a number: never fresh, as today.
    - End to end: several calls in the token's last ten seconds make 1 spawn; a call five minutes later makes the 2nd.
  </behavior>
  <action>
Write the tests first: unit tests beside the existing ones in credentials.rs, and one end-to-end test in credentials_stub.rs built from `scripted_case`, `timed_rig` and a `FixedClock` the test moves with its `set` or `advance` (`gamelib-engine/src/testing.rs:57-80`). See them fail.

Then change the freshness rule. Give `GogCredentials` a `login_time()` reader beside `expires_in()`: the number in the member gogdl writes as `loginTime`, in seconds, `None` unless it is a finite number. In `fresh_at`, the lifetime starts at the smaller of that value in milliseconds and `fetched_at`, or at `fetched_at` when there is no usable value. The end is the start plus `expires_in` in milliseconds. The token is fresh while now is before the end less `EXPIRY_SAFETY_MARGIN_MS`. One exception, which is what stops a spawn per call: when the token was itself fetched at or after that margin point, gogdl had nothing newer to give (it renews only an ended token), so it stays fresh until the end itself. `put_fenced`, the epoch fence, the single flight and `seed_from_login` (a token just exchanged, so its fetch is its start) stay as they are.

The minimum with `fetched_at` is on purpose: a clock set back after the login must not lengthen the lifetime, and it leaves the recorded goldens alone, whose clocks are all earlier than the recorded loginTime. No golden and no auth `deltas.json` entry changes for this task.

Rewrite the header's TTL paragraph to say this rule, why the last minute is special, and the limit that stays: a call made in a token's last seconds can still reach GOG after the end and get one 401, because gogdl cannot renew early; the next call renews.

In credentials_stub.rs, `concurrent_credentials_calls_share_one_stub_gogdl_auth` (line 64) runs the recorded `auth-refresh` transcript (loginTime 1797012057.725317, which is 2026-12-11) on the real clock and expects the third call to come from the cache. With the new rule that token has ended, so run it on a `FixedClock` at 1_797_012_058_000 through `timed_rig`. If another test in the crate fails for the same reason (a real clock with a recorded token), give it the same clock; do not weaken an assertion.
  </action>
  <verify>
    <automated>( cd src-tauri && set -o pipefail && cargo test --locked -p gamelib-gog 2>&1 | grep -E '^test result|FAILED|panicked|^error' ) && ( cd src-tauri && cargo fmt -p gamelib-gog -- --check )</automated>
  </verify>
  <acceptance_criteria>
    - The new unit tests and the end-to-end spawn-count test fail before the change and pass after it.
    - `grep -c loginTime src-tauri/crates/gamelib-gog/src/auth/credentials.rs` [HEAD=0 EXPECT>=1].
    - `git status --porcelain src-tauri/crates/gamelib-gog/tests/fixtures` is empty after this task.
  </acceptance_criteria>
  <done>A token is never answered from the cache after loginTime + expires_in, and a token in its last minute costs at most one gogdl run before its end and one after it.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Keep the GOG user name and id out of the logs</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/redact.rs, src-tauri/crates/gamelib-launch/tests/golden_redaction.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json, src-tauri/crates/gamelib-gog/src/launch/comet.rs, src-tauri/crates/gamelib-gog/tests/launch_stub.rs, src-tauri/crates/gamelib-gog/src/auth/user.rs, src-tauri/crates/gamelib-gog/tests/golden_auth.rs, src-tauri/crates/gamelib-gog/tests/fixtures/golden/auth/deltas.json</files>
  <read_first>redact.rs (module doc, `SENSITIVE_FLAGS` 28, `SENSITIVE_ENV_WORDS` doc, `get_runner_call_without_credentials` 263, in-file test `the_redaction_follows_the_shape_powershell_command_emits`); call_runner.rs 440-460, 760-790, 1170-1225 to see that all five outputs use that one function; golden_redaction.rs header, 63-70, 365-400 and the test `the_redaction_deltas_file_records_the_decisions`; comet.rs in full; launch_stub.rs 114-430 and 704-790; user.rs 195-220; golden_auth.rs 82-110, 1218-1290, 1475-1500.</read_first>
  <behavior>
    - A command with `--user-id X --username Y` (and the `=` form, and the PowerShell form) is logged with `<redacted>` for X and Y; the flags stay readable.
    - A real launch in `launch_stub.rs` with Comet on, game exiting cleanly: once Comet is gone the log has a `Running command` line and an `Abort command` line that name both flags, and none of `gamelib-stub-user`, `gamelib-stub-name`, `gamelib-stub-access`, `gamelib-stub-refresh` is anywhere in it.
    - A line of Comet's own output that holds the user id is written with the id replaced.
    - A sign-in whose stored galaxy id differs still logs the drift warning, with neither id in it.
  </behavior>
  <action>
Tests first. In launch_stub.rs add the end-to-end test above with `world_with(GameCase::CleanExit, true)`: launch, wait for the Comet pid to be gone as `comet_pid_is_gone_when_the_game_exits` does, then read `world.logged()`. On Windows the same test covers the PowerShell form. It must fail at HEAD on the user id and the name.

The fix is one place: add Comet's two account flags to `SENSITIVE_FLAGS` in redact.rs (ten entries, the new two last). That covers the start, abort and failure lines, the per-game header and the result's `full_command` at once, for the plain and the PowerShell form; do not add a second redaction in gamelib-gog. No other runner passes these two flags. Correct every comment that counts eight flags (redact.rs module doc and the `SENSITIVE_ENV_WORDS` doc) and the header of comet.rs (13-16), which says what is redacted. The in-file PowerShell test zips the flags with its `secrets` list and then uses later indices: add two secrets after the first eight and shift the later indices.

golden_redaction.rs (~376) wants a recorded plain and PowerShell vector for every production flag. The recording cannot have them (no recorded vector holds either new flag), so loop over a test-side literal of the eight recorded flags and assert that the production list is exactly those eight followed by the two new ones. Add the delta key `comet-account-flags-redacted` to the redaction `deltas.json`, its reason starting `quick 261227-hqf:`, to the sorted key list in `the_redaction_deltas_file_records_the_decisions`, and a small test that the reason is there and that no recorded vector holds either flag. `vectors.json`, its MANIFEST and the floor of 88 do not change.

Comet's own output. Comet 0.2.0 prints a request error with its URL, and that URL has the user id in its path (`gameplay.gog.com/clients/…/users/<id>/…`). In comet.rs `start()` (~238-244) add the user id to the secrets the `CometSink` replaces, next to the two tokens, skipping an empty value; cover it with a unit test on the sink. Do not add the user name there: Comet never prints it, and replacing a short name inside every line would damage the log. Say that in one comment line.

The same data leaks in one more line: user.rs:210 ends the drift warning with the previous and the new id. End the sentence before them and drop both format arguments. The recorded case `login--darwin--galaxy-id-drift` holds the old text, so add the delta `gog-galaxy-id-drift-names-no-id` to `DELTAS` in golden_auth.rs and to the auth `deltas.json` (reason starting `quick 261227-hqf:`, longer than 40 characters, as that suite requires); in the log comparison cut the recorded ids tail for that case only, and add a test that names exactly the cases whose recorded logs hold such a tail. Do not edit the recorded case.
  </action>
  <verify>
    <automated>( cd src-tauri && set -o pipefail && cargo test --locked -p gamelib-launch -p gamelib-gog 2>&1 | grep -E '^test result|FAILED|panicked|^error' ) && ( cd src-tauri && cargo fmt -p gamelib-launch -p gamelib-gog -- --check )</automated>
  </verify>
  <acceptance_criteria>
    - The launch_stub test fails before the change and passes after it.
    - `grep -c '"--username"' src-tauri/crates/gamelib-launch/src/runner/redact.rs` [HEAD=0 EXPECT>=1], and the same for `"--user-id"` [HEAD=0 EXPECT>=1].
    - `git status --porcelain` shows only the two `deltas.json` under `tests/fixtures/golden`, no recorded case, no `vectors.json`, no MANIFEST.
  </acceptance_criteria>
  <done>No line of the general log or a per-game log that GameLib or Comet writes for a GOG launch or sign-in holds the account's user id, and no command line holds the user name.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Record a changed GOG install path</name>
  <precondition>`build/renderer` exists in this checkout (otherwise run `pnpm exec vite build` once): the shell binary embeds it.</precondition>
  <files>src-tauri/crates/gamelib-gog/src/game/mod.rs, src-tauri/crates/gamelib-gog/src/game/move_install.rs, src-tauri/crates/gamelib-gog/src/game/own_folder.rs, src-tauri/crates/gamelib-gog/src/library/mod.rs, src-tauri/crates/gamelib-gog/tests/lifecycle_stub.rs, src-tauri/crates/gamelib-gog/tests/golden_install.rs, src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json, src-tauri/crates/gamelib-app/src/game.rs, src-tauri/crates/gamelib-app/tests/golden_game.rs, src-tauri/crates/gamelib-app/tests/fixtures/golden/game/deltas.json, src-tauri/src/gog_dispatch.rs, src-tauri/src/inprocess_args.rs, src-tauri/src/game_native.rs</files>
  <read_first>move_install.rs 1-140 (`RecordFailure`, `record_install_path`), 236-244 and `undo_move` 298-355; gamelib-gog library/mod.rs 248-316 (`write_failed`, `write_installed`); golden_install.rs 2389-2585 (`RaceMover` and the undo test); library/offline_installer.rs 21-68 (`product_id_of`, where the marker files lie) and library/info_file.rs 24-60; gamelib-safety safe_path.rs 200-232 (`fold_key`, `is_fs_root`); uninstall.rs 83-86 (`folds_case`); gamelib-gog game/mod.rs (`SLICE`, the route, how the import op decodes and names its errors) and import.rs 95-125 (abort claim, `lexical_check`); lifecycle_stub.rs `world()`, `seed_record`, `seed_library`, `dispatch`, `Lines` and 797-850; gamelib-app game.rs 736-814 and tests ~1373-1430; golden_game.rs 643-712; inprocess_args.rs 474-498 (`NileChangeInstallPathArgs`); gog_dispatch.rs 60-75, ~747, ~774, ~1088 and `gog_dispatch_every_channel_answers_the_fixed_bad_args_text…`; game_native.rs 88-100, 548-600, 640-660, 2220-2290.</read_first>
  <behavior>
    - `gog_change_install_path` `[appName, newPath]` for an installed game: `installed.json` and the library snapshot hold the new path, the snapshot's `rev` moves, and the game leaves `missingInstallFolders`. Answers null.
    - Mac game, path of the parent folder: completed with the game's folder name, as a move does; a path that already ends with it is kept.
    - Game not in the library: rejects `gog_change_install_path:not-in-library`. In the library but not installed: `gog_change_install_path:not-installed`. Nothing is written in either case.
    - `installed.json` cannot be written: rejects `gog_change_install_path:write-failed`. The store, the library snapshot and its `rev` keep the old path.
    - A move whose files moved but whose path cannot be written: the files go back through the same mover and the op answers `{ status: 'error' }` with "Could not record the new install path (installed.json could not be written); the files are back in the old folder". When they cannot be moved back either, the existing error that names both folders. Never `done`.
    - Relative path, dot segment, NUL, an app name that is not plain, missing, extra or non-string argument: `gog_change_install_path:bad-args`.
    - The same game is being installed, moved or updated: `gog_change_install_path:already-running`, nothing written.
    - A library entry without a folder name (it is filled only when the install info was read) is still recorded when the folder carries the game's marker.
    - The folder has to be the game's own, or the op rejects `gog_change_install_path:not-the-game-folder` and writes nothing:
      - a parent that holds the game's folder and another file is refused, also when that parent bears the game's folder name;
      - a moved folder that still has GOG's folder name is accepted without a marker, in any case on Windows and macOS, in the exact case on Linux;
      - a renamed folder that carries the game's marker is accepted;
      - a folder that carries only another GOG game's marker is refused, whatever its name;
      - a path that does not exist, is a file or is a filesystem root is refused.
    - No log line of the op holds the path.
    - Through `changeInstallPath` for a GOG game: exactly one op call, one `Finished changing the install path of a Gog game.`-style line (as `prefix_of` names it), and a rejection reaches the renderer as one.
  </behavior>
  <action>
Tests first: the crate behaviour through `dispatch("gog_change_install_path", …)` in lifecycle_stub.rs, then the route in gamelib-app and the shell. Every path the op is to accept is a real folder made under `world.home.root()`, with a file in it, the refused-write test's included (that one must reach the write). The world is a Mac with a Mac build, whose path is always completed; for the Windows and Linux shapes seed the record and the library entry with platform `windows` (no completion). The existing tests that call `record_install_path` directly keep their paths, which need not exist: that function does not look at the disk.

gamelib-gog. In game/mod.rs add `gog_change_install_path` to `SLICE.ops` in sorted place (before `gog_force_uninstall`), not to the ops that need the runner host, and a route arm. Decode the two strings strictly; refuse with the bad-args text unless the app name is plain (`is_plain_app_name`) and `gamelib_safety::safe_path::lexical_check` accepts the path, as import.rs does. Hold `claim_abort_id` for the app for the length of the call, so a path is never recorded under a running install, move, update or import; no claim means the already-running error. Then, in this order: work out the final path (below), check that it is the game's own folder, and call `record_install_path` with it. Map its three `RecordFailure`s to the three error texts above; a game that is not in the library or not installed is answered before the folder is looked at. Errors are fixed texts and never hold the path. Update the module docs that list the slice's ops.

The final path. Split the lookup and the Mac completion out of `record_install_path` into one function both use. Completing a completed path changes nothing, so the op can hand the final path on.

The game's own folder (new file game/own_folder.rs). `gog_uninstall` deletes the recorded folder as a whole, so the op records only a folder it has evidence for. The check belongs to the op alone: `record_install_path`, and with it the move, does not call it. It takes the final path, the app name, the library's `folder_name` and `folds_case(ctx)`, touches only the disk, and runs in `spawn_blocking` as the kept-saves plan does. It answers yes only for an existing directory that is not a filesystem root and that passes one of two tests:

1. The marker. The folder holds this game's GOG file in one of the places the pinned gogdl (v1.3.0, `gogdl/imports.py`) looks when it imports: `goggame-<appName>.info` in the folder itself (Windows build), in `Contents/Resources` (Mac build) or in `game` (Linux build); or a `gameinfo` file in the folder (Linux installer build) whose fifth line is the app name. A `gameinfo` without a fifth line names no game, neither this one nor another. Read it up to a fixed small size. The name of the folder does not matter then.
2. The name. No marker of this game and none of another one is there, the last segment equals the library's `folder_name` (compared with `fold_key`, so case and Unicode form do not count on Windows and macOS and do count on Linux), and the folder is not a parent of the game: none of its direct subfolders bears that same name or holds any GOG marker of its own. A folder that cannot be listed is a no. This test is for builds that carry no marker, for example a Linux build with an old, short `gameinfo`.

The recorded path is on purpose no evidence. Its last segment can be that of a shared folder (`D:\Games` recorded, `E:\Games` picked), and a root has none. Nothing real is lost: a recorded folder has another name than the library's only through an import, which `import.rs` accepts only when gogdl reads this game's id from the folder, or through this op, which then wanted the marker. Either way the folder carries the marker; an install uses the library's name and a move keeps the name the folder has. For a Mac build the completed path always ends with the game's name, so there the test comes down to that folder being where the user pointed. A Mac path completed from the recorded path, because the library has no name, needs the marker.

When the answer is no, the op logs one fixed warning that says the chosen folder is not the game's own and the install path was not changed (no path, no title) and rejects with `gog_change_install_path:not-the-game-folder`. Unit-test the function in own_folder.rs over temporary folders for each place of the marker, another game's marker, the name in both case modes, the two kinds of parent, a missing path, a file and a root; test the parent, the same name and the renamed folder with a marker again through the op.

move_install.rs. `record_install_path` today refuses a game whose library entry has no `folder_name`, which a hand-moved game can hit after a library refresh (`gamesdb.rs:419` starts it empty). The name is only needed to complete a Mac path. So: `NoGameData` only for a game the library does not hold; when the name is empty and the game is a Mac one, use the last segment of the recorded `install_path`; when that is empty too, keep the path as given. The existing move behaviour and its tests stay.

A refused write. `write_installed` (library/mod.rs:307-316) logs one warning and returns nothing when the store cannot be opened or its `set` fails, so today the caller goes on as if the path were saved. Have it answer a bool: whether `installed.json` holds the list. Emit its `StoreSet` event only then (only the golden recorders listen to it). Its other callers ignore the answer and keep their behaviour; do not mark it must-use and do not change them here. In `record_install_path`, false returns a third failure, `RecordFailure::NotWritten`, whose text is "installed.json could not be written", without calling `refresh_installed`: the store rolls its memory back when a write fails (`gamelib-store/src/host.rs:359-361`), so the library still holds the old path.

What a move answers then, decided here: the same as for the two failures it already handles. `move_claimed` (move_install.rs:240-244) sends every `RecordFailure` to `undo_move`, so the files go back to where the record points and the answer is an error, which the shell shows as the "Error Moving Game" dialog and the failed-move notification (`gamelib-app/src/move_game.rs:168-175`). No new branch is needed there. Name the third reason in the module header (18-20) and in the install `deltas.json` reason of `gog-move-undoes-when-the-record-fails`, and pin it with a test.

Tests for the refused write, on every OS and without permissions: let the store open first (the seed or one read does), then replace `installed.json` on disk with a folder of that name that holds a file. The new install folder is a real one that passes the check, so that only the write can fail. The store still answers from memory and every write fails, both the rename and the write in place. In lifecycle_stub.rs do that before the op, and assert the error text, the old path in the store and the snapshot, the unmoved `rev`, the one "could not be saved" warning and no path in any line. In golden_install.rs let `RaceMover` take what it does as the forward copy ends (today the force-uninstall) so that a second test can swap the file for the folder there; assert the answer above, the copy forward and back, and no folder in a log line.

gamelib-app. `change_install_path_op` answers `gog` with the new op and `[app_name, path]`. Drop the GOG arm (and its warning) from the runners that have no op in `shape_change_install_path`, and correct the doc above `change_install_path_op`. Update the tests `the_install_path_moves_through_epic_and_amazon_only` (rename it) and `a_runner_that_changes_nothing_says_so_and_writes_no_finished_line` (now sideload and steam). In golden_game.rs `replay_change_install_path`, the recorded case `gog-not-routed` has no call, the warning and the old finished line: expect one call of the new op and the one new finished line, and assert that the recording's other line is exactly that warning. The recorded file, the counts and the MANIFEST stay; rewrite only the reason of `changeInstallPath/gog-not-routed` in the game `deltas.json` to say that quick 261227-hqf gave GOG its op.

Shell. Add `GogChangeInstallPathArgs` to inprocess_args.rs on the model of the nile one, with the new op's bad-args text. In gog_dispatch.rs import it, add the `generated_decode` arm and `max_args` 2, and add the channel to the bad-args coverage test (its list must equal the crate's ops) with cases for a missing, a non-string and an extra argument; add it to the list of ops that need no host if that list names each op. `run_runner_op` in game_native.rs already sends `gog` to `rpc_gog_op`, so only the docs at 94, 552-553 and 573 and two tests change: `every_change_install_path_golden_makes_the_recorded_call_through_the_flow` (gog now makes one call although the recording has none) and `epic_and_amazon_record_the_path_once_and_the_others_call_nothing` (rename; gog joins the recording runners).

Do not touch the renderer or a locale file. What the user sees on any rejection, the new one included, is there today: `useInstallLocationActions.ts:98-112` awaits the call, the Location row on the Install tab turns to "Couldn't set the install folder. Details are in the log." with a Retry button that opens the folder picker again (`LocationRow.tsx:54-68`), and the shown path stays the old one. `rowAction.ts` writes the rejection's text to `gamelib.log`, so the log names the reason beside the op's warning.
  </action>
  <verify>
    <automated>( cd src-tauri && set -o pipefail && cargo test --locked -p gamelib-gog -p gamelib-app 2>&1 | grep -E '^test result|FAILED|panicked|^error' ) && ( cd src-tauri && set -o pipefail && cargo test --locked --bin gamelib-shell -- game_native gog_dispatch inprocess_args 2>&1 | grep -E '^test result|FAILED|panicked|^error' ) && ( cd src-tauri && cargo fmt --all -- --check )</automated>
  </verify>
  <acceptance_criteria>
    - `grep -c gog_change_install_path` in each of `src-tauri/crates/gamelib-gog/src/game/mod.rs`, `src-tauri/crates/gamelib-app/src/game.rs` and `src-tauri/src/gog_dispatch.rs` [HEAD=0 EXPECT>=1].
    - The shell run reports more than 0 tests passed (a filter that matches nothing also exits 0).
    - The test that picks a parent folder fails when the op skips the check of own_folder.rs, and after the refusal `installed.json` is byte for byte what it was.
    - `record_install_path` and `move_claimed` do not call the check.
    - The refused-write test of the op and the one of the move fail when `record_install_path` ignores the answer of `write_installed`.
    - The only fixtures changed are the two `deltas.json` in `files_modified` for this task (game and install).
  </acceptance_criteria>
  <done>Set install folder on a GOG game records the path of the game's own folder and of no other, and every case that cannot be recorded, a refused write included, is a rejection. A move that cannot record its new path puts the files back and says it failed.</done>
</task>

</tasks>

<threat_model>

ASVS level 1; block on high.

## Trust boundaries

| Boundary                         | Description                                                                                                 |
| -------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| GameLib to its log files         | Users send `gamelib.log` with bug reports, so whatever is in it leaves the machine                          |
| renderer to the shell (IPC)      | `changeInstallPath` carries an app name and a path the shell must not trust                                 |
| gogdl and Comet output to GameLib | Token times are read from gogdl's answer; Comet's lines are copied to the log                               |

## STRIDE threat register

| Threat ID          | Category               | Component                               | Severity | Disposition | Mitigation Plan                                                                                                                                                                                    |
| ------------------ | ---------------------- | --------------------------------------- | -------- | ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| T-261227-hqf-01    | Information disclosure | Comet's command line in the logs        | high     | mitigate    | Task 2: both account flags in `SENSITIVE_FLAGS`, which every logged form of a command passes through; end-to-end test over start and abort                                                          |
| T-261227-hqf-02    | Information disclosure | Comet's own lines; the drift warning    | medium   | mitigate    | Task 2: the user id is a `CometSink` secret; the drift line names no id                                                                                                                              |
| T-261227-hqf-03    | Information disclosure | Token handling in credentials.rs        | high     | mitigate    | Task 1 reads only two numbers; it adds no log line, and `GogCredentials` stays `<redacted>` in `Debug`                                                                                              |
| T-261227-hqf-04    | Denial of service      | A `gogdl auth` per call near the expiry | medium   | mitigate    | Task 1: a token fetched inside its last minute is kept to its end; the spawn-count test pins it                                                                                                    |
| T-261227-hqf-05    | Tampering              | `gog_change_install_path` arguments     | high     | mitigate    | Task 3: strict decode in the shell and the crate, plain app name, `lexical_check` (absolute, no dot segment, no NUL). `lexical_check` alone accepts a filesystem root or the home folder; the op then refuses them for want of evidence (T-261227-hqf-08), and the uninstall's own guard stands behind that. `gog_uninstall` checks the recorded path before the uninstaller runs or anything is deleted (`gamelib-gog/src/game/uninstall.rs:409-413`) and again at the delete (`:468-472`). `check_protected` (`gamelib-safety/src/remove.rs:71-89`) refuses a filesystem, drive or share root and any folder that is, or holds, a protected root; `check_known` (`:138-160`) refuses one that is, holds or lies in another known install. The roots are the shell's (`src-tauri/src/uninstall_native.rs:373-380`, sent at `:513-519`: home, GameLib's folders, the default install folder, the shared prefix, the user folders) plus the crate's own floor (`uninstall.rs:88-103`: home, Desktop, Documents, Downloads, Applications), so the list is never empty. Pinned by `protected_root_equal_to_the_target_is_refused`, `protected_root_inside_the_target_is_refused` and `a_filesystem_root_is_always_protected` (`gamelib-safety/tests/adversarial.rs:502-547`). A move deletes its old folder through the same guard (`move_install.rs:191-197`) |
| T-261227-hqf-06    | Tampering              | A path recorded under a running install | medium   | mitigate    | Task 3: the app's abort claim is held for the call                                                                                                                                                 |
| T-261227-hqf-07    | Information disclosure | The user's path in the log or an error  | low      | mitigate    | Task 3: fixed error texts, no path in a log line, tested                                                                                                                                            |
| T-261227-hqf-08    | Tampering              | A folder that is not the game's is chosen | high     | mitigate    | The uninstall deletes the recorded folder as a whole and its guard does not know an ordinary parent such as `D:\Games`. Task 3: the op records only an existing folder that carries this game's GOG marker, or that bears GOG's folder name for it, carries no other game's marker and is no parent of a game folder; else `not-the-game-folder` and nothing is written. Left over, low: a folder with no marker at all that bears exactly the game's folder name but holds something else (a hand-made backup), where only the uninstall's confirmation is left; and files a user keeps inside the game's own folder, as with an imported game |
| T-261227-hqf-09    | Repudiation            | A refused write answered as success     | medium   | mitigate    | Task 3: `write_installed` says whether it wrote, `RecordFailure::NotWritten` rejects the op and undoes a move; both tested with a store that cannot be written |

No package is installed, so there is no supply-chain row.
</threat_model>

<verification>
After Task 3, from the checkout root:

1. `( cd src-tauri && set -o pipefail && cargo test --locked -p gamelib-gog -p gamelib-launch -p gamelib-app 2>&1 | grep -E '^test result|FAILED|panicked|^error' )`: every result line is `ok`.
2. The clippy ratchet of CI: `( cd src-tauri && cargo +1.99.1 clippy --workspace --all-targets --message-format=json > "$TMPDIR/hqf-clippy.json" 2>/dev/null; node ../meta/clippyRatchet.cjs "$TMPDIR/hqf-clippy.json" --list | tail -20 )`. No lint count rises. If a count falls, lower its ceiling only for this OS, and say so in the SUMMARY: the other OS leg has to be measured on its own machine.
3. `git diff --stat` against the start of the plan lists only the files in `files_modified` (plus the ratchet file in the case above).
4. No jest file covers these changes and no TypeScript is touched.
</verification>

## Owed live checks

No live run is part of this plan. The operator checks, on a build with these changes:

- **macOS or Windows (one is enough; both showed the 401s):** stay signed in to GOG with GameLib open for more than two hours. `gamelib.log` has no `Failed to set gog presence Request failed with status code 401` blocks. One single line right at an expiry is the known limit, not a failure.
- **macOS, Windows, Linux:** launch and quit a GOG game with Comet on. The `Running command` and `Abort command` lines show `<redacted>` after `--user-id` and `--username`. Do not paste the real values anywhere.
- **Windows, Linux:** move an installed GOG game's folder by hand, then use "Wrong folder?" on the Install tab and pick the game's own folder in its new place. The page shows the new path, it is still there after a restart, and the game launches.
- **Windows, Linux:** do the same but pick the folder above the game's. The Location row says it couldn't set the install folder, the old path stays, and `gamelib.log` has `gog_change_install_path:not-the-game-folder`. Do not uninstall to test this.
- **Linux:** one of the two games is a native Linux build, so that the `gameinfo` marker is seen on a real install.
- **macOS:** the same with a Mac GOG game, picking the folder that contains the game (its `.app`); GameLib adds the folder name itself. Picking a folder that does not contain it is refused.

<success_criteria>
- The three causes in the table are fixed, each with a test that fails at `ac268dd1d9`.
- No recorded golden, vector file or MANIFEST changed; the four `deltas.json` name what differs and why.
- All commands in `<verify>` and `<verification>` pass.
- The SUMMARY repeats the owed live checks and names the limit left in Task 1.
</success_criteria>

<output>
Create `.planning/quick/261227-hqf-gog-fix-three-todos-in-planning-todos-pending-read-each-in-f/261227-hqf-SUMMARY.md` when done
</output>
