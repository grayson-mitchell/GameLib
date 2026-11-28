---
phase: 91-epic-legendary-runner
plan: 12
subsystem: testing
tags: [legendary, epic, rust, library, metadata, installed, third-party, golden, launch-options, indexmap]

requires:
  - phase: 91-08
    provides: golden/library (93 cases, 46 seeds) and its D-20 candidates
  - phase: 91-11
    provides: parse/js.rs, the testing loaders, the quirk-todo pattern
provides:
  - "gamelib-legendary/src/disk/metadata.rs: load_file (metadata/<app>.json to the LegendaryGameInfo, TS key order), read_game_metadata, clean_title, format_epic_store_url, file_size"
  - "gamelib-legendary/src/disk/installed.rs and third_party.rs: the installed set with third-party entries (last wins), and the third-party reader/adder/remover writing the TS bytes"
  - "gamelib-legendary/src/library.rs: load_games_in_account, refresh_installed, init, game_info, install_state, games_list, launch_options, cached_install_info, recorded_mac_arch, parse_js_date_ms"
  - "LibraryState in LegendaryCtx (insertion-ordered account set, library and installed map) behind a shared Mutex, and LegendaryCtx::log"
  - "CLI-only ops legendary_library_init, legendary_refresh_installed, legendary_game_info, legendary_games_list, legendary_launch_options"
  - "tests/golden_library.rs (93 cases) and golden/library/deltas.json (legendary-log-fixed-text); 9 quirk todos"
affects: [91-13, 91-14, 91-15, 91.1]

actuals:
  tokens: 42000
  tasks: 2
  commits: 2
plan_head_before: daf6cbc525d73e76307d4ceace9e407cafe73cac
plan_head_after: bb5797cdf9073a5599af97a15405fbd0924f8a93

tech-stack:
  added: []
  patterns:
    - "documents are read as the store crate's ordered Json and the LegendaryGameInfo is built key for key in the TS object-literal order, an undefined field being an absent key; the replay compares the state as ordered Json, so key order and number text are part of the proof"
    - "JavaScript semantics (truthiness, ?? , ||, property read of null throwing) in a few helpers in disk/mod.rs, so each reader reads like the TS it ports; an escaped JS exception is the engine-text-free Thrown"
    - "a case's profile edits that the golden does not record (a rewritten metadata file, a seeded install-info cache) are a plan_of table in the replay, ported from the TS oracle"
    - "helpers answered by node (cleanTitle, filesize) are held to a recorded corpus in tests/fixtures/js_reference"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-legendary/src/disk/metadata.rs
    - src-tauri/crates/gamelib-legendary/src/disk/installed.rs
    - src-tauri/crates/gamelib-legendary/src/disk/third_party.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_library.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/deltas.json
    - src-tauri/crates/gamelib-legendary/tests/fixtures/js_reference/clean_title_and_file_size.json
    - .planning/todos/pending/2026-11-29-legendary-*.md (9 files)
  modified:
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/disk/mod.rs
    - src-tauri/crates/gamelib-legendary/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs

