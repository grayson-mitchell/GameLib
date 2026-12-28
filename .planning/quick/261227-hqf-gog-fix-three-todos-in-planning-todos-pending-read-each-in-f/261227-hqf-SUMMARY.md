---
phase: quick-261227-hqf
plan: 01
status: complete
completed: 2026-12-27
requirements: [QUICK-261227-hqf]
commits: 3
plan_head_before: 0b136719465caa28b076599e5f43236467e20734
plan_head_after: 03c00117c4e13a5de84e4acee9294c364a992f23
actuals:
  tokens: 33000
  tasks: 3
  commits: 3
key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/game/own_folder.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
    - src-tauri/crates/gamelib-launch/src/runner/redact.rs
    - src-tauri/crates/gamelib-gog/src/launch/comet.rs
    - src-tauri/crates/gamelib-gog/src/game/mod.rs
    - src-tauri/crates/gamelib-gog/src/game/move_install.rs
    - src-tauri/crates/gamelib-app/src/game.rs
    - src-tauri/src/gog_dispatch.rs
key-decisions:
  - "A GOG token's lifetime starts at the smaller of loginTime and the fetch; a token fetched in its last minute is kept to its end"
  - "The `game` marker place counts only for a Linux build, so a game folder named or renamed `game` never makes its parent the game's"
---

# Quick 261227-hqf: GOG token expiry, account in the log, changed install path

A GOG token now ends at its own expiry, Comet's account flags and the drift warning no longer put the account in a log,
and "Set install folder" records a GOG game's path, only for a folder shown to be the game's own.

## Commits

| Task | Commit       | Subject                                        |
| ---- | ------------ | ---------------------------------------------- |
| 1    | `9eba3efc39` | count a GOG token's lifetime from its own start |
| 2    | `eb80fd0988` | keep the GOG user name and id out of the logs  |
| 3    | `03c00117c4` | record a changed GOG install path              |

The files changed are the 23 in `files_modified`. No recorded case, `vectors.json` or MANIFEST changed.

## Deviations from the plan

1. **[Rule 2] The own-folder guard is tighter than the plan's.** As written, the `game` marker place was looked in for every
   build, so a Windows or Mac game folder named or renamed `game` let the folder above it be recorded, which uninstall would
   delete whole. `is_own_folder` takes a fifth argument, `linux_build`, and looks in `game` only for a Linux build whose
   library folder name is not `game`. An op test for the renamed case failed before the change. Cost: a Linux game whose
   folder is literally called `game` and has no other marker would be refused.
2. **[Rule 2] A shell routing test the plan did not ask for** (`gog_dispatch_a_changed_install_path_reaches_the_crate`).
   The plan's shell tests passed with no shell arm at all (an unknown op answers the same bad-args text), so nothing showed
   that a valid call reached the crate. This one failed until the arm was added.
3. The `SENSITIVE_ENV_WORDS` doc held no count of eight flags, so only the module doc, the constant's doc, the golden
   test comment and `comet.rs` needed correcting.
4. Extra tests: the refusal-rejects-through-the-flow test now covers GOG, `redact.rs` has a test for the two new flags, and
   the Comet secrets list is a small function (`comet_secrets`) so that it can be tested.
5. The `own_folder.rs` unit tests were written together with the function, so they have no failing run of their own. The op
   tests did fail first, and skipping the check fails 6 of them.
6. The task 3 commit was amended once (local, unpushed) to add the install `deltas.json` reason that had been left out.

## Verification

