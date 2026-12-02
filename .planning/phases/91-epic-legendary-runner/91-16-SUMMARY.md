---
phase: 91-epic-legendary-runner
plan: 16
subsystem: testing
tags: [legendary, epic, rust, move-install, rsync, robocopy, gamelib-safety, d-30, golden-move]

requires:
  - phase: 91-15
    provides: library::change_install_path, the remaining flow ops and the scripted-runner replay rig
  - phase: 91-09
    provides: golden/move (18 cases)
provides:
  - "gamelib-launch/src/move_install.rs: the runner-agnostic install mover (move_on_unix, move_on_windows, the MoveSpawner and MoveSink seams, the rsync and robocopy progress parsers, LaunchMover over gamelib-proc and gamelib-safety, a scripted mover under the testing feature) that 92's gog and nile reuse"
  - "gamelib-legendary game::move_install and op legendary_move_install { appName, newInstallPath } (CLI_ONLY_OPS), the mover seam on LegendaryCtx"
  - "tests/golden_move.rs (the 18 golden/move cases) and golden/move/deltas.json (move-old-folder-delete-through-safety plus three more)"
  - "tests/move_install_real.rs: a real temp tree moved with the system rsync, the safety delete proved on real files and a real symlink"
  - "four todos with the three triage keys"
affects: [91-17, 91-18, 91-20, 91.1, 92]

actuals:
  tokens: 63500
  tasks: 2
  commits: 2
plan_head_before: 7e0589d6fb195ede9f3f5a729161afe2d02657f6
plan_head_after: 3c3a1642f6548dac1bbbc0c4df63ae164fa4815c

tech-stack:
  added: []
  patterns:
    - "a runner-agnostic mover takes two seams: a spawner (probe, observed spawn, check_removal, remove_tree) and a sink (log lines, renderer messages); the runner crate holds the production spawner in its context and a test replaces it"
    - "a TS `rm -rf` in a golden is replayed as the safety check and the safety removal of one request, in place, under a named delta; a failed-and-ignored rm is a failed removal that Rust logs as one fixed warning"
    - "a log line that would carry a folder the caller named carries <path> (longest folder first); the answer the op returns keeps the original text"

key-files:
  created:
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
    - src-tauri/crates/gamelib-legendary/src/game/move_install.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_move.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
    - .planning/todos/pending/2026-12-02-move-install-old-folder-delete-cannot-see-other-stores-installs.md
    - .planning/todos/pending/2026-12-02-move-install-robocopy-exit-code-read-inverted.md
    - .planning/todos/pending/2026-12-02-move-install-robocopy-mir-purges-the-destination.md
    - .planning/todos/pending/2026-12-02-move-install-first-log-uses-the-gog-prefix-and-the-path-is-recorded-after-the-move.md
  modified:
    - src-tauri/crates/gamelib-launch/Cargo.toml
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/game/mod.rs
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
    - src-tauri/Cargo.lock

key-decisions:
  - "The mover lives in gamelib-launch and knows no runner: the caller passes the title, the recorded install path, the folder the user chose and a RemovalGuard (its own key, the known installs, protected roots, an optional trust root); the mover adds the destination and the chosen folder as protected roots itself"
  - "The seam holds check_removal and remove_tree separately, so the replay can see the check then the removal and a refusal can be scripted; production runs both on the blocking pool"
  - "gamelib-launch re-exports Tri, Known, Outcome and Reason so gamelib-legendary needs no gamelib-safety dependency of its own"
  - "The first log line keeps the GOG prefix and the answer is done or error exactly as the TS (copied quirks, filed as a todo); robocopy's inverted exit code and /MIR purge are copied (D-15, todos)"
  - "Any delete that is not a removal (a refusal, an Unknown, a failure) is one Backend warning 'Left the old install folder in place: <reason category>' and the move still answers done"