key-decisions:
  - "legendary_launch_options answers legendary_launch_options:install-info-not-cached for a title with no usable cached install info (the runner path is 91-13); an escaped JS exception is <op>:failed"
  - "The thrown JS errors of the golden (loadFile on malformed metadata, installState(false) on an unloaded title) are covered by the same legendary-log-fixed-text delta as the log lines: Rust answers a fixed error and the replay checks only that the golden's text is a JS error"
  - "An expired install-info cache entry (older than six hours) reads as absent but is NOT deleted: this plan writes no store; the delete belongs to 91-13's getInstallInfo"
  - "A cache timestamp that is neither the Date() text nor ISO is never expired (NaN > lifespan is false in the TS)"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/library replays in Rust: every loadFile branch, getGameInfo, loadGamesInAccount, refreshInstalled with third-party append, installState, getLaunchOptions, third-party add/remove with the file's bytes, init and the three staleness titles, with the state compared as ordered JSON and the one delta applied"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_library.rs ('golden library: compared 93 floor 93'; planted mismatches in a result, a label, a state entry, a number, the game list, a log line, its error class, prefix and level, a thrown error, the third-party bytes, a cached-vs-reloaded title, the option order, the schema verdict and an entry's key order all fail)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Helpers the TS takes from outside: cleanTitle (store url) and getFileSize (filesize 10.1.6, base 2) equal answers recorded from node over a corpus of 31 titles and 40 sizes"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/disk/metadata.rs tests over tests/fixtures/js_reference/clean_title_and_file_size.json"
        status: pass
    human_judgment: false
  - id: D3
    description: "T-91-27 and T-91-28: an app name with a separator or NUL is <op>:bad-args and a DLC name that climbs out of metadata/ is not read; malformed metadata, installed.json and the third-party list (15 + 7 shapes, a directory in place of a file) never panic"
    verification:
      - kind: unit
        ref: "golden_library.rs: a_bad_argument_is_the_fixed_text_and_an_app_name_cannot_leave_the_metadata_folder, a_dlc_app_name_that_climbs_out_of_the_metadata_folder_is_not_read, malformed_files_never_panic"
        status: pass
    human_judgment: false
  - id: D4
    description: "load_games_in_account takes the metadata names in byte order whatever order the directory lists them; the library writes no store and writes no file under legendary's config but third-party-installed.json"
    verification:
      - kind: unit
        ref: "golden_library.rs load_games_in_account_takes_the_names_in_byte_order, library.rs app_names_come_in_byte_order..., and the per-case store-revision and config-file checks in replay_case"
        status: pass
    human_judgment: false
  - id: D5
    description: "Copied quirks are filed (D-15) and named in the module comments that copy them"
    verification:
      - kind: unit
        ref: "pnpm planning-gates (12/12 passed)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The seeds are shaped from the TS and the real captures, not from an account's real metadata, installed.json or assets.json, so a field legendary writes that the TS never reads is absent from them"
    verification: []
    human_judgment: true
    rationale: "D-03 forbids copying the operator's library into a seed; the first run of these readers over a real legendary config tree is a live step for 91-13 or later (not run here)"

duration: 2h30min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 12: The Rust library readers and in-memory state, replayed against golden/library Summary

**A Rust `LegendaryGameInfo` builder over legendary's metadata, the installed set with third-party entries, the third-party file writer and the cached launch options, equal to the TypeScript for all 93 recorded cases (key order and number text included) with one named delta**

## Performance

- **Duration:** about 2 h 30 min
- **Tasks:** 2 (the first a tracer)
- **Commits:** 2 task commits (plus this summary and the state commit)

## Accomplishments

- `disk/metadata.rs::load_file` is `loadFile` branch for branch: the UE, mod and mobile-only skips, the `??` and `||` fallbacks for description, art, platform and the third-party app, the EA and Ubisoft flags, `store_url`, `install_size` through a port of filesize 10.1.6, `mac_arch` from the Mac arch store. The entry is the store crate's ordered `Json` with each `undefined` field left out.
- `LibraryState` in `LegendaryCtx` (`indexmap`) keeps the account set, the library and the installed map in insertion order; `load_games_in_account` takes the names in byte order (a test pins it).
- Third-party list: get, add, remove writing `JSON.stringify` bytes with the three TS quirks; the only file this crate writes under legendary's config directory (asserted per case).
- Ops (CLI-only, sorted): `legendary_library_init`, `legendary_refresh_installed`, `legendary_game_info`, `legendary_games_list`, `legendary_launch_options`.
- `tests/golden_library.rs`: 93 cases at floor 93, state compared as ordered JSON, each comparison proved able to fail.

## Task Commits

1. **Task 1: Tracer, the seeded Mac game through `legendary_game_info`** - `eb095b6e1` (feat). Tracer gate: the verify command was re-run end to end and passed, so expansion followed. `disk/installed.rs` needs the third-party reader, so all of `third_party.rs` landed here rather than in Task 2.
2. **Task 2: Every golden/library case and the quirks filed** - `bb5797cdf` (feat)

## Decisions Made