| Command                                                                                  | Result                              |
| ---------------------------------------------------------------------------------------- | ----------------------------------- |
| `cargo test --locked -p gamelib-gog -p gamelib-launch -p gamelib-app`                    | exit 0, 1409 passed, 0 failed       |
| `cargo test --locked -p gamelib-gog --test golden_install` (after the `deltas.json` edit) | exit 0, 21 passed                   |
| `cargo test --locked --bin gamelib-shell -- game_native gog_dispatch inprocess_args`     | exit 0, 102 passed                  |
| `cargo test --locked -p gamelib-legendary -p gamelib-nile -p gamelib-downloads`          | exit 0, 808 passed, 0 failed        |
| `cargo fmt --all -- --check`                                                             | exit 0                              |
| `cargo +1.99.1 clippy --workspace --all-targets` then `meta/clippyRatchet.cjs --list`    | `PASS (darwin, toolchain 1.99.1)`   |
| `pnpm exec jest` on 7 `meta/__tests__` gates that read Rust sources                      | 7 suites, 498 passed                |
| Op skips the own-folder check (temporary edit)                                           | 6 op tests fail, the parent's among them |
| `record_install_path` ignores `write_installed` (temporary edit)                         | the op test and the move test fail  |

Not run: the Windows and Linux legs (tests and clippy ceilings), the whole `cargo test --workspace`, the whole jest suite,
and `graphify update` (this worktree has no `graphify-out/`). The unit and op tests for a filesystem root are unix-only in
the op test: on Windows a drive root is answered `bad-args`, because `lexical_check` trims `C:\` to `C:`.

## Limits that stay

- A call made in a GOG token's last seconds can still reach GOG after the end and get one 401; `gogdl` cannot renew early.
- The folder check accepts a folder with no GOG file at all that bears exactly the game's folder name but holds something
  else (a hand-made backup, or one with the game two levels down). Files a user keeps inside the game's own folder are
  deleted by uninstall, as with an imported game.

## Owed live checks (none were run)

- **macOS or Windows (one is enough):** stay signed in to GOG with GameLib open for more than two hours. `gamelib.log` has no
  `Failed to set gog presence Request failed with status code 401` blocks. One single line right at an expiry is the known
  limit.
- **macOS, Windows, Linux:** launch and quit a GOG game with Comet on. The `Running command` and `Abort command` lines show
  `<redacted>` after `--user-id` and `--username`.
- **Windows, Linux:** move an installed GOG game's folder by hand, then use "Wrong folder?" on the Install tab and pick the
  game's own folder. The page shows the new path, it survives a restart, and the game launches.
- **Windows, Linux:** pick the folder above the game's instead. The Location row says it could not set the install folder,
  the old path stays, and `gamelib.log` has `gog_change_install_path:not-the-game-folder`. Do not uninstall to test this.
- **Linux:** one of the two games is a native Linux build, so the `gameinfo` marker is seen on a real install.
- **macOS:** the same with a Mac GOG game, picking the folder that contains the `.app`; GameLib adds the folder name. A
  folder that does not contain it is refused.

## Self-Check: PASSED

`own_folder.rs` exists, the three commits are ancestors of HEAD, and the worktree holds no uncommitted change besides this
file's directory.

## Gap closure after the first verification

Commits `ef63319e3f`, `d4a448867e`, `357f5ae050`.

- A picked folder is recorded only when it holds this game's GOG file, every other GOG file in it is one of the game's
  DLC (`rootGameId`), and no direct subfolder holds a GOG file. A symlink or junction is refused. A Linux build with the
  old short `gameinfo` still needs GOG's folder name.
- A Windows or Mac folder without this game's GOG file is now always refused. This replaces the limit noted above, that a
  folder with exactly the game's name was accepted.
- On macOS a folder that differs from the game's name only in case is no longer completed a second time.
- A `loginTime` of 0 or below counts as missing, and a test now covers the user id in Comet's output.

Still accepted: a shared folder in which this game's own files lie loose, when nothing else there has a GOG file at the
top or one level down. Uninstall would delete the whole folder.

After the second verification, `088fae9aa4` closed its judgment call: a Linux build's `game` folder counts only beside a `gameinfo`
or a `start.sh`, so a `game` folder moved out on its own no longer names the folder above it. Seen failing first; not re-verified by
the verifier, the crate's 587 tests pass.