patterns-established:
  - "Pattern: planted-mismatch checks per comparison (12 edits on the tracer, 7 on the other branches), then source mutations to prove the replay can fail (an rsync exit-code test flipped: caught; the colon rule of the file-name test: not seen by the goldens, so a unit test pins it)"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "legendary_move_install replays the 18 golden/move cases: the rsync probe (rsync --version, 5000 ms), the rsync argv per flavour with --remove-source-files, mv -f as the fallback for a probe that failed, timed out or could not start, the per-chunk progress into moving messages (percent, eta, bytes through the filesize formatter, file), the Finished Moving and Error lines, robocopy /MOVE /MIR /NJH /NJS /NDL with its percent and file parse and its inverted logging, the legendary move --skip-move call and the library state, all equal to the TS except what the four deltas name"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_move.rs ('golden move: compared 18 floor 18'; planted mismatches in 12 parts of the tracer and 7 other branches fail the replay)"
        status: pass
    human_judgment: false
  - id: D2
    description: "D-30: the old folder is removed through gamelib-safety (check_removal then remove_tree over one game-install request), never rm -rf or remove_dir_all in the mover; each TS rm -rf is replayed as the safety check and removal, a failed rm as one fixed warning"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "golden_move.rs#tracer_moves_with_gnu_rsync_and_removes_the_old_folder_through_safety (calls are rsync probe, rsync, check, remove; no rm spawned); #a_refused_or_unknown_safety_verdict_leaves_the_old_folder_and_the_move_is_done; grep -vE '^\\s*//' move_install.rs | grep -cE 'remove_dir_all|\"rm\"' prints 0"
        status: pass
    human_judgment: false
  - id: D3
    description: "T-91-36: on a real tree the move leaves the files at the destination, the old folder gone, a symlink's target untouched; the safety delete unlinks a symlink inside the old folder without following it; a path outside its trust root, a protected path, a nested install, an unreadable install list and a relative path are refused and nothing is deleted"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-launch/tests/move_install_real.rs (5 tests on this Mac with the system openrsync; a failed move keeps the old folder; a refused delete after a real move leaves the skeleton and one warning)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The mover's progress parsers and the unix and windows moves hold on their own: a gnu and an openrsync chunk, a file-name line, a line with a colon and no percent, a robocopy percent and file chunk, scrub order, a missing or nameless install path, a good rsync, a refused delete, a failed rsync, a failing probe, a robocopy exit of any code"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-launch --lib move_install (12 passed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "The ops refuse arguments that would misdirect the move with the fixed legendary_move_install:bad-args before anything runs; a program that could not be started answers legendary_move_install:could-not-start and changes nothing"
    verification:
      - kind: unit
        ref: "golden_move.rs#the_op_refuses_arguments_that_would_misdirect_the_move (7 refusals, mover and runner calls empty); #a_program_that_cannot_be_started_is_a_fixed_error_and_changes_nothing"
        status: pass
    human_judgment: false
  - id: D6
    description: "D-15 and D-30: the copied quirks and the delete's blind spot are filed as todos with the three triage keys"
    verification:
      - kind: unit
        ref: ".planning/todos/todo-frontmatter-gate.py via pnpm planning-gates (12/12)"
        status: pass
    human_judgment: false
  - id: D7
    description: "A real move through the crate op with the real legendary (CI never runs it, D-28), the robocopy exit codes and /MIR purge on a real Windows host, and openrsync's --progress output on a large transfer are not exercised: the goldens' progress output is synthetic"
    verification: []
    human_judgment: true
    rationale: "The replay is scripted and the real-tree test runs the system rsync on a small tree. The robocopy facts and a live move through the app belong to the Phase 99 Windows live check and the phase's human UAT."

duration: "about 17 min by the machine clock (start 17:50:38+13:00, last task commit 18:06:21+13:00, SUMMARY after)"
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 16: Move-install as a shared mover with a safety-guarded delete Summary

The install move is a Rust mover in `gamelib-launch` (rsync with an openrsync/GNU probe and an `mv -f` fallback, robocopy on Windows, `moving` progress parsed per chunk) with `legendary_move_install` over it, replaying all 18 `golden/move` cases; the old folder now goes through `gamelib-safety` instead of `rm -rf` (D-30).

## Accomplishments

