---
phase: quick-261223-hqo
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/move_record.rs
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
autonomous: true
requirements: [todo-2026-12-23-move-to-a-different-folder-loses-the-first-attempts-record]

estimate:
  tokens: 90000
  raw_tokens: 90000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "USER DECISION (per destination): a game keeps one in-progress move record per destination folder, not one per game. A move of a game that left files in destination D1, followed by a move of the same game to another folder D2 that also left files, leaves two records, and D1's record still vouches for D1"
    - "A later move of the game into either leftover resumes: the mover runs (rsync or robocopy) instead of answering DESTINATION_OCCUPIED. A finished move removes its own destination's record and never another destination's"
    - "When a finished move takes the game from X to Y, every other record of that game whose source was X is rewritten with Y as its source (the game's files now live at Y), so a later move from Y into that leftover resumes; a record of that game whose destination is X (the folder just left) is removed; records of other games and other runners are left byte for byte"
    - "The CR-01 and T-98.2-40 checks still hold: a move into a recorded leftover from any folder other than the record's source is refused, another game's move into it is refused, a leftover another known install now holds is refused, `mv` refuses any folder that is there, and every existing move test passes unchanged"
    - "No back-compat for the one-per-game file of before (no users yet): a `<runner>-<name>.json` file never vouches for its destination, a finished move of that game deletes it, and a `.json` file that cannot be parsed neither fails a move nor vouches for one"
    - "The record's file name is pinned: `legendary-app-1e2ca8547c4c.json` for runner `legendary`, app `app`, destination `/x/new/app`; the source is not part of the name"
    - "No new spawn, task, timer or log line; the records scan after a finished move reads at most MOVE_RECORDS_SCAN_CAP entries of GameLib's own records folder and ignores every filesystem error"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/move_record.rs"
      provides: "MoveRecord::file() named per (runner, app name, destination) with a 12-hex SHA-256 suffix; MoveRecord::complete() (own record, re-base, folder-just-left, old shape); MOVE_RECORDS_SCAN_CAP; unit tests; module doc stating the per-destination rule"
      contains: "pub fn complete(&self)"
    - path: "src-tauri/crates/gamelib-launch/src/move_install.rs"
      provides: "the three finished-move points call arrival.record.complete(); module doc updated; mover tests for a second move elsewhere, the old shape, and a resume after the install moved"
      contains: "arrival.record.complete();"
    - path: "src-tauri/crates/gamelib-launch/tests/move_install_real.rs"
      provides: "a real-filesystem test through move_on_windows and the fake robocopy over two destinations"
  key_links:
    - from: "src-tauri/crates/gamelib-launch/src/move_install.rs"
      to: "src-tauri/crates/gamelib-launch/src/move_record.rs"
      via: "Arrival.record.complete() at the finished-move points of move_on_unix (mv and rsync arms) and move_on_windows; forget_if_nothing_arrived keeps calling clear()"
    - from: "src-tauri/crates/gamelib-launch/src/move_install.rs"
      to: "src-tauri/crates/gamelib-launch/src/move_record.rs"
      via: "Arrival::may_merge -> MoveRecord::matches(), which reads only the file named for this destination"
---

<objective>
Keep one in-progress move record per destination, so a second move of a game to a different folder no longer
replaces the record of the first attempt. A later move into either leftover resumes.

**USER DECISION, flag it in the summary:** one record per DESTINATION, not one per game. The other option in the todo
(refuse the second move until the first is finished or cleared) was not chosen and must not be built.

Purpose: 98.2 review follow-up (`.planning/todos/pending/2026-12-23-move-to-a-different-folder-loses-the-first-attempts-record.md`).
Today `<app folder>/moves-in-progress/<runner>-<name>.json` holds one record per game, and a move of the same game
somewhere else overwrites it. What the first attempt left in its destination is then untracked: a later move into
it is refused as occupied until the user deletes it by hand. On unix this costs more than a stray folder. An
interrupted `rsync --remove-source-files` splits the install between the source and the leftover, and only a
recorded leftover can be merged back. Per-destination records keep that merge possible.

Output: per-destination record files and the finished-move settling rule in `move_record.rs`; the movers call it in
`move_install.rs`; tests in both files and in `tests/move_install_real.rs`. Two tasks, tests first in each.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-23-move-to-a-different-folder-loses-the-first-attempts-record.md

