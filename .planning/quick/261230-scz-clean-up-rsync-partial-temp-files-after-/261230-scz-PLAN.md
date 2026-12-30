---
phase: quick-261230-scz
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/lib.rs
  - src-tauri/crates/gamelib-launch/src/move_partial.rs
  - src-tauri/crates/gamelib-launch/src/move_record.rs
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-launch/src/move_leftover.rs
  - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
autonomous: true
requirements: [QUICK-261230-scz]

estimate:
  tokens: 45000
  raw_tokens: 45000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "After Finish move, the finished install holds no temp file that the killed rsync left, for both the 6-character (GNU) and the 10-character (openrsync) suffix"
    - "After Delete leftover, the install folder has not received such a temp file, and every other file that only the leftover held is back"
    - "A file that only looks like one is kept by Finish move and put back by Delete leftover: older than the record, no real file beside it, wrong suffix, larger than the real file, or a link"
    - "A file whose same relative path is also in the source is never removed by Finish move"
    - "With a missing or unreadable record nothing is taken for a temp file on either path"
    - "A temp file that cannot be removed never fails or stops a move: one warning, no path in it"
    - "After the game moved elsewhere, a leftover's re-based record still tells its temp files apart, because the re-base keeps the record's date"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/move_partial.rs"
      provides: "The one test for rsync's unfinished temp file, and the walk that finds them in a destination"
      contains: "fn is_partial"
    - path: "src-tauri/crates/gamelib-launch/src/move_record.rs"
      provides: "When the recorded move last started, kept across a re-base"
      contains: "fn started"
    - path: "src-tauri/crates/gamelib-launch/tests/move_install_real.rs"
      provides: "Finish move over real files with the system rsync, and with the copy fallback"
      contains: "partial"
  key_links:
    - from: "src-tauri/crates/gamelib-launch/src/move_install.rs"
      to: "src-tauri/crates/gamelib-launch/src/move_partial.rs"
      via: "move_on_unix calls find_partials before the probe; walk_copy calls is_partial for put_back_missing"
    - from: "src-tauri/crates/gamelib-launch/src/move_install.rs"
      to: "src-tauri/crates/gamelib-safety/src/remove.rs"
      via: "MoveSpawner::remove_tree, each temp file a target with the destination as its trust root"
    - from: "src-tauri/crates/gamelib-launch/src/move_leftover.rs"
      to: "src-tauri/crates/gamelib-launch/src/move_record.rs"
      via: "remove_leftover reads MoveRecord::started and hands it to put_back_missing"
---

<objective>
An rsync that is killed mid-file leaves its hidden temp file (`.TTS_FR.bank.uT0C335rLC`) at the destination. Finish move
then completes around it and leaves it in the installed game, and Delete leftover would copy it into the installed game.
Both must drop it, and neither may drop a file of the game.

Purpose: no junk of hundreds of megabytes in a finished install, without risking a real file.
Output: one shared test for "rsync's unfinished temp file", used by both paths, with tests for every look-alike.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md

All code is in `src-tauri/crates/gamelib-launch`. No frontend, locale, IPC or shell change.

## What the code and a real run say (settled at d72dff2538, do not re-derive)

