---
phase: quick-261223-kus
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
autonomous: true
requirements: [todo-2026-12-23-mv-fallback-cannot-take-up-an-interrupted-move]

estimate:
  tokens: 130000
  raw_tokens: 130000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "On a unix move whose rsync probe fails, repeating an interrupted move whose recorded leftover holds part of the copy completes into that leftover. Every file arrives (the cut-off file is replaced whole), the old folder goes through gamelib-safety, the record is gone, and the answer's install path is that folder."
    - "The files land in the destination folder itself, never in `<destination>/<name>`: `mv -f` is only ever run where nothing exists at the destination, so the recorded path is where the files are."
    - "On the fallback, a repeat whose interruption left only an empty folder also completes, and so does the undo (put back) into an old folder that is still there."
    - "Nothing at the destination that the source lacks is changed or removed. Nothing is written through a link. A same-named entry of another kind, or a longer file, stops the move with the source whole."
    - "An occupied destination with no record is still refused before anything runs (CR-01), even if it fills up during the rsync probe. A file or a link at the destination is still refused on the fallback. With nothing at the destination the fallback still runs `mv -f <src> <dst>`, so the legendary, gog and nile goldens are unchanged."
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/move_install.rs
      provides: "copy_into (the fallback's in-process copy), MoveSpawner::copy_into, and the fallback's copy branch in move_on_unix"
      contains: "pub fn copy_into"
    - path: src-tauri/crates/gamelib-launch/tests/move_install_real.rs
      provides: "an interrupted fallback move taken up again on real files"
      contains: "fn an_interrupted_fallback_move_is_taken_up_again_into_the_folder_it_left"
    - path: src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
      provides: "the CR-01 delta text, matching what the fallback now does"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/move_install.rs
      to: src-tauri/crates/gamelib-launch/src/move_install.rs
      via: "move_on_unix fallback -> MoveSpawner::copy_into -> LaunchMover spawn_blocking(copy_into(.., TREE_SIZE_ENTRY_CAP, cancel)) with CancelOnDrop"
      pattern: "fn copy_into"
    - from: src-tauri/crates/gamelib-launch/src/move_install.rs
      to: src-tauri/crates/gamelib-safety/src/remove.rs
      via: "copy branch: copy_complete gate, then remove_old_install(removal_request(..)) (D-30, the WR-02 shape)"
      pattern: "remove_old_install"
    - from: src-tauri/crates/gamelib-launch/src/move_install.rs
      to: src-tauri/crates/gamelib-launch/src/move_record.rs
      via: "record_start before the copy; forget_if_nothing_arrived on a stopped copy; record.complete() on success"
      pattern: "arrival.record.complete"
---

<objective>
Make the `mv -f` fallback of the unix mover pick up an interrupted move the way the rsync and robocopy paths do, and
make sure the recorded install path is always the folder the files actually landed in.

**Where the fallback is reached (checked against HEAD ecb88a1668).** `move_on_unix` handles every non-Windows move.
legendary, gog and nile choose `move_on_windows` only for Windows:
`src-tauri/crates/gamelib-legendary/src/game/move_install.rs:119`, `src-tauri/crates/gamelib-gog/src/game/move_install.rs:144`
and `src-tauri/crates/gamelib-nile/src/game/move_install.rs:142`. Inside `move_on_unix`
(`src-tauri/crates/gamelib-launch/src/move_install.rs:802-884`), `mv -f` runs when the `rsync --version` probe cannot
start, times out (5 s), or exits non-zero. In practice that means:
- Linux with no rsync installed.
- macOS only when the probe of `/usr/bin/rsync` fails or times out, since every macOS ships rsync (openrsync on 15+).
- Never on Windows.

**What an interrupted fallback leaves.** On one filesystem, `mv` is a single rename and leaves nothing partial. Across
filesystems (another drive, the usual reason to move a game), GNU and BSD `mv` copy the whole tree and then remove the
source. The `mv` is a gamelib-proc Helper child, so it dies with GameLib. An interruption therefore leaves one of two
states:
- The destination holds part of the copy, the last file possibly cut short under its real name, and the source is
  whole.
- Killed during the removal: the destination is whole and the source is partly removed.

**The todo's two halves, against the code.**
1. "Cannot take up an interrupted move" is TRUE. `move_install.rs:849-856` turns away every destination that exists on
   the fallback (`DESTINATION_OCCUPIED`, category `destination-exists`), recorded or not. The module doc says so on purpose
   (`move_install.rs:47-48`), and the unit test `mv_refuses_a_folder_that_is_there_even_an_empty_or_recorded_one` pins
   it. So a repeat is refused forever. This includes a move cut off right after `mv` made the folder: the empty folder
   clears the record (`forget_if_nothing_arrived`), and the empty folder is then refused anyway, although rsync would
   copy into it.
2. "Records the wrong folder" is NOT reachable at HEAD. That was the 98.2 review's pre-CR-01 finding (98.2-REVIEW.md
   near line 105): `mv` into an existing `<dst>` puts the files at `<dst>/<name>` while `<dst>` is recorded. CR-01's
   refusal at those same lines is what stops it today. The danger is the obvious fix: letting `mv -f` run into the
   folder that is there brings that bug straight back. So this plan never hands `mv` a destination that exists. Every
   existing-folder case goes through an in-process copy that writes into the destination itself, so the recorded
   `destination` is where the files are by construction. A test asserts that no `<dst>/<name>` appears. One race
   remains: something could create a folder at the destination in the instant between the check and `mv`'s own stat.
   Closing it would mean replacing the fresh `mv -f` with an in-process rename (BSD/macOS `mv` has no `-T`), which
   changes the argv that the legendary, gog and nile goldens pin. It is out of scope and goes in the summary for the
   orchestrator.

