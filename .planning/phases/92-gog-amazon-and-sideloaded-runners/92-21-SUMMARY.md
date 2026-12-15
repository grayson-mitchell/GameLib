---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 21
subsystem: rust-port
tags: [rust, gog, install, update, progress, setup, shutdown-contract, golden, d-13, d-14, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-19 library::{branches, install_info}; 92-18 library::overlay::{refresh_installed, game_info}, library::write_installed, mirror::commit; 92-16 setup::{setup, withdraw_install_after_setup_failure}, elevation::{run_elevated_steps, gog_uninstaller_switches}, redist::{required_redist_list, update_redist}; 92-15 auth::credentials; 92-14 runner::{run_gogdl, RunOptions}, command::{DownloadArgs, UpdateArgs}; 92-13 parse::progress::{ProgressState, ResumeBaselines}; 92-11 golden/install; 92-07 the real transcripts"
provides:
  - "progress_sink::{ProgressSink, GogProgress, progress_for, clear_baseline, PROGRESS_UPDATE, PROGRESS_FRAME}: one GogProgress per context (a ProgressState per app, one ResumeBaselines), the Progress line, the renderer's progressUpdate and one gogProgress sidecar frame per update"
  - "game::{Status, InstallPorts, PostInstall, SpawnPostInstall, InstallArgs, UpdateOverwrites, RunSettings, log_writer, send_game_status, disk_size, file_size_text, gog_platform, decode_install, decode_update}"
  - "game::install::{install, ALREADY_RUNNING, FAILED, run_post_install} and game::update::{update, uninstaller_product_ids, ALREADY_RUNNING, FAILED}"
  - "CLI-only ops gog_install ([{appName, path, platformToInstall, installDlcs?, installLanguage?, build?, branch?}, RunnerHost]) and gog_update ([appName, {build?, branch?, language?, dlcs?, dependencies?}?, RunnerHost])"
  - "tests/install_golden/mod.rs (the rig of golden/install: partition, seeds read back from the recording, scripted runner, ports, recorder), tests/golden_install.rs (25 cases, 7 tests), tests/install_stub.rs (the tracer, 4 tests), tests/shutdown_install_stub.rs"
  - "golden/install/deltas.json: 9 new keys (11 in the file with 92-16's two)"
affects: [92-22, 92-23, 92-24, 92-25, 92-26, 92.1]

actuals:
  tokens: 41802   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (167208 chars)
  tasks: 3
  # MEASURED: git rev-list --count 806429b9ff..HEAD is 10 and all ten are 92-21 commits (the docs commit follows).
  commits: 10
plan_head_before: 806429b9ffe742bfef5537c6a091818faaa51ea8
plan_head_after: 3006515bdfd5e0c87f8eb85a1d2a7de5ba4a0a4c

tech-stack:
  added: []
  patterns:
    - "No ctx slot for a state: a registry keyed by the address of the context's shared launch Arc and checked through a Weak, so every clone shares one value and a dropped context's state goes with it"
    - "An op that owns one app's run claims the app's abort id for its whole length (claim_abort_id + AbortClaim::scope) and answers <op>:already-running to a second one; the install info read and the retry run inside the same scope"
    - "A replay whose recording holds no seed reads the seed back from what the case does hold (installed.before, disk, input) and compares the same facets after; a fix is applied to the expected case by name (expected_case), so every other facet still equals the recording"
    - "A case whose real transcript a parser delta names is compared to what the parser sends over that same transcript (parser_deltas::any_names), not to the TS recording"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/game/install.rs
    - src-tauri/crates/gamelib-gog/src/game/update.rs
    - src-tauri/crates/gamelib-gog/tests/install_stub.rs
    - src-tauri/crates/gamelib-gog/tests/shutdown_install_stub.rs
    - src-tauri/crates/gamelib-gog/tests/golden_install.rs
    - src-tauri/crates/gamelib-gog/tests/install_golden/mod.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/game/mod.rs
    - src-tauri/crates/gamelib-gog/src/progress_sink.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, no ctx progress slot): as planned, keyed by Arc::as_ptr of ctx.launch with a Weak, not by 'a shared state cell' (ctx.rs read-only); a GogProgress is a Mutex over the per-app states and the one ResumeBaselines. A drop of the last clone of the context drops it on the next progress_for call"
  - "Assumption-delta 2 (Decision 2, ports): InstallPorts { steps, elevated, post_install, windows_paths }: the plan's three plus windows_paths, the host's path style (the same field SetupRequest has), because a replay of a Windows recording on a POSIX test host joins with '/'. InstallPorts::production builds what gog_setup builds"
  - "Assumption-delta 3 (Decision 3, TS-owned state): addShortcuts and checkInstalledMacArch are not run; the op answers done and the 92.1 shim runs them (delta gog-install-post-steps-run-in-ts)"
  - "Assumption-delta 4 (Decision 4, FLAGGED against the outline row): neither op takes a known-installs census argument (the TS install and update read none); 92-23's move and uninstall take KnownInstalls with their first readers"
  - "Assumption-delta 5 (Decision 5, frames): each bus progressUpdate-<app> is one gogProgress sidecar frame with the renderer payload; a pause is an abort and a resume (the baseline survives an abort, install_stub.rs)"
  - "claim_abort_id is taken at the head of both ops, before credentials, so a refusal runs nothing (not even gogdl auth); the gog-redist entry is claimed under 'gog-redist', the id update_redist's run registers under"
  - "An install's installed.json entry is pushed, as the TS pushed (a duplicate appName is not replaced: the installed map is keyed by name and the later record wins on load)"
  - "Linux: the postinst script and the Linux installer version (getLinuxInstallerInfo, which 92-19 left private) are written here; their lines name no path (the TS lines did) and no recorded case is a Linux build, so there is no key for it (the plan: gog-install-logs-name-no-path only if a case needs it)"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan closes the install family (install, update) half of SC1

