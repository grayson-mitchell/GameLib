---
phase: quick-261231-fqv
plan: 01
subsystem: steamlaunch
status: complete
tags: [rust, steam, restart, launch-watch]
requires:
  - 'quick 261230-tdo: the `.owed` file and its checked read'
  - "quick 261230-v58: the watch reads Steam's game log"
provides:
  - "a `.followed` record of a running Steam game: appId and stamped pids"
  - 'a boot step that follows a proven game again'
affects: [gamelib-launch, gamelib-steamlaunch]
key-files:
  created:
    - src-tauri/crates/gamelib-launch/src/game/followed.rs
    - src-tauri/crates/gamelib-steamlaunch/src/resume.rs
  modified:
    - src-tauri/crates/gamelib-launch/src/game/owed.rs
    - src-tauri/crates/gamelib-launch/src/game/mod.rs
    - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
    - src-tauri/crates/gamelib-steamlaunch/src/steam_log.rs
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
    - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
    - src-tauri/crates/gamelib-steamlaunch/src/scripts.rs
    - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
    - src-tauri/crates/gamelib-launch/tests/readopt.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs
decisions:
  - 'The plan decisions D-01 to D-07 were implemented as written'
metrics:
  tasks: 3
  completed: 2026-12-31
actuals:
  tokens: 19551
  tasks: 3
  commits: 5
commits: 5
plan_head_before: 97d188e7ef9cb275a9230a929cb80c64fa84daac
plan_head_after: 47627b932a00399075c4e349905b3a6eb54cde32
---

# Quick 261231-fqv: A followed or watched game is Playing again after a restart

A watch or follow that sees its game up now writes `<appFolder>/launches/steam-<appId>-<hash>.followed`
(appId and pids with start stamps, no path). The boot pass follows a game again when a recorded process
still has its recorded stamp, and removes the record otherwise. A launch without Steam writes the record
when it starts (D-07). Stop reaches what it reached before. Nothing signals a recorded pid.

## Commits

| Task | Commit       | Kind | What                                                            |
| ---- | ------------ | ---- | --------------------------------------------------------------- |
| 1    | `6fdf8e04dc` | test | a followed game is Playing again after a restart (failing)      |
| 1    | `386949dbb4` | feat | the record, the registry's ownership, the resumed follow, boot  |
| 2    | `8ed15b27c0` | test | the other ways in and out (failing)                             |
| 2    | `0f78241863` | feat | log pids, the Steam watches, D-07, quit                         |
| 3    | `47627b932a` | test | what a record must never do, module docs                        |

## Results

- `cargo test -p gamelib-launch -p gamelib-steamlaunch`: 55 suites, 1179 passed, 0 failed.
- `cargo +1.99.1 clippy ... --all-targets -- -D warnings`: clean.
- `cargo clippy ... --target x86_64-pc-windows-gnu -- -D warnings` (extra, default toolchain): clean.
- `cargo fmt --check` on both crates: clean.
- `npx jest --selectProjects Meta ... rustSourceRules.test.ts`: 102 passed.
- Six repeats of the four suites with timed threads (lib, `launch_handoff`, `direct_hosts`,
  `golden_launch_watch`): all passed.
- `src-tauri/src`, the golden fixtures and `Cargo.lock` are unchanged against the merge base.
- Not run: a Linux cross check (no cross C compiler on this machine) and the live check below.
- Prettier was not checked: it has no parser for Rust, and this file is in an ignored folder.

## TDD notes

Tasks 1 and 2 each have a failing-test commit and then the implementation. These passed before their
implementation, because Task 1 had already done them right:

- Task 2: the record keeping the open launcher while the game runs, the record beside a running watch, both
  Stop cases, the watch registered before the resume, the Play that joins a resumed follow, the registry
  owner unit test and the poller hand-back replay.
- Task 3: all six tests passed at once. There is no `feat` commit for Task 3.

## Deviations from Plan

1. **[Rule 3] The golden watch world's `stamp_of` changed** (`golden_launch_watch.rs`). Outside a probe it
   answered for every pid, so the record still named pid 42 after the successor scan. It now answers for
   the pids the last listing printed. All 23 recorded cases replay as before.
2. **A third registry method, `forget_unproven`**, beside `keep` and `forget`. The check "this start wrote a
   record for the app" and the removal of an unproven one happen under one lock.
3. **"When no follow could start" is only partly tested.** The `AlreadyWatching` answer is tested (the record
   stays with the other watch and goes when it ends). The `NotStarted` answer needs a failed thread spawn,
   which no test can force; the `forget` call is there.
4. **`#[cfg(unix)]` on the new helper and import in `direct_hosts.rs`**, so they are not unused on Windows.
5. **`pnpm install --frozen-lockfile`** ran in the worktree for the jest gate, as the plan expected.
6. STATE.md, ROADMAP.md and the todo were not touched, as instructed.

## The todo's wrong assumption

The todo assumed a launch record exists for a game whose own first process still runs. A launch without Steam
writes no launch record at all (`record_game_spawn` needs a funnel session), so such a game was lost too.
The `.followed` record covers it (D-07).

## Known limits

- Stop with only the launcher open signals nothing and ends Playing, as before a restart.
- When every recorded process ended while GameLib was closed and the game runs on in a new one, it is not
  found.
- A Windows game under Proton started without Steam is not found.

## Observation, not changed

A Play that joins a resumed follow gets no second `playing`, the same as for the other follows. A posix watch
of a Steam launch sends it again. The page shows Stop while a game is Playing, so only a link reaches this.

## Live check (passed 2026-12-31 on macOS)

The todo stays pending (`ready: live-gate`). macOS, a restarted `pnpm tauri:dev`:

1. Stellaris with "Launch without Steam" on, launcher left open. Force quit GameLib and start it again:
   Playing. Close the launcher: Play.
2. A Mac game started through Steam: force quit GameLib and start it again: Playing. Stop ends the game.
3. The same with Stellaris through Steam and only its launcher open: Playing, then Play once it is closed.
4. An ordinary game with "Launch without Steam" on (D-07): Playing after the restart, and Play when it is quit.
5. Close a game while GameLib is closed, then start GameLib: Play, with no flicker of Playing.

`gamelib.log` says after the start how many games were followed again. After the merge, run
`graphify update .`.

## Self-Check: PASSED

- Both created source files and the five commits exist on `worktree-agent-a5abf04e69c8d1a1d`.