See `key-decisions`. 91-13 should call `library::cached_install_info` for the cached branch of `getInstallInfo` and own the delete of an expired entry.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] The TS `LegendaryAppName` has no character set to copy**
- **Found during:** Task 1 (T-91-27)
- **Issue:** the plan says to copy the zod rule from `commands/base.ts`; it is a bare `z.string()`, so copying it would leave `metadata/<app>.json` open to a separator (`../..`) in an op argument or in a DLC name from a cached install info.
- **Fix:** `disk::is_safe_app_name` (no `/`, `\` or NUL) is `<op>:bad-args` for the ops and an unreadable file for `read_game_metadata`; tests cover both.
- **Files modified:** `src/disk/mod.rs`, `src/lib.rs`, `src/disk/metadata.rs`
- **Committed in:** `eb095b6e1`

**2. [Rule 3 - Blocking] Reading the install-info and Mac-arch stores needs the engine's store host and user-data path**
- **Found during:** Task 1
- **Issue:** `LegendaryCtx` has neither, and the plan says StoreHost reads.
- **Fix:** both are read through `ctx.launch.engine.host` and `engine.paths.user_data` (the store table rows `store/mac-arch` and `store_cache/legendary_install_info`); no new ctx field, and `LegendaryCtx::new` is unchanged so the CLI and scaffold tests are untouched.
- **Committed in:** `eb095b6e1`, `bb5797cdf`

**3. [Rule 3 - Blocking] `indexmap` dependency edge and a node-recorded JS reference fixture**
- **Issue:** a JS `Map` and `Set` keep insertion order and re-insert in place; `preserve_order` is off workspace-wide. cleanTitle and filesize have no Rust source to compare to.
- **Fix:** `indexmap = "2"` (already locked at 2.14.0 through gamelib-store: no new package, T-91-SC) and `tests/fixtures/js_reference/clean_title_and_file_size.json`, recorded by running node over the TS code.
- **Files modified:** `Cargo.toml`, `Cargo.lock`, the fixture
- **Committed in:** `eb095b6e1`

**4. [Plan reading] The delta also covers thrown errors, and the replay loop lands whole in Task 2**
- The plan scopes `legendary-log-fixed-text` to log lines; the golden also records thrown JS error texts (`threw`), which are the same Prohibition 1 class, so the one key's prose covers both and no second key exists.
- The plan asks Task 1 to extend the loop to every case with failures until Task 2; the loop was added once in Task 2 so no commit carries a red test.

**5. [Rule 2 - Missing critical functionality] A fixed `<op>:failed` and `install-info-not-cached`**
- `dispatch`'s `Err` doc allowed only a handful of cases; the escaped JS exceptions and the uncached launch options need a fixed text, so the doc comment now names them.

**Total deviations:** 5, none changing scope. All 93 cases replayed on the first full run.

## Issues Encountered

- Two of my own extra tests failed first run: names differing only by case collapse on macOS's case-insensitive volume, and a third-party entry written by the previous loop iteration remained in the installed map. Both were test faults, fixed.
- Not modelled (documented in `disk/metadata.rs` and `third_party.rs`): `Number([x])` for a one-element array install size reads `NaN`; a third-party entry whose name is not text is dropped; ISO cache timestamps without an offset read as UTC.

## Known Stubs

None. `legendary_launch_options` for a title with no cached install info answers a fixed `install-info-not-cached` error until 91-13 adds the `legendary info` runner path; that is stated in the op's doc comment and its test, not a silent stub.

## Threat Flags

None new. T-91-27 and T-91-28 are mitigated (see D3); T-91-SC: no new package. The prohibition holds: the only file written under legendary's config is `third-party-installed.json`, asserted per golden case; no store is written.

## Next Phase Readiness

- 91-13 replays golden/library_runner against these state types and adds the runner path of `getInstallInfo` and the expired-entry delete.
- 91-14 reads the third-party flags from `library::game_info` and calls `third_party::{add,remove}_installed_game`.
- Owed live: none (nothing is pushed, so the three-OS CI legs of D-32b have not run; `file_size` uses `f64::ln`, which matched node at every recorded size on this macOS host).

## Self-Check: PASSED

- Files: `library.rs`, `disk/{metadata,installed,third_party}.rs`, `tests/golden_library.rs`, `golden/library/deltas.json`, `js_reference/clean_title_and_file_size.json` and 9 `2026-11-29-legendary-*.md` todos from this plan exist.
- Commits `eb095b6e1` and `bb5797cdf` are in `git log daf6cbc52..HEAD` (2 commits, equal to `commits: 2`).
- Acceptance: `golden library: compared 93 floor 93` (manifest count 93); `CLI_ONLY_OPS` sorted with 6 ops; `deltas.json` has only `legendary-log-fixed-text`; the absent-app removal replays with the last entry dropped and its todo exists.
- Plan verification: `cargo test -p gamelib-legendary -p gamelib-legendary-cli --features gamelib-legendary/testing` passes (34 unit, 12 golden_library), clippy `-D warnings` (with and without the feature) and `cargo fmt --check` clean, `pnpm planning-gates` 12/12, `legendaryFixtureRedaction` and `rustTestWorkflow` jest tests pass.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*
