---
phase: quick-261229-c3i
plan: 01
subsystem: shortcuts, runner-logs
tags: [windows, gog, legendary, nile, logging, privacy]
status: complete
completed: 2026-12-29
commits: 3
plan_head_before: 7c202d4db9
plan_head_after: 989b9e94c4
key-files:
  created:
    - src-tauri/crates/gamelib-launch/src/runner/runner_log.rs
    - src-tauri/crates/gamelib-launch/tests/runner_log.rs
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/windows/icon.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/src/runner/redact.rs
    - src-tauri/crates/gamelib-legendary/src/runner.rs
    - src-tauri/crates/gamelib-nile/src/runner.rs
    - src-tauri/src/legendary_dispatch.rs
    - src-tauri/src/nile_dispatch.rs
decisions:
  - The runner logs hold no CLI output, only the command line, the game log's name and how the run ended.
  - --save-path is redacted whole in every command-line form.
---

# Quick 261229-c3i: GOG shortcut icon and the Epic and Amazon runner logs

A GOG game's Windows shortcut now takes `goggame-<id>.ico` first, and `legendary.log` and `nile.log` are written
again, with no CLI output in them.

## Commits

| Task | Commit     | What                                                                              |
| ---- | ---------- | --------------------------------------------------------------------------------- |
| 1    | 6e52c726a8 | The GOG `.ico` is the first link of the Windows icon chain                        |
| 2    | c077903e79 | `RunnerLogSink`, `--save-path` redacted, the home folder written `~`              |
| 3    | 989b9e94c4 | Both store seams write their runner log; both boots claim the rotation beforehand |

## Stated cost

A failed `status`, `list`, `info`, sign-in, save sync or uninstall shows only its exit code in the runner log, not
the tool's own message. Installs, updates, repairs, imports and verbose launches keep their output in their
per-game logs.

## Results

| Check                                                                        | Result              |
| ---------------------------------------------------------------------------- | ------------------- |
| `cargo test -p gamelib-shortcuts`                                            | 291 passed, 0 failed |
| `cargo test -p gamelib-launch`                                               | 632 passed, 0 failed |
| `cargo test -p gamelib-legendary -p gamelib-nile`                            | 736 passed, 0 failed |
| `gamelib-shell` (legendary, nile, gog dispatch and shortcuts_native filters) | 104 passed, 0 failed |
| jest source gates that read these files (4 suites)                           | 345 passed          |
| clippy `-D warnings`, host: shortcuts, launch, legendary, nile               | clean               |
| clippy `-D warnings`, windows-gnu: shortcuts, launch                         | clean               |
| clippy, shell, host (before and after the edits)                             | no warnings         |
| clippy, shell, windows-gnu                                                   | builds; 4 `dead_code` warnings, none in the two dispatch files |
| `cargo fmt --all -- --check`, prettier on `deltas.json`                      | clean               |

The only fixture changed is `golden/redaction/deltas.json`. New tests were seen to fail before each fix; the cases
that prove something stays as before (another store's icon, disabled logs) passed already.

**One check does not pass:** clippy `-D warnings` for windows-gnu over legendary and nile stops on
`gamelib-legendary/tests/third_party.rs:117` (`names_in_config_dir` is never used). That file is not changed by
this item. With `--keep-going` it is the only error. Not fixed here.

## Deviations from the plan

- `CARGO_TARGET_DIR` was `/private/tmp/b2-target-c3i`, as the dispatcher asked, not the plan's `~/.cache` paths.
- Setup: `pnpm exec vite build` refused to run (its `public/bin` population guard), so the gitignored `build/`
  folder was copied from a helper worktree and `build/renderer/index.html` is a one-line placeholder. The shell
  tests and clippy ran against that.
- The nile planted-literal test proves the stub printed its text through the caller's sink, not the run's result:
  a failed run's result holds no output.
- "A run with a game log names it" is tested with the repair op rather than an install.
- A game run that ends with no exit status writes `Command ended with no exit code`, so no code is claimed.
- The boot rotation tests also assert that the claim is made on the caller's thread, so they cannot pass by luck.

No file outside `files_modified` was changed.

## Not covered

Wine command lines in `gamelib.log` still use `reduce_part` (the plan keeps it for `wine_command.rs`), so a wine
argument that is the home folder itself would still show the account name there.

## Live checks still open

None blocks the merge.

**Windows**

1. Remove Balrum's desktop and Start menu shortcuts and add them again. Both show Balrum's icon, and Properties
   names `goggame-1769415595.ico` (the proof if Explorer's icon cache shows the old picture). Bloody Hell keeps its
   own icon.
2. Start GameLib signed in to Epic and Amazon. `%LOCALAPPDATA%\GameLib\logs\runners\legendary.log` and `nile.log`
   have today's date and hold command lines with how each run ended; the previous files are `.old`.
3. Verify and Repair a small Epic game: `legendary.log` gets the command line,
   `Output: games/<app>_legendary/repair.log` and the end.
4. Sync an Epic game's saves by hand: `legendary.log` and `gamelib.log` show `--save-path <redacted>`.
5. Sign out of Amazon and in again. `nile.log` holds no Amazon first name, `Atna` or `Atnr`; `legendary.log` holds
   no Epic name and no Windows account name.

**macOS**

1. Step 2 above, with `~/Library/Logs/GameLib/runners/`.
2. Launch an Epic game: `legendary.log` gets the launch line with `args=<redacted N>` and no game output.

**Linux**

1. Step 2 above, in the `runners` folder beside `gamelib.log`.

## Self-Check: PASSED

Both created files exist and the three commits are ancestors of HEAD.
