---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 16
subsystem: rust-port
tags: [rust, gog, elevation, powershell, setup, redist, golden, shutdown, d-13, d-15, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-04 pub call_runner::powershell_literal; 92-11 golden/elevation (11 files, 349 vectors) and golden/install (setup-- and redist-- cases); 92-13 parse::output (json_parse, property, is_truthy) and GogdlCommand::Redist; 92-14 run_gogdl, stores::store; 92-03 crate layout (setup::SLICE, scaffold)"
provides:
  - "elevation::{ElevatedStep, StartProcessOpts, path_literal, windows_argument, start_process_argument_list, powershell_command_args, start_process_statement, elevated_start_process_args, batch_statement, base64_encode, js_length, MAX_BATCH_STATEMENT_CHARS, ElevatedSpawn, SpawnAsyncElevation, spawn_async_args, run_elevated_steps, run_elevated_steps_with_retry, gog_uninstaller_switches, gog_uninstall_step, ElevationError}"
  - "redist::{read_redist_manifest, RedistManifestRead, RedistManifest, required_redist_list, update_redist, RedistStatus, queue_element, is_queued, v1_redists, v2_dependencies, GOG_REDIST}"
  - "setup::{setup, SetupRequest, SetupSteps, GamelibSetupSteps, SetupError, SetupOutcome, flush_elevated_setup_steps, announce_setup_elevation, announce_uninstall_elevation, announce_dlc_removal_elevation, wait_for_permission_notice, ask_setup_elevation_retry, withdraw_install_after_setup_failure, SETUP_PERMISSION_NOTICE_LEAD_MS, TEXT_KEYS}"
  - "CLI-only ops gog_setup (runner host) and gog_redist_queue_element"
  - "tests/golden_elevation.rs (349 vectors, floor 80) and tests/golden_setup.rs (17 compared, floor 17)"
  - "golden/install/deltas.json: gog-required-redist-sorted-scan, gog-setup-bus-events-are-sidecar-frames"
affects: [92-18, 92-20, 92-21, 92-23, 92.1]

actuals:
  tokens: 50600   # chars/4 over the added lines of the three task commits in src-tauri (202352 chars)
  tasks: 3
  # MEASURED: git log PLAN_HEAD_BEFORE..HEAD | grep -c '(92-16)' is 3. rev-list --count is 4 because the concurrent
  # session committed e08adf714a (an Epic/GOG/Amazon signed-out library fix) between this plan's task commits.
  commits: 3
plan_head_before: 0f9ef7ef5335731c707baf2c27f9b4ab8197c026
plan_head_after: 6b4fe536d100a0e4432a6b7bd05475080063902d

tech-stack:
  added: []
  patterns:
    - "One single-quote escaper: the elevation builders call gamelib-launch's call_runner::powershell_literal and define no second one (checked by git grep)"
    - "Lengths that the TS measured with string.length are UTF-16 units (js_length), so a 30 000 unit batch is one prompt and 30 004 falls back whatever the UTF-8 size"
    - "A wait on the user is bracketed by a drop guard that sends gogInstallAwaitingUser true then false, so every path (error, shutdown, dismissal) releases the watchdog pause"
    - "A golden recorded with i18next keys is replayed by reading each key in the shipped English catalogue; the crate's TEXT_KEYS const lets a test pin the keys it says to the recording"
    - "A replay on a paused clock records virtual time between events as gap:<ms> (the notice's 3 s lead)"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/tests/golden_elevation.rs
    - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
    - .planning/todos/pending/2026-12-12-gog-v1-setup-passes-the-language-as-productid.md
  modified:
    - src-tauri/crates/gamelib-gog/src/elevation.rs
    - src-tauri/crates/gamelib-gog/src/redist.rs
    - src-tauri/crates/gamelib-gog/src/setup.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json

key-decisions:
  - "The TS builders are ported over the shared escaper, and the crate keeps its own private RFC 4648 base64 (Cargo.toml is frozen): checked against the section 10 vectors and, through the 349 vectors, against Node's Buffer"
  - "The production elevated launch is gamelib-launch's spawn_async, a Helper with its own registrant and the shutdown token as its abort; a start failure is the fixed ElevationError::Spawn, never the OS's text"
  - "A shutdown ends the retry loop and the notice lead without raising another prompt; a flush the shutdown skipped counts as one failed launch, so a caller withdraws the install rather than leaving an unfinished setup looking finished"
  - "No UI means no notice: the notice answers false with the TS warning line and fixed reason, so the lead is not waited for"
  - "setup takes the game info as input (SetupRequest) until the Rust library exists (92-18); windows_paths is the caller's, so a recording made with POSIX paths on a Windows platform replays through call_runner::join_path(false, ..)"
  - "The English language names are a const ISO 639-1 table generated from Node 22.23.4 / ICU 78.3 (generator in the doc); a valid subtag outside it answers itself lower-cased, an absent or invalid one is SetupError::Language"
  - "GamelibSetupSteps::check_wine answers only whether the Wine can run; the settings write the TS checkWineBeforeLaunch also made (persisting a fallback Wine into the game's settings) is the shell's, owed to 92.1"

patterns-established:
  - "golden_setup partition: OWNED_BY_92_20 names redist--darwin--offline, any other setup--/redist-- prefix fails naming it"
  - "Branches no recording reaches are pinned in the same file against steps built from the TS (start_process_statement over the expected ElevatedStep), not against hand-typed quoting"

requirements-completed: [STO-02]

coverage:
  - id: D1
    description: "golden/elevation replays all 11 files through the one shared escaper: 349 vectors, floor 80, a mutated tempdir copy fails naming the vector"
    requirement: "STO-02"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-gog --test golden_elevation (golden/elevation compared 349 floor 80)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Windows setup: one elevated batch with the permission notice, the 3 s lead and the retry question; off Windows the engine step (Purpose::Setup) and Wine; every recorded setup-- and redist-- case replays"
    requirement: "STO-02"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-gog --test golden_setup (golden/install setup-/redist- compared 17 floor 17)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A live UAC prompt on Windows runs the batched PowerShell and a declined prompt asks Try again"
    verification: []
    human_judgment: true
    rationale: "Consent-elevated processes and the real Windows PowerShell can only be seen on a Windows machine; Phase 99 (D-15) owns the live check"
---

# Phase 92 Plan 16: GOG elevation, setup and redistributables in Rust Summary

**GOG's Windows elevation, setup and redistributables are Rust: values only reach elevated PowerShell through the one shared single-quote escaper, several steps share one UAC prompt as a UTF-16-bounded `-EncodedCommand` batch, the notice lead and the retry question end on shutdown, and `golden/elevation` (349 vectors) plus every `setup--` and `redist--` case replay at parity.**

## Performance

- **Tasks:** 3 (one tracer, two auto/tdd)
- **Files:** 7 created or modified in the crate and its fixtures, one todo
- **Replays:** `golden/elevation compared 349 floor 80` (file count 11 = MANIFEST, vectors = MANIFEST's 349); `golden/install setup-/redist- compared 17 floor 17` (nine `setup--win32--`, two `setup--darwin--engine-`, three `redist--` of `golden/install`, and the three `redist--` cases of `golden/runner` through `update_redist`)
- **Verification:** `cargo test -p gamelib-gog -p gamelib-gog-cli` (21 test binaries, all ok; lib 74, golden_elevation 14, golden_setup 22, scaffold 30, cli 7), `cargo clippy --all-targets --all-features --no-deps -D warnings` and `cargo fmt --check` clean, `gogFixtureRedaction` (20) passes with `FILES_FLOOR` still 725 (no fixture file added: `deltas.json` existed). Prettier sees none of the written `.rs` paths (`inferredParser: null`) and ignores `deltas.json` (`ignored: true`), so `cargo fmt --check` is the formatter check.

## Accomplishments

- **Tracer (D-13).** `run_elevated_steps` over a scripted `ElevatedSpawn` produces the recorded `-EncodedCommand` argv, decoded script, working directory, answer and log lines for all 18 `runElevatedSteps` vectors, including the six 30 000 / 30 004 unit cap vectors (ASCII, CJK, astral: UTF-8 bytes above the cap still batch).
- **One escaper.** `elevation.rs` calls `call_runner::powershell_literal` and defines no second one; `git grep -l -E 'fn [a-z_]*powershell_literal\(' -- src-tauri` lists exactly `gamelib-launch` `call_runner.rs` and `gamelib-steamsvc` `client_setup.rs`.
- **Helper spawn (D-17).** `SpawnAsyncElevation` is `spawn_async` running `powershell` (`windows_hide`, no timeout); the 3 s lead is `tokio::time::sleep` raced, biased, against the shutdown token; the retry question is `dialogs::ask`, which answers none on shutdown, and only `Some(0)` retries.
- **Redistributables.** `read_redist_manifest` (five outcomes), `required_redist_list` (sorted scan), `update_redist` (argv equals `golden/runner` `redist--`, truthy `maxWorkers` only, no stderr text in the failure line), `queue_element`.
- **Setup.** The three installer branches, the redist loop (missing depot, empty path, `PHYSXLEGACY` forced hands-free, `shlex` words), the engine step with `Purpose::Setup`, and `withdraw_install_after_setup_failure`.

## Task Commits

1. **Task 1: tracer, the batched encoded form** - `dc4c6ac3b3` (feat). Carries all of `elevation.rs` and `tests/golden_elevation.rs`, including what Task 2 listed for them (every vector file, the retry loop, the Helper spawn, `gog_uninstall_step`): the replay harness and the builders were written in one pass.
2. **Task 2: redist** - `a8167785c9` (feat): `redist.rs` and the `gog-required-redist-sorted-scan` delta.
3. **Task 3: setup** - `6b4fe536d1` (feat): `setup.rs` (including the `gog_redist_queue_element` op Task 2 listed, which lives in the `setup` slice), `tests/golden_setup.rs`, the `gog-setup-bus-events-are-sidecar-frames` delta and the todo.

**Plan metadata:** the docs commit that adds this file and the ROADMAP line.

## Quirks met (D-13 dispositions)

| Quirk (TS) | Disposition |
|---|---|
| `readdir` order decides the dependency order of `getRequiredRedistList` (redist.ts 153) | Fixed in `redist.rs` (sorted by name); delta `gog-required-redist-sorted-scan` |
| The awaiting-user pause is an event on the app bus (`whileAwaitingUser`) | Port of an effect with no Rust bus: `gogInstallAwaitingUser` sidecar frames from a drop guard; delta `gog-setup-bus-events-are-sidecar-frames` |
| `/ProductId=` is set to the language in the version 1 branch (setup.ts 538) | Kept as written (nothing recorded the branch; what an installer does with it needs Windows); todo `2026-12-12-gog-v1-setup-passes-the-language-as-productid` (`severity: minor`, `platform: windows`, `ready: blocked`) and a comment at the line |
| `/nodesktopshorctut` is passed as well as `/nodesktopshortcut` | Kept: the typo is Galaxy's own; both words pinned by the recording |
| The language is lower-cased in the version 1 and temp-executable branches, not in the script interpreter's | Kept; pinned by the recording (`/Language=English`) and by `setup_temp_executables...` (`portuguese`) |
| `Intl.DisplayNames.of` throws `RangeError` for an absent or invalid language | `SetupError::Language`; two-letter names from a Node 22.23.4 / ICU 78.3 table; a valid three-letter code prints its own text (the JS prints the language's name): GOG installs carry two-letter codes. Accepted, no recording |
| `shlex.split` throws on an open quote | `SetupError::Redist` (T-92-78); the steps queued before it still flush, and a flush error wins over it, as a `throw` in a `finally` does |
| The script interpreter's "couldn't be found" error line carried the path | Path dropped from the line (T-92-81); no recording differs |
| A manifest that is not JSON was logged with V8's excerpt (`String(e)`) | Logged by name and UTF-16 length only; no recording differs |
| A flush the TS never cancelled (the sidecar simply died) | A shutdown during the lead or between retries raises no further prompt; the skipped launch counts as one failed launch |
| `checkWineBeforeLaunch` also persisted a fallback Wine into the game's settings | Not done here: owed to 92.1 (see below) |
| The refused/skipped notice with no notification surface | `notification failed` warning line with the TS text, no wait for the lead |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] Shutdown ends the retry loop, the lead and the flush.**
- **Found during:** Task 1 and 3 (T-92-79).
- **Issue:** The TS had no cancellation (the sidecar died with the app). In Rust a shutdown during the question or the lead would otherwise raise another UAC prompt after GameLib has begun to go.
- **Fix:** `run_elevated_steps_with_retry` checks the token before asking; `wait_for_permission_notice` answers `false` on shutdown and the flush then launches nothing and counts one failed launch.
- **Files modified:** `src/elevation.rs`, `src/setup.rs`; pinned by `setup_a_shutdown_during_the_notice_lead_raises_no_prompt`.
- **Commits:** `dc4c6ac3b3`, `6b4fe536d1`.

**2. [Rule 3 - Blocking] The replay cannot name the i18n catalogue type.**
- **Found during:** Task 3. `gamelib-i18n` is not a dependency of `gamelib-gog` and `Cargo.toml` is frozen (92-03).
- **Fix:** the replay reads each recorded key in the shipped `public/locales/en/gamelib.json` (`english`) and compares the Rust's text (its English default); the crate exports `TEXT_KEYS` so a test pins the keys it says to the six recorded ones and proves all ten ship. A key typo is caught by the key test, a default typo by the text compare.
- **Commit:** `6b4fe536d1`.

**3. [Process] Task commit contents.** Task 1's commit carries Task 2's `elevation.rs` and `golden_elevation.rs` items, and the `gog_redist_queue_element` op is in Task 3's commit (it is in `setup.rs`). Each commit builds and passes on its own; the Task 2 acceptance line "`ops` lists `gog_redist_queue_element`" is true from Task 3's commit on.

**4. [Replay detail] Two facts of the recording the seams cannot carry.** `EngineUi::notify` cannot throw, so `setup--win32--notice-throws-no-gap` runs with no notification surface (the same warning line, no lead, no frames to compare); a dialog's `type` and `cancelId` are the native box's, which the question seam does not carry. Both are named in `golden_setup.rs`.

## Authentication Gates

None.

## Known Stubs

None. `setup` takes the game info as an argument until 92-18 supplies the library; that is the plan's stated reversibility, not a stub.

## Threat Surface

| Threat | Status |
|---|---|
| T-92-77 elevated statements | Mitigated: every value through `powershell_literal` / `path_literal`; batch as `-EncodedCommand`; 349 vectors replay; the one-escaper guard |
| T-92-78 redist argument lexing | Mitigated: `wrappers::split` into argv, an open quote is `SetupError::Redist`, `PHYSXLEGACY` on the exact id |
| T-92-79 UAC wait, retry, lead | Mitigated: Helper `spawn_async` with registrant; `dialogs::ask` answers none on shutdown; the lead and the retry loop check the token |
| T-92-80 elevated grandchild outside the Job | Accepted as planned (live UAC is Phase 99, D-15); `powershell` is looked up by name, as the TS did |
| T-92-81 logs and errors | Mitigated: fixed categories (`SetupError`, `ElevationError`), stderr as a length, no path in the interpreter error line, no manifest text |

No new network endpoint, auth path or schema surface; the two ops are CLI-only (D-20).

## Owed forward

- "92-20: the boot redist check uses `redist::{read_redist_manifest, required_redist_list, queue_element}` and 92-14's redist-repository builder; no second manifest reader."
- "92-21: install runs `setup::setup` after a Windows download and `withdraw_install_after_setup_failure` when it fails (games.ts:580-606), replaying `install--win32--setup-failure-withdrawal`; update calls setup with `install_redist = false` (games.ts:1668); a `gog-redist` update calls `redist::update_redist` with merged dependencies (games.ts:1430-1439) and its progress sink."
- "92-23: move calls setup with `install_redist = false` (games.ts:1056); uninstall and DLC removal use `elevation::{gog_uninstall_step, run_elevated_steps}` and the setup notices and lead wait."
- "92.1: a TS listener turns `gogInstallAwaitingUser` frames back into `installAwaitingUser-<app>` until 93; the shell supplies `ui()` and `dialogs()`."

Also owed, from this plan's own findings:

- **92-20:** `redist--darwin--offline` is `checkForRedistUpdates`' gate and is in `OWNED_BY_92_20` of `golden_setup.rs`; replay it there and move the name out of the list. The push-adds and push-skips-existing cases are replayed here through the op (`queuedAppNames`), so 92-20 only decides when to call it.
- **92-18 / 92-21:** `withdraw_install_after_setup_failure` writes the `installed` store and pushes `pushGameToLibrary` to the renderer but cannot refresh the in-memory installed map (`refreshInstalled`): `LibraryState` is empty until 92-18. The install flow calls it after the withdrawal.
- **92.1:** `GamelibSetupSteps::check_wine` answers only `reply.ok`; the persisted Wine write (`persist_game_wine`, `global_wine_version`) of `checkWineBeforeLaunch` belongs to the shell's settings merge. `GamelibSetupSteps` calls the real engine, Wine and launch functions and is not exercised by the replay (which scripts `SetupSteps` from the recorded calls); the first run of `gog_setup` on a Mac or Windows machine is the live check for it (Phase 99 on Windows).
- **92-23:** `announce_uninstall_elevation` and `announce_dlc_removal_elevation` are ported with their keys (they ship in `gamelib.json`, pinned by `golden_setup_keys_are_the_recorded_keys_and_all_ship`); only the setup notice has a recording.
- **Phase 99 (Windows live check):** todo `2026-12-12-gog-v1-setup-passes-the-language-as-productid`.

## Self-Check: PASSED

`src/elevation.rs`, `src/redist.rs`, `src/setup.rs`, `tests/golden_elevation.rs`, `tests/golden_setup.rs`, the `golden/install/deltas.json` edit and the todo exist, and the three task commits (`dc4c6ac3b3`, `a8167785c9`, `6b4fe536d1`) are ancestors of HEAD. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green with `golden/elevation compared 349 floor 80` and `golden/install setup-/redist- compared 17 floor 17`; clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean; `cargo run -q -p gamelib-gog-cli -- ops` lists `gog_setup` and `gog_redist_queue_element`. No 92-16 commit names `Cargo.toml`, `src/lib.rs`, `src/ctx.rs`, `src/testing.rs` or `tests/common/mod.rs`. STATE.md position fields and the requirement checkboxes were not touched (the concurrent session owns STATE.md, and STO-02 closes with the phase); ROADMAP.md got the `92-16-PLAN.md` line and the 16/26 count by hand.