Every path in this plan is repo-root-relative. Run every command from the repository root. The one path outside the
repo is the cargo target directory, `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target`, a fresh
target that keeps test builds fast; do not use `src-tauri/target`.

Off-limits, because other sessions hold uncommitted work there: `src-tauri/crates/gamelib-depot/`,
`src-tauri/crates/gamelib-steamlaunch/`, `src-tauri/crates/gamelib-downloads/`, `src-tauri/src/gog_dispatch.rs`,
`src-tauri/src/downloads_host.rs`, every frontend file and locale, and every `.planning/` file outside
`.planning/quick/261223-hqo-keep-one-in-progress-move-record-per-des/`. Stage files by explicit path only, never
`git add -A` or `git commit -a`. Do not move the todo file; the orchestrator does that. `src-tauri/src/move_native.rs`
needs no change: the records live entirely in `gamelib-launch`, and the shell's per-game in-flight claim
(`src-tauri/src/game_in_flight.rs`, quick 261223-gus) already ensures that only one move of a game runs at a time, so
the records scan below never races a second move of the same game.

Verified on main at 739e07cd27:

- `src-tauri/crates/gamelib-launch/src/move_record.rs` (78 lines, no tests). `MOVE_RECORDS_DIR = "moves-in-progress"`
  (line 15). `MoveRecord<'a> { app_folder, runner, app_name, from, to }` (18-26), all `&str` except `app_folder:
  &Path`. `file()` (30-42) is `<app folder>/moves-in-progress/<runner>-<safe name>.json`, where the safe name keeps
  `[A-Za-z0-9._-]` and turns every other character into `_`. `value()` (44-46) is
  `{"runner","appName","from","to"}`. `matches()` (49-54) reads `file()` and compares the whole value, so the source
  is part of the match. `write()` (57-70) writes a temp file (`with_extension("tmp<pid>-<n>")`, so not `.json`), then
  renames it into place. `clear()` (74-77) removes `file()` and then the folder if it is empty. The module doc (1-7)
  describes the one-per-game shape.
- `src-tauri/crates/gamelib-launch/src/move_install.rs` (2662 lines). The module doc on the record is at 41-46.
  `Arrival` (685-741): `new` builds the record with `to: destination` (the target-platform text the mover answers;
  win32 text from `move_on_windows` even on a POSIX host), `may_merge` (708-716) is `putting_back || (record.matches()
  && !holds_another_install(..))`, `refuse_occupied` (719-724), `record_start` (727-732), and
  `forget_if_nothing_arrived` (736-740, which calls `clear()` only when nothing is at the destination). The finished-move
  points that call `.clear()` on `arrival.record` are at 867 (the `mv` arm of `move_on_unix`), 977 (the rsync arm) and
  1100 (`move_on_windows`). Tests: `guard()` 1575 (no protected roots, empty known installs), `block_on` 1606,
  `Folders` 2264-2307 (`root` tempdir, `old` = `<root>/old/app` holding `a.bin`, `base` = `<root>/new`, `input()`
  with runner `legendary` and app `app`, `destination()` = `<base>/app`, `records()` counts the entries of the records
  folder, 0 when it is missing), `rsync_found()` 2309, `occupied_error()` 2314, `Arriving` 2385-2429 (its `spawn`
  stores `records() == 1` into `recorded_first`, then writes `a.bin` into `folders.destination()`). Record tests that
  must keep passing unchanged: `mv_refuses_a_folder_that_is_there_even_an_empty_or_recorded_one` (2354),
  `the_record_is_written_before_the_first_file_and_cleared_only_when_the_move_completes` (2432),
  `a_move_that_failed_with_nothing_at_the_destination_leaves_no_record` (2459),
  `putting_the_files_back_goes_into_the_old_folder` (2480), `a_move_that_cannot_be_recorded_runs_nothing` (2495),
  `another_install_in_the_source_runs_nothing` (2600) and `a_recorded_destination_another_game_now_holds_is_refused`
  (2637).