duration: about 8h elapsed, 2026-12-12 (cargo ran slowly beside the concurrent session)
completed: 2026-12-12
---

# Phase 92 Plan 21: GOG install and update Summary

**`gog_install` and `gog_update` in Rust: gogdl download and update through the runner seam under a per-app abort claim, progress to the renderer and the sidecar as `progressUpdate` plus `gogProgress` with a resume baseline that survives a pause, the install record written and the installed map refreshed, Windows setup with the withdrawal of a failed one, and `golden/install` replayed at 25 of 25 `install--` and `update--` cases with nine named deltas.**

## What was built

- **`progress_sink.rs`.** `progress_for(ctx)` answers the one `GogProgress` every clone of a context shares; `ProgressSink` begins a run (a fresh parser state, the baselines kept), feeds each pipe chunk to `ProgressState::on_pipe_chunk` and sends what the parser decides to send: the `Progress for <title>` line, `progressUpdate` (`ctx.emitter()`) and `gogProgress` (`ctx.ui()`); `finish()` reads the last unterminated line. `clear_baseline(ctx, app)`. No timer, no task.
- **`game/mod.rs`.** `Status`, `log_writer` (the per-game `install` or `update` writer), `send_game_status`, `disk_size` (an `lstat` walk that yields every 512 entries, so a large install holds no worker and an exit is seen), `file_size_text` (`filesize(bytes, base 2)`), `InstallPorts` (`SetupSteps`, `ElevatedSpawn`, `PostInstall`, `windows_paths`), the strict `InstallArgs` and `UpdateOverwrites` decoders and the two arms. An app name that is not plain, an empty path or a platform that is none of Mac, Windows, Linux is the fixed `<op>:bad-args`.
- **`game/install.rs`.** Credentials (`No credentials` is `{status: error}`), the `download` command (platform `Mac` is `osx`, the password only as a `Secret`), `run_gogdl` under the app name's abort id and the `install` writer, then abort (baseline kept), error (logged with the TS's two-space text, baseline cleared) or finished (baseline cleared); `install_info`, the folder name, the size, the entry in the TS key order written with `write_installed` and `refresh_installed`; on a Windows host `setup::setup` (`install_redist: true`) and, when elevated launches failed, `withdraw_install_after_setup_failure` then `refresh_installed`; on a Linux build the version of GOG's Linux installer and `support/postinst.sh` through the post-install port.
- **`game/update.rs`.** The `gog-redist` entry (the required list plus the requested dependencies through `update_redist` and its own sink); otherwise the stored install's DLCs, branch and language, the DLC uninstallers of what the caller dropped (`uninstaller_product_ids`: `unins[0-9]{3}\.ini` unanchored, name order, only `[InstallSettings]` `productID`; elevated with the notice and its lead on a Windows host, else through the Wine port), `gogdl update`, the record refreshed from the new install info and the CDN's etag, the size, `installed.json`, `setup` without the redistributables or the post-install script, `gameStatusUpdate done` and `pushGameToLibrary`.