**Design: copy into the folder, then the guarded delete.** This is the same WR-02 shape the Windows mover uses. When
the probe fails and a real folder is at the destination, the fallback does not run `mv`. It does these steps in order:
1. Writes the record.
2. Copies the source into that folder in-process (`copy_into`, which deletes nothing).
3. Checks `copy_is_complete`.
4. Removes the old folder through gamelib-safety.
5. Completes the record.
6. Answers `Done { install_path: destination }`.

With nothing at the destination, the fallback keeps today's exact `mv -f <src> <dst>` (a fast rename on one filesystem,
and the goldens stay unchanged). A file or a link at the destination is still refused.

**Ambiguities, and the safer option chosen for each (record these in the SUMMARY):**
- **Which folders may be copied into.** Only the ones CR-01 already lets every mover write into: an empty folder, a
  folder the game's own record vouches for, or the put-back (`Arrival::may_merge`). That check is asked again right
  before the copy, because the probe can take 5 s. An occupied folder with no record is refused, as today.
- **Same-named files: replaced, but only when shorter.** A strict "never overwrite" cannot finish the resume. The file
  the interruption cut short has the real name and a short length, so keeping it fails `copy_is_complete` on every
  repeat, which is exactly the bug. So `copy_into` handles a same-named regular file like this:
  - Shorter than the source: replaced (temp file plus rename, which never writes through a link). Only a cut-off copy
    looks like that.
  - The same size: left as it is (arrived, by the same test the completeness check uses).
  - Longer: stops the move, because a cut-off copy is never longer.

  This overwrite happens only inside a folder GameLib's own record (or the put-back) vouches for, and only to a shorter
  file. rsync and robocopy already overwrite more than this on resume.
- **Different kinds.** A same-named entry of another kind (a folder or link where the source has a file, a file or link
  where it has a folder, a link with another target) stops the move with nothing deleted. The copy does not guess.
- **Nothing is deleted.** Nothing at the destination that the source lacks is touched, and nothing is removed from the
  source except by gamelib-safety after the completeness check. `copy_into` removes only its own unfinished temporary
  file.

**Constraints honoured.**
- Per-destination records (261223-hqo): `record_start`, `forget_if_nothing_arrived` and `record.complete()` are used
  exactly as in the other arms.
- The CR-01 and T-98.2-40 source and destination checks run unchanged before the probe.
- `game_in_flight.rs` (261223-gus) already stops two moves of one game at once, so it is not touched.
- Rust shutdown contract: no child process and no timer. The copy runs on the blocking pool exactly as `copy_complete`
  does: `CancelOnDrop` stops it within one entry or one 1 MiB chunk when the op is dropped, and it is bounded by
  `TREE_SIZE_ENTRY_CAP` entries. The op that calls it already holds the shutdown registrant.
- No back-compat is added.

Purpose: a game moved across drives on a machine without a working rsync can be moved again after an interruption,
instead of being stuck behind a leftover the user must clear by hand.
Output: `copy_into` and its seam, the fallback's copy branch, tests (unit, real-filesystem, guard), and doc and delta
text matching the code.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-12-23-mv-fallback-cannot-take-up-an-interrupted-move.md
@.planning/quick/261223-hqo-keep-one-in-progress-move-record-per-des/261223-hqo-SUMMARY.md (frontmatter and "What changed" only)
@src-tauri/crates/gamelib-launch/src/move_install.rs (read in slices: 1-180 header and seams, 415-500 walk_size, copy_is_complete and CancelOnDrop, 678-760 occupied and Arrival, 782-1106 the two movers, 1117-1240 LaunchMover, 1300-1530 ScriptedMover, 2262-2440 the CR-01 unit tests and the `folders()` fixture)
@src-tauri/crates/gamelib-launch/src/move_record.rs (MoveRecord: write, matches, complete, clear)
@src-tauri/crates/gamelib-launch/tests/move_install_real.rs (read 1-140 the rig, 545-640 FakeRobocopyMover, 886-1060 the interrupted-move tests)

Facts the executor needs, so it does not have to re-derive them:
- `MoveSpawner` (move_install.rs:138-172) has `probe`, `spawn`, `tree_size` (with a default), `copy_complete`,
  `check_removal` and `remove_tree`. Implementors: `LaunchMover`, `ScriptedMover`, the unit-test `Arriving`,
  `FakeRobocopyMover` (tests/move_install_real.rs:581), and gog's `RaceMover` and `LifecycleMover`
  (src-tauri/crates/gamelib-gog/tests/). The new method therefore needs a default body. Do not touch the gog test
  movers.
- The `MoveCall` enum is matched in the legendary, gog and nile golden tests. Do NOT add a variant: `copy_into` is not
  a recorded call, the same as `copy_complete` and `tree_size`.