- `src-tauri/crates/gamelib-launch/tests/move_install_real.rs`. `build_tree` (93) makes `<rig root>/Games/Oracle`
  (`Game.sh`, `data/pak0.bin`, `data/nested/deep.txt`, an `outside-link` symlink), `new_base` = `<rig root>/Moved`, and
  `app_folder` = `<rig root>/App`. `guard()` (115) protects the rig root. `input()` (125) uses runner `legendary`, app
  `oracle`. `FakeRobocopyMover::new(&rig)` is a good run and `FakeRobocopyMover::exiting(&rig, 8)` fails after its
  copy, leaving the destination occupied. `windows_move_with` (630) always targets `tree.new_base`.
  `an_interrupted_move_is_taken_up_again_only_by_its_own_record` (892) and
  `a_recorded_rsync_move_completes_into_what_it_left` (958) are the CR-01 record tests here, and must keep passing
  unchanged. A Windows-mover record holds win32 text: `destination.to_str().unwrap().replace('/', "\\")`.
- `sha2 = "0.10"` is already a dependency of `gamelib-launch`. `crate::game::capture::launch_file_stem` (capture.rs
  56-69) is the pattern to follow: the first 6 bytes of `Sha256::digest`, written as 12 lowercase hex characters with
  `write!(hash, "{byte:02x}")`.
- Baselines at 739e07cd27: `cargo test -p gamelib-launch --lib -- move_install:: move_record::` ran 29, all ok;
  `--test move_install_real` ran 18, all ok; `cargo test -p gamelib-legendary --test golden_move` ran 18, all ok;
  `cargo clippy -p gamelib-launch --all-targets -- -D warnings` printed no error or warning (about 3 minutes on this
  target). rustfmt is clean on all three files.

**The rules this plan builds, all per the user's per-destination decision:**

1. Identity. A record's file is `moves-in-progress/<runner>-<safe app name>-<hash>.json`. `<hash>` is the first 6
   bytes of SHA-256 over the unsanitized app name, one NUL byte, then the destination text exactly as recorded (`to`),
   as 12 lowercase hex characters. The source is not in the name, so re-basing a record (rule 3) keeps its file. The
   content stays `{runner, appName, from, to}`, and `matches()` still compares all four, so the source check of CR-01
   stands. Pins, computed with `printf 'app\0/x/new/app' | shasum -a 256 | cut -c1-12`: runner `legendary`, app
   `app`, destination `/x/new/app` is `legendary-app-1e2ca8547c4c.json`; destination `/x/other/app` is
   `legendary-app-75bf777116ad.json`. The hash must stay stable, because a change would orphan every record across an
   upgrade.
2. Start and failure do not change. A move writes the record for its own destination before the first file moves. A
   failed move with nothing at its destination clears that destination's record only.
3. A finished move from X to Y runs `complete()`. It removes its own record. It then reads the game's other records
   in the folder: one whose destination is X is removed, because X is the folder the game just left and no unfinished
   move into it remains to take up. One whose source is X is rewritten with Y as its source, because the leftover still
   holds this game's files and the game now lives at Y. Everything else is left as it is. Last, it removes the folder if
   that leaves it empty. This keeps "a later move into either leftover resumes" true after the install path changes,
   and keeps "a move from another folder is refused" true for every folder except the game's current one. The undo of
   a move (`putting_back`) goes through the same rule and lands consistent: the forward move re-bases onto Y, then the
   put-back re-bases onto X.