- Tracer: one gnu rsync move through `legendary_move_install` equals its golden case end to end (the probe, the rsync argv, three `progressUpdate` messages, the logs, the `move --skip-move` call, the library state), with the old folder's delete as the safety check and the safety removal of one `game-install` request. The tracer's `<verify>` was re-run end to end before expansion (tracer verified end-to-end, expanding).
- `gamelib-launch::move_install`: `move_on_unix` and `move_on_windows`, `MoveSpawner` (probe, observed spawn, check_removal, remove_tree) and `MoveSink` (logs, renderer messages) seams, `LaunchMover` (spawn-async port over gamelib-proc Helper children, deletes on the blocking pool), `ScriptedMover` under `testing`, and the parsers: the rsync per-chunk read (every line, file-name rule, `bytes` through the TS file-size formatter, the leading-whitespace quirk kept) and the robocopy percent and file read.
- The delete: only an exit code of exactly 0 gets that far; the request protects the user's home, the app folder, the destination and the folder the user chose, and lists the legendary installs as the known ones (the title's own excluded); a refusal, an `Unknown` or a failed removal is one `Backend` warning naming the reason category and the move is still done.
- `golden_move.rs`: 9 tests (the 18 cases at a floor constant, 19 planted mismatches, a refused or unknown verdict, a program that cannot start, argument refusals, the delta file). `golden/move/deltas.json` records `move-old-folder-delete-through-safety` (D-30) and three more.
- `move_install_real.rs`: five real-tree tests on this Mac with the system openrsync (the move, the symlink unlink, the refusal table, a refused delete after a real move, a failed move).
- Four todos: the D-30 blind spot (other stores' installs), robocopy's inverted exit code, `/MIR` purging the destination, the GOG-prefixed first line and the path recorded after the move.

## Task Commits

1. Task 1 (tracer): `a6e0a61fb` feat(91-16): tracer, legendary_move_install through the shared mover with the old folder's delete through gamelib-safety
2. Task 2: `3c3a1642f` test(91-16): the real-tree move test, and the D-30, robocopy and first-log todos

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The scaffold test pins the op list**
- **Found during:** Task 1 (full `cargo test -p gamelib-legendary`)
- **Issue:** `tests/scaffold.rs` asserts `CLI_ONLY_OPS` exactly; the new op made it fail.
- **Fix:** added `legendary_move_install` between `legendary_list_updateable` and `legendary_refresh`.
- **Files modified:** src-tauri/crates/gamelib-legendary/tests/scaffold.rs
- **Commit:** a6e0a61fb

**2. [Rule 2 - Missing critical functionality] A nameless install path moved a filesystem root**
- **Found during:** Task 1 (designing the destination)
- **Issue:** the TS destination is `join(newInstallPath, basename(install_path))`; for `/` or a path ending in `..` the basename is empty and rsync would move the whole root into the chosen folder with `--remove-source-files`.
- **Fix:** such a path answers the TS "No install path found" before anything runs; recorded as the delta `move-folder-without-a-name-is-no-install-path`; a unit test pins it.
- **Files modified:** src-tauri/crates/gamelib-launch/src/move_install.rs
- **Commit:** a6e0a61fb

**3. [Rule 3 - Blocking] A `regex` dependency for gamelib-launch**
- **Found during:** Task 1
- **Issue:** the plan names the gamelib-safety dependency only; the progress parsers port JS regexes (`^\s+(\d+)`, `(\d+)(?:\.\d+)?%`, `([\w.:\\]+)$`) and hand-written scanners risk drifting.
- **Fix:** `regex` with `default-features = false` and `["std", "perf"]`, the version and features gamelib-legendary already locks (a new edge in `Cargo.lock`, no new crate; `cargoFeatures.test.ts` passes).
- **Files modified:** src-tauri/crates/gamelib-launch/Cargo.toml, src-tauri/Cargo.lock
- **Commit:** a6e0a61fb

### Additions beyond the plan's file list

- `gamelib-legendary` `ctx.rs` (the mover seam and `with_mover`), `game/mod.rs` (`GameView.install_path`) and the extra deltas (`move-logs-name-no-path`, `move-start-failure-text`, `move-folder-without-a-name-is-no-install-path`): the plan's file list named `lib.rs`, `game/mod.rs` and `game/move_install.rs`; the context seam is how the scripted mover reaches the op, as 91-14's installer seam does.
- A fourth todo (the GOG-prefixed first line and the path recorded after the move) beyond the three the plan names: the 91-09 oracle listed both as recorded quirks.

## Auth gates

None.

## Known Stubs

None.

## Issues Encountered

- `golden_cases` of the testing module lists every `*.json` but `MANIFEST.json`, so `golden/move/deltas.json` would be read as a case by it; `golden_move.rs` lists cases by the `move--` prefix, as the flows replays do. The TS harness already skips `deltas.json` when it counts cases.
- The move oracle (`move.oracle.test.ts`) does not mirror `deltas.json` (the flows oracle does, through `DELTAS` and `recordDelta`); the move deltas are written by hand and the replay asserts their keys. Adding the mirror to the TS oracle is optional and outside this plan's files.
- `legendary_launch_options` still answers `install-info-not-cached` for an uncached title (91-13 and 91-14 flagged it, asking whether 91-16 owns it): it does not; no plan from 91-16 to 91-20 lists it, so it remains an open item for whoever ports the launch flow.

## Deferred Issues

None from this plan. `cargo fmt` was run only over this plan's own files with `rustfmt` (never the whole crate, which would rewrite the generated `ipc_contract.rs`); `cargo fmt --check -p gamelib-launch -p gamelib-legendary` is clean.

## Threat Flags

None. The only deletion GameLib performs in this port is the guarded one (T-91-36, mitigated and tested); the `/MIR` purge is the accepted T-91-37 (todo).

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-launch/src/move_install.rs
- FOUND: src-tauri/crates/gamelib-launch/tests/move_install_real.rs
- FOUND: src-tauri/crates/gamelib-legendary/src/game/move_install.rs
- FOUND: src-tauri/crates/gamelib-legendary/tests/golden_move.rs
- FOUND: src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
- FOUND: a6e0a61fb, 3c3a1642f