## Replay

| What | Compared | Floor |
|---|---|---|
| `golden/install` `install--` and `update--` (`golden_install.rs`) | 25 | 25 (the files of the manifest that are `install--` or `update--`) |
| `golden/install` `setup--` and `redist--` (`golden_setup.rs`, unchanged) | 18 | 18 |
| `golden/library` core, reads, init; `golden/presence_playtime` (unchanged) | 32, 47, 14, 65 | 32, 47, 14, 65 |

A case compares the answer, every gogdl call (the decoded command through `argv_decode`, the runner, environment, sanitizer, abort id, message prefix and the game's log writer), the renderer's `progressUpdate`, `gameStatusUpdate` and pushed frames, the `Gog` log lines, `installed.json` after, the files under the install and gogdl config folders, the ordered timeline (a notification's and a dialog's key as its English), and for a Windows build the elevated spawns (argv with the encoded script as `<ENCODED>`, the decoded script, the options), the dialogs, the notifications and the awaiting-user frames; the HTTP exchanges are pinned by a `Replay` and a left-over one fails. One field edited in a tempdir copy fails naming the case and the facet (four edits tested). `cargo test -p gamelib-gog -p gamelib-gog-cli` is green, clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean, and `gogFixtureRedaction` is unchanged (no fixture was added, so its floor stays 725). Prettier ignores `deltas.json` and the planning files and has no parser for `.rs`, so `cargo fmt --check` is the formatter check.

The cases whose real transcript a parser delta (`golden/parsers/deltas.json`: zero is a value, last match wins) names (`install-capture-title`, `-interrupted`, `-resumed`, and so the install cases built on them) are compared to what the parser sends over the same transcript, in the frames, the `Progress for` log lines and the timeline; `update-capture-title` is not named and equals the recording.

The tracer printed `tracer install frames=7 installed=1`.

## Deltas

Each is a commit of its own naming its `deltas.json` (D-13); no recorded case differs for the four marked `-`.

| Key | Cases | What differs | Commit |
|---|---|---|---|
| `gog-install-post-steps-run-in-ts` | the six done installs | `addShortcuts` and `checkInstalledMacArch` stay in the TS caller (the recording's two timeline markers are not Rust's) | `edce9fc02e` |
| `gog-progress-bus-events-are-sidecar-frames` | - | the TS bus event `progressUpdate-<app>` is one `gogProgress` frame with the same payload; the replay compares the frames to the updates | `edce9fc02e` |
| `gog-update-abort-answers-abort` | `update--darwin--aborted` | quirk (a): an aborted update answers `abort` (TS: `done`) | `c35142d34d` |
| `gog-install-folder-name-error-says-why` | `install--darwin--folder-name-empty` | quirk (b): the error answer carries `game info folder is undefined in GOG install` (TS: no text); the download-first order stays (RESEARCH Pitfall 11) | `d7dd515f9c` |
| `gog-install-refuses-an-app-in-flight` | - | a second install or update of an app in flight answers `<op>:already-running` and starts no run; two apps run side by side; the claim is given back | `704bad6a0f` |
| `gog-update-keeps-the-installed-branch` | `update--darwin--installed-dlcs-kept` | a tabled quirk: an update that names no branch no longer writes `branch: undefined` over the record's, and asks for the install info of the branch the game is on | `ea1cf530d0` |
| `gog-update-clears-the-resume-baseline` | - | a tabled quirk: a finished or failed update clears its baseline (the TS never did) | `06b023b2c4` |
| `gog-install-language-defaults-to-en-us` | - | a tabled quirk: an install that names no language asks for `en-US` (TS: the text `undefined`) | `ce4280103b` |
| `gog-update-dlc-uninstallers-scanned-in-name-order` | - | a tabled quirk: the uninstallers are scanned in name order and a file with no `productID` is left out (TS: OS order, a `TypeError`) | `3006515bdf` |

Quirk (c), the redist push that the TS does not await, has no key: the push stays in the TS DM (92-20 Decision 4).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `tests/library_golden/mod.rs` could not carry the install cases**
- **Found during:** Task 2
- **Issue:** the plan has `install_golden/mod.rs` build a ctx per case over `mod library_golden;`, but that module's `Recorder`, `ScriptRunner` and `build_rig` have private fields and read a `seed` the install recordings do not hold, and its `Roots::normalise` turns a backslash after a placeholder into `/` (the recorded Windows script lines keep `\`).
- **Fix:** `install_golden/mod.rs` is self-contained (the recorder, the scripted runner, the ports and a `Roots` of its own, as `golden_setup.rs` has), and reads the seed back from the case. `library_golden/mod.rs` is untouched.
- **Files modified:** `tests/install_golden/mod.rs`
- **Commit:** `edce9fc02e`

**2. [Rule 2 - Missing critical functionality] `InstallPorts.windows_paths`**
- **Found during:** Task 2
- **Issue:** the Windows cases were recorded with POSIX paths on a Windows platform (`hostPath: 'posix'`); joining the install path by the context's platform alone would write `\` into a path a POSIX test host cannot walk.
- **Fix:** the host's path style is a field of the ports (production: the platform is Windows), as `SetupRequest` has it.
- **Commit:** `edce9fc02e`

**3. [Plan, not a defect] `gog_update` arm in Task 1**
- The arm decoded its arguments and answered `gog_update:unrouted` until Task 2 wrote `update.rs`, so the scaffold's lists matched the arms from the first commit.

### Not done

- `gog-install-logs-name-no-path` and `gog-install-error-fixed-text` (the plan: only if a case needs them). No recorded case is a Linux build, and no recorded install log names a path, so the two Linux post-install lines are written path-free and have no key.

## Assumption-deltas

The five Decisions of the plan, with what changed: 1 (registry keyed by the launch `Arc`), 2 (a fourth port field, `windows_paths`), 3, 4 and 5 as planned. **Decision 4 is flagged against the outline row 92-21**: it lists a census argument, the TS reads none for install and update, and 92-23 takes it with its first readers.

## Known Stubs

None. `NoPostInstall` in the test rig is a test double (no recorded case is a Linux build).

## Threat Flags

None. The Linux post-install script is the one new spawn, through `gamelib_launch::runner::spawn_async` (a Helper with its own shutdown registrant), as the threat model's T-92-113 says.

## Owed forward

- "92-23: reuses `game::{Status, InstallPorts, log_writer, send_game_status, disk_size}`, `game::update::uninstaller_product_ids` and `tests/install_golden/mod.rs`; adds its `PREFIXES_92_23` replay to `golden_install.rs` and the `KnownInstalls` op argument with its first readers (move, uninstall)."
- "92.1: adds the D-12 typed DM shims for `gog_install`/`gog_update` (`deletedBy: 93`), has the facade pass `collectKnownInstalls` into the 92-23 ops until 92.2's Rust census, runs `addShortcuts` and `checkInstalledMacArch` after a done install, and turns `gogProgress` frames into `progressUpdate-<app>` bus events until 93."

Also owed, from this plan's own findings:

- **92-23:** `InstallPorts` has a fourth field, `windows_paths` (production: the host is Windows); a replay of a Windows recording made with POSIX paths sets it false. `uninstaller_product_ids(install_path) -> io::Result<Vec<(ini file name, productID)>>` is name-ordered and leaves out a file with no `[InstallSettings]` `productID`. The rig reads its seed back from `installed.before`, `disk.install` (zero-filled files of the recorded size), `disk.gogdlConfig` (the setup seed), `input.branchPassword`, `input.maxWorkers` (or the `--max-workers` a recorded call was handed) and `input.user`; a 92-23 case with another seed extends `build_world` there. An op that owns one app's run claims its abort id the way `install` does (`claim_abort_id` and `AbortClaim::scope`).
- **92.1:** the shim answers: `{status: 'done' | 'error' | 'abort', error?}`; `gog_install` is `[{appName, path, platformToInstall, installDlcs?, installLanguage?, build?, branch?}, host]` and rejects with `gog_install:failed`, `:already-running`, `:bad-args` or `:shutdown`; `gog_update` is `[appName, overwrites | null, host]` (the overwrites may be left out) with the same texts under `gog_update:`. An aborted update now answers `abort`, so the DM shim treats it as an install treats it. The TS DM sends no `gameStatusUpdate done` for an install and the op sends none (the update does, as the TS did). A caller that passed `sdlList`, `dependencies` or `unattended` must leave them out (the decoders are strict). `gogProgress` frames carry the renderer's `progressUpdate` payload. The password argument is not an op argument: it is the stored branch password (`branches::set_branch_password` drops the cached install info when it changes).
- **92-24 / 92-26:** `GogHooks` ends a play session through `playtime::update_gog_playtime` with the two times as ISO 8601 text (92-20's finding); nothing here calls it.
- **92-25:** nine `golden/install` delta keys belong in the phase's delta ledger: the nine in the table above (`golden_install.rs` holds them in `DELTAS`; the file holds these and 92-16's two).
- **Phase 99 (the first run on a machine):** nothing in this plan ran a real Windows install, a real Linux `postinst.sh` or a real DLC uninstaller: the Windows setup path is the 92-16 code replayed from the recording, the Linux and DLC paths are covered by their ports and by unit tests only.
- **Note on the DLC removal's Wine call (unrecorded):** the TS passed no `wait` to `runWineCommand`; `wait: false` is written. If a live DLC removal races the update's own run, set it true.

## Self-Check: PASSED

The nine created and modified files of the table exist, and the ten commits (`28e329b5ef`, `edce9fc02e`, `bea4a2fce8`, `c35142d34d`, `d7dd515f9c`, `704bad6a0f`, `ea1cf530d0`, `06b023b2c4`, `ce4280103b`, `3006515bdf`) are ancestors of HEAD. The acceptance greps hold: two `"gog_(install|update)" =>` arms in `game/mod.rs`, `"gogProgress"` in `progress_sink.rs`, none of `std::env`, `Command::new`, `libc::kill` or `tokio::spawn` outside comments in the three files, the two named keys in `deltas.json`, one `pub fn uninstaller_product_ids`, no `\d` in `update.rs`, `claim_abort_id` in `install.rs`, `cargo test -p gamelib-gog --test shutdown_install_stub` reporting 1 passed, and seven `fix(92-21):` commits each naming `deltas.json` (the three planned, the four tabled quirks: branch, baseline, language, name order). No 92-21 commit touches `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs`, `setup.rs`, `tests/common/mod.rs` or `tests/library_golden/mod.rs`. STATE.md was not touched (the concurrent session owns its position fields); ROADMAP.md got the `92-21-PLAN.md` line and the 21/26 count by hand, and the collective `92-02..92-26` line stays unticked.