1. **Names.** openrsync (this Mac's `/usr/bin/rsync`), killed with SIGKILL, left `sub/.big.bank.Tm0MBfH9zq` and, for the dotfile
   `.hidden.dat`, `..hidden.dat.hlCKpIP5yU`: a dot, the whole name, a dot, 10 letters or digits. Mode 0600, dated at the kill.
   GNU rsync (`get_tmpname` in its `receiver.c`) uses 6 characters and **drops a name's own leading dot**, so `.hidden.dat` gives
   `.hidden.dat.XXXXXX`, not two dots. Both sit in the folder of the real file.
2. **Dates.** A finished file carries the source's date (`--archive`). An unfinished one has the time it was written, which is after
   the record was written: `record_start` runs before rsync is spawned. GNU's `--remove-source-files` takes real files out of the
   source as they arrive, so "absent from the source" alone proves nothing.
3. **`record_start` rewrites the record**, which refreshes its date. Whatever reads the date must do so first.
4. **A re-base rewrites it too.** `MoveRecord::settle` calls `write()` on the game's other records once a move to another folder
   finishes. The date then becomes newer than the temp file in that leftover, so Delete leftover would copy the temp file after all.
5. `gamelib_safety::remove::remove_tree` takes single files, re-checks every target itself, deletes nothing unless all pass, and
   unlinks a link without following it. `move_install.rs` deletes nothing itself except its own unfinished copy (D-30).
6. `put_back_missing` has one caller, `remove_leftover`, which has the app folder and the record.
7. Production and the unit tests' `block_on` both await `move_on_unix` on a tokio runtime, so `spawn_blocking` works there.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Finish move takes out what the killed rsync left</name>
  <files>src-tauri/crates/gamelib-launch/src/lib.rs, src-tauri/crates/gamelib-launch/src/move_partial.rs, src-tauri/crates/gamelib-launch/src/move_record.rs, src-tauri/crates/gamelib-launch/src/move_install.rs, src-tauri/crates/gamelib-launch/tests/move_install_real.rs</files>
  <read_first>
    `move_install.rs`: the module comment, `copy_is_complete`, `CancelOnDrop`, `removal_request`, `reason_category`,
    `holds_another_install`, `Arrival`, `remove_old_install`, `move_on_unix` up to the probe, `LaunchMover::copy_into`; its tests
    `folders`, `rsync_found`, `the_fallback_fills_a_folder_it_may_merge_into_and_never_hands_mv_an_existing_one`.
    `move_record.rs`: `matches`, `write`. `tests/move_install_real.rs`: `build_tree`, `FallbackMover`,
    `a_recorded_rsync_move_completes_into_what_it_left`.
  </read_first>
  <behavior>
    Dates in the tests are set with `File::set_modified` around one fixed whole second (the record's), never left to the clock.

    `move_partial` (unix only). One positive case, then look-alikes that each differ from it in exactly one thing, so a dropped
    condition fails its own row:
    - yes: 6 characters; 10 characters; same size as the real file; same date as the record; the real file only in the other tree;
      the real file only beside it; `..hidden.dat.` plus 10 and `.hidden.dat.` plus 6, both with the real file `.hidden.dat`
    - no: one second older than the record; no real file in either folder; a folder or a link at the real file's name; suffix of 5, 7, 9
      or 11 characters; a suffix with `-`, `_` or a non-ASCII letter; no leading dot; an empty real name (`..Ab3dE9`); one byte larger
      than the real file; a link with a matching name; `.hidden.dat.` plus 10 with only `.hidden.dat` there
    - the walk finds one in a nested folder; it leaves one whose relative path is also in the source; it does not enter a linked
      folder; it answers nothing when the destination is a link, when the source folder is not there, and once it is stopped; past
      its cap it stops
    `MoveRecord::started`: the date of a record that matches; `None` when it is missing, is not JSON, or names another source.
    `move_on_unix` with `ScriptedMover` over real folders:
    - a recorded resume: the first call is the removal, with exactly the temp file as target and the destination as its trust root,
      then the probe, the rsync run and the old folder's delete as before
    - a removal answered Refused or Failed: the move still runs and answers Done, with one warning that names no path
    - `putting_back` with no record, and with an unreadable one: no removal before the probe, and the file is still there
    - `putting_back` with a matching record while another known install lies in the destination: the same
    `move_install_real`, once with the production mover (system rsync) and once with `FallbackMover`: a recorded destination holding a
    6- and a 10-character temp file, a look-alike older than the record, one with no real file beside it, and one that is also in the
    source and shorter at the destination (the fallback's copy stops at a longer one). Afterwards both temp files are gone, all three
    look-alikes are there (the last with the source's bytes),
    every file of the install is there, and the old folder and the record are gone.
  </behavior>
  <action>
    Write the tests first, per `<behavior>`, and see them fail.

    New `move_partial.rs`, declared private in `lib.rs`. Its module comment gives the naming facts from context notes 1 and 2 and the
    rule: every condition must hold, and anything unreadable or unsure is not a temp file.

    `is_partial(file, metadata, twin, started)`: `file` is the candidate, `metadata` its own (not followed), `twin` the same relative
    folder in the other tree, `started` the record's date. True only when all hold:
    - the host is unix (`cfg!(unix)`): no rsync runs on Windows, so there it could only ever be wrong
    - `metadata` is a regular file
    - the name is UTF-8 and splits into a leading dot, a non-empty real name, a dot, and 6 or 10 ASCII letters or digits (split at the
      last dot)
    - a regular file, not a link, of at least the candidate's size stands at the real name, in the candidate's own folder or in `twin`.
      For a 6-character suffix also try the real name with a dot in front (GNU drops it)
    - the candidate's modification time is not before `started`

    `find_partials(destination, source, started, cap, stopped)` answers the paths under `destination` for which `is_partial` holds and
    where nothing stands at the same relative path in `source` (only a NotFound answer counts as nothing). `destination` must be a real
    folder and `source` a folder that is there, else it answers nothing. Walk the two trees in step as `copy_is_complete` does: links
    not followed, `cap` entries, `stopped` asked per entry. A folder that cannot be read is skipped. A short walk may answer what it found:
    each path was judged on its own.

    `move_record.rs`: `MoveRecord::started()` answers the modification time of the record's file when `matches()`, else `None`. Say in the
    module comment that this date is read, and that `write` refreshes it on purpose: a game file that a resume brings over must be older
    than the record that resume leaves behind.

    `move_install.rs`: an async method on `Arrival` that `move_on_unix` awaits once, after `refuse_occupied` and before the probe. That one
    place is ahead of `record_start` and covers rsync and the copy fallback, which can finish a move rsync began. It does nothing
    unless `started()` answers and no other known install is in the destination (`holds_another_install`): `putting_back` alone does not
    let it in. It runs `find_partials` in `spawn_blocking` with `TREE_SIZE_ENTRY_CAP` and a `CancelOnDrop`, as `LaunchMover::copy_into` does. With
    nothing found it asks and logs nothing. Otherwise it makes one `spawner.remove_tree` call (D-30: no delete of its own, and no new
    `MoveSpawner` method): a `GameInstall` target per file, trust root the destination, the guard's known installs, self key and
    protected roots. A path that is not UTF-8 is left out, never converted lossily. Removed logs one info line with the count; anything
    else logs one warning with `reason_category`. Neither names a path, and the move goes on either way.

    Add a paragraph to the module comment of `move_install.rs`. `move_on_windows` and the `mv` and copy code stay as they are.
  </action>
  <verify>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target/scz"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib move_ 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40 && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target/scz"; cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check | tail -20 && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --no-deps -- -D warnings 2>&1 | grep -E "^(warning|error)|Finished" | tail -20</automated>
    At d72dff2538 the two test commands print 67 and 20 passed; both counts must be higher now.
    Only `.rs` files are written. Prettier has no parser for them (`--file-info` answers a null parser), so `cargo fmt` is the formatter
    check and a prettier check is left out on purpose.
  </verify>
  <done>A recorded move finished over the real rsync leaves neither kind of temp file and every look-alike, and a removal that is refused does not stop the move.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Delete leftover does not copy one into the installed game</name>
  <precondition>Task 1 is committed: `is_partial` and `MoveRecord::started` exist.</precondition>
  <files>src-tauri/crates/gamelib-launch/src/move_install.rs, src-tauri/crates/gamelib-launch/src/move_leftover.rs, src-tauri/crates/gamelib-launch/src/move_record.rs</files>
  <read_first>
    `move_install.rs`: `copy_into`, `put_back_missing`, `Standing`, `walk_copy`. `move_leftover.rs`: `remove_leftover` and its tests `Scene`,
    `remove_leftover_first_puts_a_split_install_back_together`. `move_record.rs`: `write`, `settle`, and the test
    `a_completed_move_moves_the_games_other_records_onto_its_new_folder`.
  </read_first>
  <behavior>
    `remove_leftover` over a `Scene` whose own record is on disk with a fixed date:
    - a 6- and a 10-character temp file, one of them in a nested folder: Removed, the leftover is gone, neither file is in the install,
      and an ordinary file that only the leftover held is
    - each look-alike is put back with its bytes (a link with its target): older than the record, no real file beside it, a 7-character
      suffix, a suffix with `-`, larger than the real file, a link
    - a look-alike that is also in the install: the install's own copy is unchanged
    - with the record missing, and with it not being JSON: the temp file is put back like any other file
    `move_record`: a record that `complete` re-bases onto the new folder keeps its date to the second, and `started()` answers it for the
    new source. A plain `write` over an existing record gives it a new date.
  </behavior>
  <action>
    Write the tests first, per `<behavior>`, and see them fail.

    `put_back_missing` takes one more argument, `started: Option<SystemTime>`, and hands it to `walk_copy`; `copy_into` hands over `None`. In
    `walk_copy`, only where a regular source file meets nothing at the destination, a file for which `is_partial` holds (`twin` is the
    folder being written into) counts as done and is not copied. Every other branch stays as it is, so a clash still stops the copy
    and what already stands in the install is still never touched. `None` skips nothing. The file is not deleted here: it goes with the
    leftover.

    `remove_leftover` reads `held.record(app_folder).started()` and passes it on. Its signature stays, so the shell does not change.
    Correct step 3 of its comment and the comment of `put_back_missing`: every file only the leftover holds goes back, except what
    rsync had not finished, whose real file is in one of the two folders.

    `move_record.rs`: let the write behind `write` take an optional date. `settle` reads the record's date and passes it for a re-base, set
    on the temporary file before the rename, best effort. A date that cannot be read or set leaves the new one, which only makes
    `is_partial` say no. `write` keeps passing none. Say in the comment of `complete` that a re-base keeps the date and why (context
    note 4).

    After the commit, run `graphify update .` (its output is gitignored).
  </action>
  <verify>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target/scz"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib move_ 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40 && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -60</automated>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target/scz"; cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check | tail -20 && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --no-deps -- -D warnings 2>&1 | grep -E "^(warning|error)|Finished" | tail -20</automated>
    The first count must be higher than after Task 1. Prettier is left out for the reason given in Task 1.
  </verify>
  <done>Delete leftover leaves the installed game without either kind of temp file and with everything else back, also after the game has moved to a third folder.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| record file → delete | The record is plain JSON in the app data folder. It can be stale, edited or gone, and its date now decides what counts as junk |
| destination folder → delete | Its file names come from the game, from rsync or from the user |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-scz-01 | Tampering | `is_partial` takes a game file for junk | high | mitigate | Every condition must hold; one look-alike test per condition, each one change away from the positive case |
| T-scz-02 | Tampering | GNU removes arrived files from the source, so a real look-alike is only at the destination | high | mitigate | Date test against the record, read before `record_start` rewrites it |
| T-scz-03 | Elevation | A link at a temp name, or a linked folder, leads the delete outside | high | mitigate | Regular files only, linked folders not entered, `gamelib-safety` with the destination as trust root |
| T-scz-04 | Tampering | A stale record vouches for a folder that now holds another game | high | mitigate | Nothing is removed while another known install is in the destination; `remove_tree` checks the known installs again |
| T-scz-05 | Denial of service | A very large or slow folder holds up the move | medium | mitigate | `TREE_SIZE_ENTRY_CAP`, `spawn_blocking`, `CancelOnDrop` |
| T-scz-06 | Information disclosure | Paths in the log | low | mitigate | A count or a fixed category only |
| T-scz-07 | Tampering | On a disk that cannot hold dates every arrived file looks new | low | accept | The name, a real file beside it and its size must still match, and a game shipping such a pair is not known |
| T-scz-08 | Denial of service | Junk that stays: killed between dating and renaming, a real name rsync had to shorten, a destination inside another game's folder, a list of installs that cannot be read | low | accept | Each errs toward keeping a file, which is how it is today |
</threat_model>

<verification>
- Both tasks' commands pass; output stays filtered to failures and the summary lines.
- No file outside `src-tauri/crates/gamelib-launch` is changed by the code commits. The checkout holds unrelated uncommitted files:
  stage by explicit path.
- `src-tauri/target/scz` is a private build folder; delete it at the end.
- Owed live, not part of this execution: interrupt a real move on macOS, check with `ls -A` that a temp file is there (a terminated
  openrsync tidies up after itself, a killed one does not, so without this step the check proves nothing), then Finish move once and
  Delete leftover once, and look for it in the install.
</verification>

<success_criteria>
- Neither Finish move nor Delete leftover leaves or puts an rsync temp file in the installed game.
- Every look-alike in the two `<behavior>` lists survives, with its own test.
- `gamelib-launch` tests, clippy and `cargo fmt` are clean.
</success_criteria>

<output>
Create `.planning/quick/261230-scz-clean-up-rsync-partial-temp-files-after-/261230-scz-SUMMARY.md` when done
</output>