- Only one existing unit test encodes the old refusal: `mv_refuses_a_folder_that_is_there_even_an_empty_or_recorded_one`
  (move_install.rs:2354). The other fallback unit tests (around lines 1770 and 1939) use host-absent paths (`/old/app`
  to `/new/app`), so they stay on the unchanged `mv` path. One real test skips without rsync because of the old refusal:
  `a_recorded_rsync_move_completes_into_what_it_left` (tests/move_install_real.rs:1032-1036).
- `ScriptedRemoval::default()` answers Yes and Removed. The unit `guard()` protects nothing. `folders()` makes
  `<tmp>/old/app/a.bin` and an empty `<tmp>/new`, with `destination()` = `<tmp>/new/app` and the app folder = `<tmp>`.
- Crate MSRV is 1.77.2, so `File::set_modified` (1.75) is available. `libc` is already a dependency, but this plan does
  not need it.
- Baselines at HEAD ecb88a1668 (CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target):
  - `cargo test -p gamelib-launch --lib -- move_install:: move_record::`: 35 run, all ok.
  - `--test move_install_real`: 19 run, all ok.
  - `cargo test -p gamelib-legendary --test golden_move`: 18 run, all ok.
  - `cargo test -p gamelib-gog --test golden_install`: 18 run, all ok.
  - `cargo test -p gamelib-nile --test golden_lifecycle`: 14 run, all ok.
  - rustfmt is clean on both .rs files. hqo measured clippy on gamelib-launch as clean at 739e07cd27.