4. Old shape. There is no back-compat, per the no-users-yet rule: the one-per-game file is not migrated. A
   `<runner>-<name>.json` file is never read by `matches()`, because its name lacks the hash, so it never vouches. When
   `complete()` finds a `.json` file that names this game (same runner and app name) but is not at the name its own
   runner, app name and destination compute, it deletes it. That covers the old shape and a record with no `to`. A
   file that does not parse, or that names another game, is left alone. No failure in this scan fails the move.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: One record per destination, end to end through both movers (tracer)</name>
  <files>src-tauri/crates/gamelib-launch/src/move_record.rs, src-tauri/crates/gamelib-launch/src/move_install.rs, src-tauri/crates/gamelib-launch/tests/move_install_real.rs</files>
  <behavior>
    - move_record.rs, new `#[cfg(test)] mod tests` (tempfile is already a dev-dependency),
      `the_record_file_is_one_per_destination_and_its_name_is_pinned`: with app folder `/af`, runner `legendary`, app
      `app`, source `/x/old/app`, the file name for destination `/x/new/app` is exactly `legendary-app-1e2ca8547c4c.json`
      and for `/x/other/app` exactly `legendary-app-75bf777116ad.json`, both with parent
      `Path::new("/af").join("moves-in-progress")`; another source
      gives the same file; runner `gog` gives a name starting `gog-app-`. RED at HEAD: the name is `legendary-app.json`.
    - move_install.rs tests, `a_second_move_to_another_folder_keeps_the_first_attempts_record`: create
      `<root>/other`. Move to `base` with an `Arriving` rsync that exits 23: Error, records() == 1. Move the same game
      (same `old`) to `other` the same way: Error, records() == 2 (RED at HEAD: 1), and both
      `MoveRecord { from: old, to: <base>/app }` and `MoveRecord { from: old, to: <other>/app }` answer `matches()`.
      Move to `base` again with an `Arriving` rsync that exits 0: the mover runs rsync and the answer is `Done` (RED at
      HEAD: DESTINATION_OCCUPIED). Afterwards `<base>/app`'s record file is gone, `<other>/app`'s record file still
      exists, and records() == 1. Build each `MoveRecord`'s `to` with `destination_of(false, <base>, &folders.old)`, the
      module-private helper the tests reach through `super::`, because that is the text the unix mover records.
    - move_install.rs tests, `the_one_per_game_record_of_before_never_vouches`: make `<base>/app` hold a file, then
      write by hand `<root>/moves-in-progress/legendary-app.json` with the JSON value `{"runner":"legendary",
      "appName":"app","from":<old>,"to":<base>/app}`. `move_on_unix` with a `ScriptedMover` probing `rsync_found()`
      answers `occupied_error()` and `mover.calls()` is empty. RED at HEAD: that file is the record HEAD reads, so the
      move goes ahead.
    - move_install_real.rs, `a_second_interrupted_move_elsewhere_keeps_both_leftovers`: create `<rig root>/Other`.
      Run `move_on_windows` with `FakeRobocopyMover::exiting(&rig, 8)` into `tree.new_base`: Error. Run it again with
      `exiting(&rig, 8)` and `new_install_path` = `<rig root>/Other`: Error. Both records (win32 `to` text for
      `Moved/Oracle` and `Other/Oracle`, source `tree.old`) answer `matches()`. RED at HEAD: the first no longer does.
      Then run with `FakeRobocopyMover::new(&rig)` into `tree.new_base`: `Done`, `tree.old` is gone,
      `Moved/Oracle/data/pak0.bin` is a file, the `Moved` record's file is gone, and the `Other` record's file exists.
  </behavior>
  <action>
    Implements the user's per-destination decision (rules 1, 2 and 4's "never vouches" half from the context).

    RED first. Write the four tests above, run them, and see each fail for the reason given (the pin test fails on the
    name, the mover tests on the record count or the occupied refusal, the real test on the first record's `matches()`).
    Commit the RED tests alone: `test(quick-261223-hqo): a second move elsewhere keeps the first attempt's record`. To
    drive two destinations, change the `Arriving` test mover so its `spawn` writes `a.bin` into the folder named by its
    last argument (the rsync destination) instead of `folders.destination()`. Leave its `recorded_first` line as it is.
    The existing test reading it still has one record, and the new tests do not read it. In the real test, build the
    second move's input with struct-update syntax over `input(&tree, &guard)`, setting `new_install_path` to the
    `Other` folder, and call `block_on(move_on_windows(..))` directly, because `windows_move_with` always targets
    `tree.new_base`.

    GREEN. In `move_record.rs`, change `MoveRecord::file()` to the per-destination name of rule 1. The prefix keeps
    the runner and today's safe-name mapping. Append `-` and the 12-hex hash: `sha2::Sha256` over
    `app_name` bytes, a `0u8`, then `to` bytes, using the first 6 bytes of the digest written as lowercase hex the way
    `launch_file_stem` in `src-tauri/crates/gamelib-launch/src/game/capture.rs` does. Then `.json`. `value()`,
    `matches()`, `write()` and `clear()` keep their bodies; they follow `file()`. Rewrite the module doc (lines 1-7)
    for the new shape: one file per game and destination, the name and why the source is not in it, that the hash must
    stay stable (a test pins it), that the one-per-game file of before is never read (no back-compat, no users yet),
    and that a move of the same game to another folder now writes its own record beside the first. Drop the old
    sentence about a move elsewhere taking over the record. In `move_install.rs`, update the record paragraph of the
    module doc (41-46) to say the record is kept per destination, and that a game with several unfinished moves has one
    record for each.

    Do not add `complete()` here; Task 2 owns the finished-move settling. Run the verify, then commit GREEN by explicit
    path: `fix(quick-261223-hqo): keep one in-progress move record per destination`.
  </action>
  <verify>
    <automated>set -o pipefail && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- move_install:: move_record:: 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && rustfmt --check --edition 2021 src-tauri/crates/gamelib-launch/src/move_record.rs src-tauri/crates/gamelib-launch/src/move_install.rs src-tauri/crates/gamelib-launch/tests/move_install_real.rs && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_record.rs | grep -c 'Sha256')" -ge 1 && test "$(grep -c 'replaces it' src-tauri/crates/gamelib-launch/src/move_record.rs)" = 0 && test "$(grep -c 'legendary-app-1e2ca8547c4c.json' src-tauri/crates/gamelib-launch/src/move_record.rs)" -ge 1  # lib tests [HEAD: 29 run, all ok; EXPECT ok, 0 failed, 32 run (29 + the pin test + the two mover tests)]; real tests [HEAD: 18 run, all ok; EXPECT ok, 0 failed, 19 run]; rustfmt [HEAD clean on all three, exit 0]; Sha256 outside comments [HEAD=0 EXPECT>=1]; the old doc sentence in move_record.rs [HEAD=1 EXPECT==0] (a doc-text gate, so comments are deliberately not filtered); the pinned name [HEAD=0 EXPECT>=1]. Prettier omitted: .rs files have no prettier parser.</automated>
  </verify>
  <done>
    The RED commit holds the four tests, and each failed for its stated reason before the fix. After the GREEN commit,
    a second unfinished move of a game to another folder leaves two records, a move back into the first leftover runs
    its mover and answers Done, a finished move removes only its own destination's record, and the one-per-game file
    of before vouches for nothing. All 32 lib and 19 real tests pass, including every existing record test, unchanged.
    rustfmt is clean.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A finished move settles the game's other records (re-base, folder just left, old shape)</name>
  <files>src-tauri/crates/gamelib-launch/src/move_record.rs, src-tauri/crates/gamelib-launch/src/move_install.rs, src-tauri/crates/gamelib-launch/tests/move_install_real.rs</files>
  <behavior>
    - move_record.rs tests, `a_completed_move_moves_the_games_other_records_onto_its_new_folder`, in a tempdir app
      folder with string paths only (rule 3 compares text and reads no destination folder). Write these records:
      own `legendary/app {from /x/a, to /x/b}`; `legendary/app {from /x/a, to /x/c}`; `legendary/app {from /x/w, to /x/d}`;
      `legendary/app {from /x/v, to /x/a}`; `legendary/other {from /x/a, to /x/e}`; `gog/app {from /x/a, to /x/f}`.
      Keep the bytes of the last three and of the `/x/d` record. Call `complete()` on the own record. Then: its file is
      gone. The `/x/c` file is at the same path and `MoveRecord {from /x/b, to /x/c}.matches()` is true. The `/x/a`
      destination's file is gone. The `/x/d`, `legendary/other` and `gog/app` files are byte-identical.
    - move_record.rs tests, `a_completed_move_deletes_the_one_per_game_file_of_before_and_leaves_what_it_cannot_read`:
      beside an own record, write `legendary-app.json` (the old shape naming this game), `legendary-other.json` (the old
      shape naming another game) and `junk.json` holding `not json`. `complete()` does not panic. `legendary-app.json` is
      gone, and the other two are byte-identical. In a second app folder holding only an own record, `complete()` leaves
      no `moves-in-progress` folder behind.
    - move_install.rs tests, `a_move_from_the_new_folder_into_the_other_leftover_resumes`: set up as in Task 1's
      `a_second_move_to_another_folder_keeps_the_first_attempts_record` (two failed Arriving rsync moves, to `base` and
      to `other`, then a finished move to `base`), keeping the finished move's `MoveOutcome::Done { install_path }`.
      Then a move from the original `old` into `other` answers `occupied_error()` without running anything. A move with
      `install_path` = that Done path into `other`, with an `Arriving` rsync exiting 0, runs rsync and answers `Done`.
      Afterwards records() == 0. RED after Task 1: the `other` record still names `old` as its source, so the move from
      the Done path is refused.
    - move_install_real.rs: extend Task 1's `a_second_interrupted_move_elsewhere_keeps_both_leftovers`. After the
      finished move into `Moved`, `MoveRecord { from: <the Done install_path>, to: <win32 text of Other/Oracle> }`
      answers `matches()`. RED after Task 1: the record still names `tree.old`.
  </behavior>
  <action>
    Implements rules 3 and 4 of the context, which follow from the user's per-destination decision: what happens to a
    game's records when its recorded install path changes after a finished move.

    RED first. Write and extend the tests above, run them, and see each new assertion fail. Commit them alone:
    `test(quick-261223-hqo): a finished move re-bases the game's other records`.

    GREEN, in `move_record.rs`:
    - Add `pub const MOVE_RECORDS_SCAN_CAP: usize = 1_024;`. Its doc comment says it bounds how many entries of the
      records folder one finished move reads, and that a record past the cap is only left un-re-based, which errs
      toward refusing.
    - Add `pub fn complete(&self)` with no return value, documented with rule 3. Order:
      1. Remove `self.file()`.
      2. `read_dir` the records folder. Ignore an error. Take at most `MOVE_RECORDS_SCAN_CAP` entries and keep only
         names ending `.json`.
      3. Read and parse each one with `serde_json`. Skip anything that is not an object whose `runner` and `appName`
         are strings equal to `self.runner` and `self.app_name`.
      4. If the entry has a string `to`, build the `MoveRecord` its own fields describe (`from` may be empty when it
         is absent). If that record's `file()` equals the entry's path, apply rule 3: when `to` equals `self.from`,
         remove the file; otherwise, when `from` equals `self.from`, write a `MoveRecord` with the same `to` and
         `from` = `self.to` through the existing `write()`; otherwise leave it.
      5. An entry naming this game that is not at its computed name, or that has no string `to`, is removed (rule 4).
      6. Last, `remove_dir` the folder, which succeeds only when it is empty.
      Ignore every filesystem error and never panic: a finished move must not fail here. Add no log line (Prohibition
      1: no log line names a path), no spawn, no task and no timer. The scan is one bounded read of GameLib's own folder,
      run only inside a move the shell has already claimed for this game.
    - Extend the module doc with rules 3 and 4, and the put-back consistency note from the context.

    In `move_install.rs`, at the three finished-move points (the `mv` arm and the rsync arm of `move_on_unix`, and
    `move_on_windows`), replace the `.clear()` call on `arrival.record` with `.complete()`. `forget_if_nothing_arrived`
    keeps calling `clear()`, because a failed move settles nothing. Extend the module doc's record paragraph: a finished
    move re-bases the game's other records onto its new folder, removes the record of the folder it left, and removes
    the one-per-game file of before.

    Run the verify, then commit GREEN by explicit path: `fix(quick-261223-hqo): a finished move re-bases the game's
    other move records`.
  </action>
  <verify>
    <automated>set -o pipefail && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- move_install:: move_record:: 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --test golden_move 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && rustfmt --check --edition 2021 src-tauri/crates/gamelib-launch/src/move_record.rs src-tauri/crates/gamelib-launch/src/move_install.rs src-tauri/crates/gamelib-launch/tests/move_install_real.rs && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|^\s+--> |Finished" | tail -20 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_install.rs | grep -c 'arrival.record.complete();')" -ge 3 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_install.rs | grep -c 'arrival.record.clear();')" = 0 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_record.rs | grep -c 'pub fn complete(&self)')" -ge 1 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_record.rs | grep -c 'MOVE_RECORDS_SCAN_CAP')" -ge 2 && TOUCHED=$(git log --name-only --format= --grep='quick-261223-hqo' 739e07cd27..HEAD) && printf '%s\n' "$TOUCHED" | sort -u  # lib tests [after Task 1: 32; EXPECT ok, 0 failed, 35 run]; real [EXPECT ok, 0 failed, 19 run, the extended test among them]; legendary golden_move [HEAD: 18 run, all ok; EXPECT the same]; rustfmt [HEAD clean]; clippy [HEAD: no error or warning line at 739e07cd27, only the Finished line; EXPECT the same. `-D warnings` turns any warning into a non-zero exit, which pipefail carries. The grep keeps the Finished line so that a clean run is not a grep miss]; complete() calls [HEAD=0 EXPECT>=3] (read the line numbers with grep -n: one in each of the mv arm, the rsync arm and move_on_windows); clear() calls at the finished-move points [HEAD=3 EXPECT==0]; complete fn [HEAD=0 EXPECT>=1]; scan cap [HEAD=0 EXPECT>=2]; the git log lists the files of this task's commits (selected by the subject tag from the plan-time base 739e07cd27, so other sessions' commits are excluded): EXPECT only the three files in files_modified. Prettier omitted: .rs files have no prettier parser.</automated>
  </verify>
  <done>
    The RED commit holds the new and extended tests, each failing before the fix. After GREEN, a finished move removes
    its own record, re-bases the game's other records onto its new folder, removes the record of the folder it left and
    the one-per-game file of before, and leaves other games' records, other runners' records and unreadable files
    byte for byte. A move from the new install path into the other leftover resumes, and a move from the old path into
    it is refused. All 35 lib tests, 19 real tests and 18 legendary golden_move tests pass. rustfmt is clean, clippy
    prints nothing, and this plan's commits touch only the three files.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| records folder -> mover | `<app folder>/moves-in-progress/` is GameLib's own; a record there is the only thing that lets a mover write into a folder that already holds something |
| destination folders -> mover | user-chosen folders whose contents GameLib does not own; a wrong vouch overwrites them (CR-01) |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-hqo-01 | Tampering | `MoveRecord::complete` re-base | high | mitigate | Re-base only records whose source is the folder the finished move left, to the folder it reached. `matches()` still compares the source, so a move from any other folder stays refused (tested). `may_merge` keeps `holds_another_install`, so a leftover another known install now holds stays refused (existing test unchanged) |
| T-hqo-02 | Tampering | stale record of the folder just left | medium | mitigate | `complete()` removes the game's record whose destination is the folder the move left, so it cannot vouch for whatever is put there later (tested) |
| T-hqo-03 | Spoofing | old-shape or hand-placed record file | medium | mitigate | `matches()` reads only the file named from runner, app name and the destination hash, so the one-per-game file never vouches (tested), and `complete()` deletes it |
| T-hqo-04 | Denial of service | records scan after a finished move | low | mitigate | At most `MOVE_RECORDS_SCAN_CAP` entries are read. Every filesystem or parse error is ignored, so the finished move never fails here. No spawn, task or timer |
| T-hqo-05 | Information disclosure | record file names and logs | low | accept | The name carries a 48-bit hash of the destination, not its text. No new log line, so Prohibition 1 holds |
| T-hqo-SC | Tampering | npm/pip/cargo installs | low | accept | No package installs: `sha2 0.10` is already a locked dependency of `gamelib-launch` |
</threat_model>