- Do not touch: gamelib-depot, gamelib-steamlaunch, gamelib-downloads, gog_dispatch.rs, downloads_host.rs, any
  frontend or locale file, or any `.planning` file outside
  `.planning/quick/261223-kus-make-the-mv-f-move-fallback-resume-an-in/`. Other sessions hold uncommitted work there.
  That includes STATE.md and the todo, which the orchestrator updates. The working tree also has unrelated
  modifications under `src-tauri/crates/gamelib-steambridge/`. Stage only this plan's files, by path, and never use
  `git add -A` or `git commit -a`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: End to end, a repeat of an interrupted fallback move fills the folder it left</name>
  <files>src-tauri/crates/gamelib-launch/src/move_install.rs, src-tauri/crates/gamelib-launch/tests/move_install_real.rs</files>
  <behavior>
    - Real files, rsync unable to start, and a recorded leftover holding a whole `Game.sh`, the first 100 of
      `data/pak0.bin`'s 4096 bytes, and a `notes.txt` the source lacks. The repeat answers Done with the destination's
      path. Every source file is at the destination with its bytes, the cut-off file is whole, the source link is a
      link to the same target, the executable keeps its execute bit, and `notes.txt` is unchanged. The old folder is
      gone, the record is gone, nothing is spawned, no `<dst>/Oracle` appears, and no `.gamelib-copy-*` file is left.
    - Scripted: a recorded folder, or the put-back into an unrecorded non-empty folder, answers Done with calls exactly
      [Probe, Check, Remove] and no `mv` spawn. A recorded FILE at the destination answers DESTINATION_OCCUPIED after
      the probe only. A recorded folder with a copy that stops answers COPY_INCOMPLETE after the probe only, and the
      record still matches.
  </behavior>
  <action>
    RED first. Commit as `test(quick-261223-kus): an interrupted fallback move is refused instead of taken up (RED)`.

    (a) In src-tauri/crates/gamelib-launch/tests/move_install_real.rs, add a `FallbackMover` beside
    `FakeRobocopyMover`, built from `mover(rig)`.
    - `probe` answers `Err(StartFailure)`: rsync cannot be started, the Linux-without-rsync case.
    - `spawn` pushes its command into a `Mutex<Vec<String>>`, then delegates.
    - `tree_size`, `copy_complete`, `check_removal` and `remove_tree` delegate.
    - At RED it cannot forward `copy_into`, because the method does not exist yet. The GREEN commit MUST add that
      forward: the trait default answers false, and the test would otherwise stay red.

    (b) Add the test `an_interrupted_fallback_move_is_taken_up_again_into_the_folder_it_left`. Doc line: what a
    cross-filesystem `mv` leaves when cut off is taken up by the copy, into the folder itself.
    - Setup: `build_tree`, then add `data/run.sh` (`#!/bin/sh\nexit 0\n`, mode 0o755) to the source.
    - Build the leftover at `new_base/Oracle`: `Game.sh` with the source's bytes, `data/pak0.bin` holding 100 bytes of
      7, and `notes.txt` reading `mine\n`. Do not create `data/nested`, `data/run.sh` or `outside-link` there.
    - Write the `MoveRecord` (legendary, oracle, from `tree.old`, to the destination's text).
    - Run `move_on_unix` with the FallbackMover, `guard(&rig, Vec::new())` and `input(&tree, &guard)`.
    - Assert, in this order:
      - The answer is Done with `install_path` equal to the destination's text.
      - pak0.bin is 4096 bytes of 7, and deep.txt reads `deep\n`.
      - Game.sh reads `#!/bin/sh\n`, and run.sh has an execute bit (`PermissionsExt::mode() & 0o111 != 0`).
      - `outside-link` is a symlink by `symlink_metadata` whose `read_link` is `tree.outside_file`, and that file still
        reads `not part of the install\n`.
      - notes.txt still reads `mine\n`.
      - `destination.join("Oracle")` does not exist (no nesting).
      - `tree.old` does not exist, and `record.file()` does not exist.
      - The FallbackMover spawned nothing.
      - No entry whose name starts with `.gamelib-copy-` exists in the destination or in `destination/data`.

    At HEAD the first assertion fails with DESTINATION_OCCUPIED.

    (c) In src-tauri/crates/gamelib-launch/src/move_install.rs, replace the unit test
    `mv_refuses_a_folder_that_is_there_even_an_empty_or_recorded_one` with
    `the_fallback_fills_a_folder_it_may_merge_into_and_never_hands_mv_an_existing_one`. Each case uses a fresh
    `folders()`, and the probe exits 127.
    - (i) A recorded folder holding `a.bin`: Done with the destination's path, calls exactly [Probe, Check, Remove] (no
      Spawn), and `records() == 0`.
    - (ii) `putting_back: true` into an unrecorded folder holding a file: Done, with calls [Probe, Check, Remove].
    - (iii) A recorded FILE at the destination: `occupied_error()`, with calls [Probe] only.
    - (iv) A recorded folder with `ScriptedMover::new().with_incomplete_copy()`: `MoveOutcome::Error` with
      `COPY_INCOMPLETE`, calls [Probe] only, and the record still `matches()`.
    - Keep the existing closing case (rsync copies into an empty folder) as it is.

    At HEAD, (i), (ii) and (iv) answer DESTINATION_OCCUPIED. Run both tests, see them fail for that reason, and commit
    only those two files.

    GREEN. Commit as `fix(quick-261223-kus): the mv fallback takes up an interrupted move by copying into what it left`.

    1. Add `pub fn copy_into(source: &Path, destination: &Path, cap: u64, cancel: &AtomicBool) -> bool` beside
    `copy_is_complete`. Its doc states each rule below.
    - `destination` must be a real folder (`symlink_metadata` reports a folder, not a link). Otherwise answer false and
      write nothing.
    - Walk `source` with a pending stack of (from, to) pairs, as `copy_is_complete` does, following no link. Count every
      entry. Answer false past `cap`, or when `cancel` is set (checked before each entry).
    - A source folder:
      - Nothing at the name: create the folder and set the source folder's permissions on it, best effort.
      - A real folder there: go into it.
      - Anything else: false.
    - A source regular file:
      - Nothing at the name: copy it.
      - A regular file (not a link) shorter than the source: replace it. This is the file the interruption cut short.
      - A regular file of the same size: leave it. It has arrived, by `copy_is_complete`'s own test.
      - A longer file, a folder, a link or anything else: false.
    - A source link:
      - Nothing at the name: create a link with the same target text (`std::os::unix::fs::symlink` under
        `#[cfg(unix)]`; on any other host a source link answers false).
      - A link with the same target: leave it.
      - Anything else: false.
    - Any other source kind (fifo, socket, device): false.
    - Copying one file, in order:
      - Open the source.
      - Create a fresh temporary file in the same destination folder, named `.gamelib-copy-<pid>-<serial>`, with
        `create_new(true)`. The serial is a process-wide `AtomicU64`, as `MoveRecord::write` names its temp file.
        `create_new` means it never opens anything that is already there.
      - Copy in chunks of a new `COPY_CHUNK` const (1 MiB), checking `cancel` between chunks.
      - Set the source's permissions and modification time on the open temp file (`File::set_permissions`,
        `File::set_modified`). Each is best effort: a filesystem that cannot hold them (exFAT) must not stop the move,
        just as `mv` does not stop for them.
      - `std::fs::rename` the temp file onto the name. rename replaces the name itself and never writes through a link.
      - On any failure or cancel after the temp file exists, remove that temp file and answer false. It is the only
        path `copy_into` ever removes.
    - Nothing is removed from the source, and nothing at the destination that the source lacks is touched.
    - Reuse `TREE_SIZE_ENTRY_CAP` as the cap, and extend its doc to say the fallback's copy uses it too.

    2. Add `fn copy_into<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool>` to `MoveSpawner`
    after `copy_complete`.
    - Its default body answers false, and the doc says a spawner that cannot copy refuses.
    - `LaunchMover` implements it exactly as its `copy_complete` is implemented: a `CancelOnDrop` over a fresh
      `AtomicBool`, then `tokio::task::spawn_blocking` of `copy_into(&source, &destination, TREE_SIZE_ENTRY_CAP,
      &cancel)`, then `.await.unwrap_or(false)`.
    - `ScriptedMover` answers `!self.incomplete_copy` and touches nothing. Update the docs of that field and of
      `with_incomplete_copy` to say they cover both checks.
    - Do not add a `MoveCall` variant.

    3. In `move_on_unix`'s fallback (the `let Some(flavour) = flavour else {` block), replace the single
    `symlink_metadata(&arrival.host).is_ok()` refusal with three arms on `std::fs::symlink_metadata(&arrival.host)`:
    - `Err` (nothing there): the existing `mv` path, unchanged byte for byte. Same argv `-f <src> <dst>` and the same
      record handling, so the goldens hold.
    - `Ok` of a real folder with `arrival.may_merge(input)`: a new private async fn (for example
      `fill_existing_folder`) that returns `Result<MoveOutcome, StartFailure>` and does these steps in order:
      1. `arrival.record_start(sink)`, returning its refusal if the record cannot be written.
      2. Log Info/Backend `moving command (copy): <path> <path>`.
      3. `spawner.copy_into(install_path, &arrival.host.to_string_lossy())`. If false: call
         `arrival.forget_if_nothing_arrived()`, log Error/Backend
         `Error: the copy stopped before every file arrived; the old folder is kept`, and answer Error
         `COPY_INCOMPLETE`.
      4. `spawner.copy_complete(..)` on the same pair. If false: log Error/Backend
         `Error: the copy does not hold every file; the old folder is kept` (the Windows text), and answer
         `COPY_INCOMPLETE`. Do not forget the record: files arrived.
      5. Log Info `Finished Moving {title}`.
      6. `remove_old_install(spawner, sink, &removal_request(input.guard, input.app_name, install_path, &destination,
         input.new_install_path))`, exactly as the rsync arm builds it.
      7. `arrival.record.complete()`, then `Ok(MoveOutcome::Done { install_path: destination })`.
    - Any other `Ok`: the existing `DESTINATION_OCCUPIED` refusal with category `destination-exists`.

    No log line names a path. Per the Rust shutdown contract, add no child process, no timer and no task beyond the
    existing `spawn_blocking` seam pattern.

    4. Add the `copy_into` forward to `FallbackMover`.

    Run the verify. Only `move_install.rs` and `move_install_real.rs` change. Stage them by path.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && export CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target && set -o pipefail && cargo test -p gamelib-launch --lib -- move_install:: move_record:: 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo test -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cd /Users/graysonmitchell/Projects/GameLib && rustfmt --check --edition 2021 src-tauri/crates/gamelib-launch/src/move_install.rs src-tauri/crates/gamelib-launch/tests/move_install_real.rs && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_install.rs | grep -c 'fn copy_into')" -ge 4 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_install.rs | grep -c 'arrival.record.complete();')" -ge 4 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/move_install.rs | grep -c '"-f".to_string(),')" -ge 1 && test "$(grep -c 'fn mv_refuses_a_folder_that_is_there_even_an_empty_or_recorded_one' src-tauri/crates/gamelib-launch/src/move_install.rs)" -eq 0 && test "$(grep -c 'fn an_interrupted_fallback_move_is_taken_up_again_into_the_folder_it_left' src-tauri/crates/gamelib-launch/tests/move_install_real.rs)" -ge 1</automated>
    What each gate expects:
    - lib tests run, all ok with 0 failed. One test is replaced by one:
      [HEAD=35 EXPECT==35 @ecb88a1668 GUARD MUTATION: dropping the replaced test without its successor gives 34]
    - real tests run: [HEAD=19 EXPECT==20], all ok with 0 failed.
    - rustfmt is clean at HEAD and must stay clean.
    - `fn copy_into` lines outside comments: [HEAD=0 EXPECT>=4] (the pub fn, the trait method, the LaunchMover impl,
      the ScriptedMover impl).
    - `arrival.record.complete();` lines: [HEAD=3 EXPECT>=4]. Read them with `grep -n`: one each in the mv arm, the
      rsync arm, move_on_windows and the new copy fn.
    - mv argv `"-f".to_string(),` lines; the fresh `mv -f` is unchanged:
      [HEAD=1 EXPECT>=1 @ecb88a1668 GUARD MUTATION: rewriting the fresh mv arm's argv removes the line]
    - The old test's name: [HEAD=1 EXPECT==0].
    - The new real test's name: [HEAD=0 EXPECT>=1].

    Prettier is omitted: .rs files have no prettier parser.
  </verify>
  <done>
    The RED commit showed both tests failing with DESTINATION_OCCUPIED. After GREEN:
    - A recorded leftover, or the put-back, is filled in-process and the answer is the destination's path.
    - mv is never handed an existing folder, and a file at the destination is still refused.
    - A stopped copy keeps the source and the record.
    - Every gate above passes.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The fallback also takes an empty folder, re-asks CR-01 before copying, and the copy's refusals are pinned</name>
  <files>src-tauri/crates/gamelib-launch/src/move_install.rs</files>
  <behavior>
    - An unrecorded EMPTY folder at the destination (a fallback move cut off right after `mv` made the folder, whose
      record `forget_if_nothing_arrived` then cleared) answers Done with calls [Probe, Check, Remove] and leaves no
      record.
    - A link at the destination to an empty folder elsewhere answers DESTINATION_OCCUPIED after the probe only, and the
      linked folder stays empty.
    - Called directly, copy_into fills what is missing, replaces a shorter file, leaves a same-size file, keeps a file
      the source lacks, keeps the mode, recreates a link, and leaves no temp file.
    - copy_into stops (false) on each of: a longer file; a folder where the source has a file, and the reverse; a link
      where the source has a file or a folder (writing nothing through it); a link with another target; a destination
      root that is a link; past its cap; when cancelled. Each time the source is untouched.
  </behavior>
  <action>
    RED. Commit as `test(quick-261223-kus): an empty folder left by a cut-off fallback move is refused (RED)`. Extend
    `the_fallback_fills_a_folder_it_may_merge_into_and_never_hands_mv_an_existing_one` with two cases:
    - (v) An unrecorded empty folder at `folders().destination()`: Done, calls [Probe, Check, Remove], and
      `records() == 0`.
    - (vi) `#[cfg(unix)]`: the destination is a symlink to an empty folder elsewhere in the tempdir: `occupied_error()`,
      calls [Probe] only, and the linked folder still empty.

    After Task 1, (v) fails with DESTINATION_OCCUPIED, because `may_merge` is false. (vi) already passes; it guards that
    a link is refused.

    GREEN. Commit as `fix(quick-261223-kus): the mv fallback also copies into an empty folder, and asks CR-01 again
    first`. In the fallback, the real-folder arm stops requiring `may_merge`.
    - For any real folder, it first calls `arrival.refuse_occupied(sink, input)` again and returns that refusal if
      there is one. The rsync probe can take 5 s, and a folder that something else filled in that time must not be
      copied into. The answer is DESTINATION_OCCUPIED with category `destination-occupied`.
    - Only then does it call the copy fn.
    - So the copy runs into exactly what CR-01 allows every mover to write into: an empty folder, the record's own, or
      the put-back.

    GUARD TESTS. Commit as `test(quick-261223-kus): pin the fallback copy's refusals`. Add these unit tests calling
    `copy_into` directly, each with fresh tempdirs, `TREE_SIZE_ENTRY_CAP` and an unset cancel unless stated.
    Build the source and destination with `std::fs` in the test. In every case, assert the source is byte-identical
    afterwards.
    - `copy_into_fills_what_is_missing_replaces_a_cut_off_file_and_leaves_the_rest`.
      - Source: `a.bin` (4096 bytes), `sub/b.txt`, `same.bin` (10 bytes), `run.sh` (0o755), and under
        `#[cfg(unix)]` a link `l` to the relative target `a.bin`.
      - Destination: the first 100 bytes of `a.bin`, a `same.bin` of 10 different bytes, and `theirs.txt`.
      - Assert: the answer is true, `a.bin` is whole, `sub/b.txt` arrived, and `same.bin` still holds its own bytes
        (left, same size). `run.sh` has mode 0o755 & 0o777, `l` links to `a.bin`, and `theirs.txt` is unchanged. No
        `.gamelib-copy-` entry exists anywhere under the destination.
    - `copy_into_stops_where_a_name_is_something_else_and_writes_through_no_link` (`#[cfg(unix)]`). Use a fresh pair per
      case:
      - A longer file at the name: false, its bytes unchanged.
      - A folder where the source has a file: false, the folder kept.
      - A file where the source has a folder: false, the file kept.
      - A link to an outside file where the source has a file: false, still a link, and the outside file's bytes
        unchanged.
      - A link to an outside empty folder where the source has a folder: false, and the outside folder still empty.
      - A link with another target where the source has a link: false.
      - The destination root itself a link to an empty folder: false, and that folder still empty.
    - `copy_into_stops_past_its_cap_or_when_cancelled`:
      - Cap 1 with a two-file source: false.
      - A cancel already set: false, and the destination still empty.

    MUTATION CHECK. Do not commit any of this. Prove the two link guards bite:
    - Make the "link where the source has a file" arm fall through to the replace path, and see the outside-file case
      fail.
    - Make the "link where the source has a folder" arm go into it, and see the outside-folder case fail.
    - Restore both, confirm with `git diff` that nothing of them is left, and record both results in the SUMMARY.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && export CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target && set -o pipefail && cargo test -p gamelib-launch --lib -- move_install:: move_record:: 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo test -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cd /Users/graysonmitchell/Projects/GameLib && rustfmt --check --edition 2021 src-tauri/crates/gamelib-launch/src/move_install.rs && test "$(grep -c 'fn copy_into_stops_where_a_name_is_something_else_and_writes_through_no_link' src-tauri/crates/gamelib-launch/src/move_install.rs)" -ge 1 && test "$(grep -c 'fn copy_into_fills_what_is_missing_replaces_a_cut_off_file_and_leaves_the_rest' src-tauri/crates/gamelib-launch/src/move_install.rs)" -ge 1 && test "$(grep -c 'fn copy_into_stops_past_its_cap_or_when_cancelled' src-tauri/crates/gamelib-launch/src/move_install.rs)" -ge 1 && test -z "$(git status --porcelain -- src-tauri/crates/gamelib-launch/src/move_install.rs)"</automated>
    What each gate expects:
    - lib tests run: [HEAD=35 EXPECT==38], all ok with 0 failed. Task 1 leaves 35; this task adds three guard tests.
    - real tests run: [HEAD=19 EXPECT==20], all ok with 0 failed.
    - rustfmt stays clean.
    - Each of the three guard-test names: [HEAD=0 EXPECT>=1].
    - `git status --porcelain` on move_install.rs is empty. This is intentionally about the uncommitted tree: everything
      is committed, and no mutation is left behind.

    Prettier is omitted: .rs files have no prettier parser.
  </verify>
  <done>
    The RED commit showed (v) failing with DESTINATION_OCCUPIED. After GREEN:
    - An empty folder is filled, a folder filled during the probe is refused, and a link is refused.
    - The three guard tests pass, and both mutation checks were seen failing and then reverted.
  </done>
</task>

<task type="auto">
  <name>Task 3: Docs and the CR-01 delta say what the fallback now does; the final gates</name>
  <files>src-tauri/crates/gamelib-launch/src/move_install.rs, src-tauri/crates/gamelib-launch/tests/move_install_real.rs, src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json</files>
  <action>
    Commit as `docs(quick-261223-kus): the fallback's copy in the mover docs and the CR-01 delta`.

    1. Edit the module header of src-tauri/crates/gamelib-launch/src/move_install.rs:
    - Unix paragraph (lines 13-15): add that when the probe fails and a real folder is at the destination, `mv -f` is
      not run. That folder is filled by [`copy_into`], then [`copy_is_complete`] is checked, then the old folder goes
      through the guarded delete, as on Windows.
    - Line 22: extend `Nothing in this file deletes a path itself.` with `, except the temporary file [`copy_into`]
      made and could not finish.`
    - CR-01 paragraph (lines 47-48): replace the sentence beginning "`mv -f` cannot go on into a folder" with: "`mv -f`
      is only run where nothing is at the destination: into a folder it would put the install inside it
      (`<dst>/<name>`) while `<dst>` is recorded. A folder the check lets through is filled by [`copy_into`] instead,
      and a file or a link there is refused."
    - `source_refusal`'s doc (line 590): add the fallback's copy followed by the delete to its list of movers that take
      the source's files.

    2. In src-tauri/crates/gamelib-launch/tests/move_install_real.rs:
    - Header lines 19-20: say that when rsync is absent, the move runs the `mv -f` branch, or the fallback's copy into a
      folder that is there.
    - In `a_recorded_rsync_move_completes_into_what_it_left`, delete the `if !has_rsync()` skip. Where rsync is absent,
      the copy fallback completes it now.
    - Change its doc to "The same over the real rsync, or the fallback's copy where rsync is absent".

    3. In src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json, edit only the value of
    `move-refuses-an-occupied-destination`. Keep it one line, as the file is written.
    - Find the clause that begins "and `mv -f`", says the fallback turns away every destination that already exists,
      and ends with "(`destination-exists`)". Replace it with "and `mv -f` is only run where nothing is at the
      destination: a file or link there is refused (`destination-exists`), and a folder the check lets through is
      filled by an in-process copy that deletes nothing, after which the old folder goes through `gamelib-safety` once
      the copy holds every file (quick 261223-kus)".
    - Find the record path: `<app folder>/moves-in-progress/` followed by the old one-per-game file name, which has the
      runner and the app but no hash. Replace it with "`<app folder>/moves-in-progress/<runner>-<app>-<hash>.json`,
      one per destination (quick 261223-hqo)".

    Run every gate below last, after this task's edits, which are the plan's last change to any .rs file. Stage the
    three files by path.

    Then write `.planning/quick/261223-kus-make-the-mv-f-move-fallback-resume-an-in/261223-kus-SUMMARY.md`. It MUST
    state:
    - Where the fallback is reached: the evidence lines in the objective.
    - That "records the wrong folder" was already stopped at HEAD by CR-01's refusal, and that it stays unreachable
      because `mv` is never handed an existing folder.
    - The overwrite choice and why: only a shorter regular file, only in a folder the record or the put-back vouches
      for, and a longer file or another kind stops the move.
    - The test counts before and after, and the two mutation-check results.
    - A "Not covered" list for the orchestrator to route:
      - The nesting race between the check and `mv`'s own stat. Closing it needs an in-process rename, which changes the
        golden argv.
      - `.gamelib-copy-*` temp files left in the game folder by a hard kill mid-file. They are not swept, because
        sweeping is a delete.
      - No live run of a real cross-filesystem `mv` interrupted on a Linux machine without rsync. The real-filesystem
        test builds the leftover by hand.

    Do not edit STATE.md or the todo.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && export CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target && set -o pipefail && cargo test -p gamelib-launch --lib -- move_install:: move_record:: 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo test -p gamelib-launch --test move_install_real 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo test -p gamelib-legendary --test golden_move 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo test -p gamelib-gog --test golden_install 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo test -p gamelib-nile --test golden_lifecycle 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && cargo clippy -p gamelib-launch --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|^\s+--> |Finished" | tail -20 && cd /Users/graysonmitchell/Projects/GameLib && rustfmt --check --edition 2021 src-tauri/crates/gamelib-launch/src/move_install.rs src-tauri/crates/gamelib-launch/tests/move_install_real.rs && python3 -c 'import json,sys; json.load(open(sys.argv[1]))' src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json && test "$(grep -c 'so it refuses' src-tauri/crates/gamelib-launch/src/move_install.rs)" -eq 0 && test "$(grep -c 'refuses any existing destination' src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json)" -eq 0 && test "$(grep -c '<runner>-<app>.json' src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json)" -eq 0 && test "$(grep -c 'mv refuses any folder that is there' src-tauri/crates/gamelib-launch/tests/move_install_real.rs)" -eq 0 && test "$(grep -c '261223-kus' src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json)" -ge 1 && test -z "$(git status --porcelain -- src-tauri/crates/gamelib-launch/src/move_install.rs src-tauri/crates/gamelib-launch/tests/move_install_real.rs src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json)" && TOUCHED=$(git log --name-only --format= --grep='quick-261223-kus' ecb88a1668..HEAD) && printf '%s\n' "$TOUCHED" | sort -u</automated>
    What each gate expects:
    - lib tests run: [HEAD=35 EXPECT==38], all ok with 0 failed.
    - real tests run: [HEAD=19 EXPECT==20], all ok with 0 failed. The un-skipped rsync test runs on either path.
    - legendary golden_move run, all ok:
      [HEAD=18 EXPECT==18 @ecb88a1668 GUARD MUTATION: changing the fresh mv argv fails the fall-back-to-mv replays]
    - gog golden_install run, all ok. It replays the darwin no-rsync, probe-timeout and mv-fails cases:
      [HEAD=18 EXPECT==18 @ecb88a1668 GUARD MUTATION: changing the fresh mv argv fails the darwin no-rsync replay]
    - nile golden_lifecycle run, all ok. It replays move-unix-mv for darwin and linux:
      [HEAD=14 EXPECT==14 @ecb88a1668 GUARD MUTATION: changing the fresh mv argv fails the move-unix-mv replays]
    - The gog and nile test builds took about 15 minutes cold at plan time. The gate target is warm now, but allow for
      it (use a long timeout or run in the background).
    - clippy: hqo measured it clean at 739e07cd27. EXPECT no error or warning line, only the Finished line.
      `-D warnings` plus pipefail fail the chain on any warning, and the grep keeps the Finished line so that a clean
      run is not a grep miss.
    - rustfmt stays clean.
    - deltas.json parses. It is prettier-ignored (`--file-info` reports `"ignored": true`), so there is no prettier
      check.
    - `so it refuses` in move_install.rs: [HEAD=1 EXPECT==0]. This is a doc-text gate, so comments are deliberately not
      filtered.
    - The old mv clause in the delta: [HEAD=1 EXPECT==0].
    - The hash-less record name in the delta: [HEAD=1 EXPECT==0].
    - The old skip message in the real tests: [HEAD=1 EXPECT==0].
    - `261223-kus` in the delta: [HEAD=0 EXPECT>=1].
    - `git status --porcelain` on the three files is empty. This is intentionally about the uncommitted tree:
      everything is committed.
    - The git log (its status captured before the pipe) lists only the three files_modified, plus paths under this quick
      task's own `.planning` folder if they are committed under the tag.

    Prettier is omitted for the .rs files (no parser) and for the ignored .json and .planning paths.
  </verify>
  <done>
    - The docs and the delta match the code, and the rsync-only skip is gone.
    - Every test target, clippy and rustfmt are clean after the last change.
    - The SUMMARY records the reachability evidence, the overwrite choice and the not-covered list.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| destination folder -> mover | What is at the destination (a leftover, a user's files, a planted link) is untrusted. Only GameLib's own record, in the app data folder, vouches for it. |
| mover -> source folder | The source's files are taken. Only gamelib-safety may delete them, and only after the copy is checked complete. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-kus-01 | Tampering | copy_into | high | mitigate | Never follows a destination link. The root must be a real folder. Each file is written to a fresh `create_new` temp file and renamed onto the name, and rename replaces the name, not its target. A link or another kind at a name stops the copy. Pinned by the guard tests and two mutation checks. |
| T-kus-02 | Tampering | copy_into | high | mitigate | The copy only goes into what CR-01 lets every mover write into (empty, the record's, or the put-back), asked again after the probe. Only a shorter regular file is replaced. A longer one stops the copy. Nothing the source lacks is touched. |
| T-kus-03 | Denial of Service (data loss) | fallback copy branch | critical | mitigate | Nothing is deleted from the source by the copy. The old folder goes only through gamelib-safety (D-30), after `copy_complete`. A stopped copy answers COPY_INCOMPLETE and keeps the source and the record. |
| T-kus-04 | Denial of Service | LaunchMover::copy_into | medium | mitigate | Bounded by TREE_SIZE_ENTRY_CAP. CancelOnDrop stops the copy within one entry or one 1 MiB chunk, so exit is not held. Uses the existing spawn_blocking seam, with no child process or timer. |
| T-kus-05 | Information Disclosure | log lines | low | mitigate | Fixed texts only, with `<path>` placeholders. No OS error text is logged. |
| T-kus-06 | Tampering | fresh `mv -f` | low | accept | A folder created at the destination in the instant between the check and mv's stat would nest the install. Closing that needs an in-process rename that changes the golden argv. It is listed in the SUMMARY for routing. |
| T-kus-SC | Tampering | npm/pip/cargo installs | low | accept | No package installs. Only std and already-locked dependencies are used. |
</threat_model>

<verification>
- `cargo test -p gamelib-launch --lib -- move_install:: move_record::`: ok, 0 failed, 38 run (35 at HEAD).
- `--test move_install_real`: ok, 0 failed, 20 run (19 at HEAD).
- legendary golden_move (18), gog golden_install (18) and nile golden_lifecycle (14) are unchanged and all ok.
- clippy `-p gamelib-launch --all-targets -D warnings` is clean, and rustfmt is clean on both .rs files.
- RED commits precede the fix commits of Tasks 1 and 2, and each showed its failure for the stated reason.
</verification>

<success_criteria>
- A repeat of an interrupted fallback move completes into the folder it left. The answer and the library record that
  folder, the files are in it and not nested, and the old folder and the record are gone.
- An empty folder and the put-back also complete on the fallback.
- An unrecorded occupied folder, a file and a link at the destination are refused, and nothing is written through a
  link.
- The fresh fallback's `mv -f <src> <dst>` is unchanged, and the goldens are unchanged.
</success_criteria>

<output>
Create `.planning/quick/261223-kus-make-the-mv-f-move-fallback-resume-an-in/261223-kus-SUMMARY.md` when done.
</output>