<verification>
- `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- move_install:: move_record:: 2>&1 | grep -E "^test result|FAILED|panicked" | tail -40` reports ok with 0 failed, 35 run.
- `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked" | tail -40` reports ok with 0 failed, 19 run.
- `rustfmt --check --edition 2021` is clean on the three files, and clippy on `gamelib-launch` prints nothing.
</verification>

<success_criteria>
- A second move of a game to another folder keeps the first attempt's record (the user's per-destination decision),
  and a later move into either leftover resumes, including after a finished move changed the install path.
- A finished move removes only its own destination's record among the live records, re-bases the rest, and cleans the
  folder it left and the one-per-game file of before.
- The CR-01 and T-98.2-40 refusals and every existing move test still pass.
</success_criteria>

<output>
Create `.planning/quick/261223-hqo-keep-one-in-progress-move-record-per-des/261223-hqo-SUMMARY.md` when done. Flag in it:
- the USER DECISION (one record per destination, not one per game, and not "refuse the second move");
- that the one-per-game file of before is not migrated (no users yet), and that it is deleted on that game's next
  finished move;
- what is NOT covered, for the orchestrator to route. The todo's "surface the leftover to the user" half (a notice at
  boot or in the game's settings) needs frontend and locale work this task was barred from. Records of a game that is
  uninstalled are left in place.
</output>
