---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 22
subsystem: rust-port
tags: [rust, gog, cloud-saves, save-sync, golden, d-13, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-19 library::{gamesdb::get_save_sync_location, info_file::read_info_file, reads::{is_native, game_info_or_stub}}; 92-18 library::overlay::game_info; 92-15 auth::credentials; 92-14 runner::{run_gogdl, RunOptions}, stores::{store, GogStore::SaveTimestamps}; 92-13 command::{SaveSyncArgs, SaveSyncFlag}; 92-12 golden/saves; 92-07 the save-sync transcripts"
provides:
  - "saves::{SaveLocation, SavePorts, PathFlavor}: a save location, the three ports of the path resolution (winepath, the Documents folder the caller read, the host's path style), and the host's path style"
  - "saves::save_path::{default_gog_save_paths, expand_path_variables, SaveWine, LaunchSaveWine, FAILED}: getDefaultGogSavePaths, the shell-free expansion, the winepath port and its production seam"
  - "saves::sync_saves::{sync_saves, SYNC_FLAGS, is_sync_flag, forget_timestamps, FAILED, BAD_ARGS}: GOGGame.syncSaves, the four directions, the uninstall's timestamp drop"
  - "CLI-only ops gog_default_save_paths ([{appName, alreadyDefined?, documents?}, RunnerHost]) and gog_sync_saves ([{appName, arg, locations?}, RunnerHost])"
  - "tests/saves_stub.rs (the tracer and the bad-call test over the real stub process), tests/golden_saves.rs (golden/saves replayed, 61 of 61, 9 tests)"
  - "golden/saves/deltas.json: 6 keys"
affects: [92-23, 92-25, 92-26, 92.1, 92.2]

actuals:
  tokens: 29982   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (119927 chars)
  tasks: 3
  # MEASURED: git rev-list --count 7585e3b1c4..HEAD is 5, all five 92-22 commits (the docs commit follows).
  commits: 5
plan_head_before: 7585e3b1c4fa9a884c494c264b4e1d751e79b688
plan_head_after: 3719852f8677f0998ae7eaf7bb684973017f2805

tech-stack:
  added: []
  patterns:
    - "A fact the crate cannot read (the Windows Documents folder) is an argument of the op and a port of the flow: the shell reads it, a replay answers it from the recorded seed (case_documents)"
    - "Each deltas.json key has exactly one transform in the replay (TRANSFORMS), and a test applies every transform to every case and requires it to change the cases its key names and no other"
    - "A recording lists the files a case changed: a file it does not name is compared as unchanged (before == after)"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/saves/save_path.rs
    - src-tauri/crates/gamelib-gog/src/saves/sync_saves.rs
    - src-tauri/crates/gamelib-gog/tests/saves_stub.rs
    - src-tauri/crates/gamelib-gog/tests/golden_saves.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/saves/mod.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/saves/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, GOG crate, not a shared module): as planned; gamelib-legendary is untouched and its golden_flows_other stays green"
  - "Assumption-delta 2 (Decision 2, no prefix verify or Wine env): as planned; the GOG TS calls only getWinePath, and save_path.rs names neither verify_wine_prefix nor setup_wine_env_vars"
  - "Assumption-delta 3 (Decision 3, Documents is a caller fact): as planned; boundary key gog-save-path-documents-read-by-the-caller drops the recorded shell-folder read and reg.exe query from ten win32 cases. The same argument serves macOS and Linux (the shell passes the known folder), where the TS asked its known-folder table"
  - "Assumption-delta 4 (Decision 4, ports as parameters): SavePorts { wine, documents, flavor }, with one change: PathFlavor is two facts, windows (does %VAR% expand) and windows_paths (is a path normalized as path.win32 does), because the oracle ran a Windows platform with POSIX paths (hostPath: 'posix'), as 92-21's InstallPorts.windows_paths did. PathFlavor::of(ctx) sets both from the platform"
  - "Assumption-delta 5 (Decision 5, quirks): (a) parity, reason below; (b), (c), (d) fixed after parity, one commit and key each"
  - "SaveWine::wine_path answers Result<String, ()>, not String: the oracle's winepath can reject (path--darwin--wine-winepath-rejects: the TS rejected and the op threw), and the case could not replay at parity through an infallible port. The production seam never fails (get_wine_path answers an empty text with its own fixed line); an Err answers gog_default_save_paths:failed"
  - "A corrupt saveTimestamps.json (92-14): survived, not reset. The store opens read-only, the write is refused, the sync answers what gogdl printed, one fixed warning is logged (Could not store the save timestamp of <app>) and the corrupt bytes stay. The TS reset the file and wrote on. Recorded as a store-layer difference pinned by a test, with no key: a recording cannot hold a corrupt file, and a key names cases"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan closes the GOG cloud-save half of SC1

duration: about 12h elapsed, 2026-12-12 to 2026-12-13 (cargo ran slowly beside the concurrent session)
completed: 2026-12-13
---

# Phase 92 Plan 22: GOG cloud saves Summary

**`gog_default_save_paths` and `gog_sync_saves` in Rust: remote-config save templates resolved to folders without a shell (a native path through `$VAR`, `${VAR}`, `%VAR%`, `~` and the real path, a Wine title through `winepath`, an unreadable Windows Documents left out), one gogdl `save-sync` per location with the timestamp it printed stored at `<app>.<name>`, `golden/saves` replayed 61 of 61, and the owed quirks fixed after parity: a closed set of four sync directions, no path in a log line, and no cloud-save locations for a native Linux build.**

## What was built

- **`saves/mod.rs`.** The two CLI-only runner-host ops, both strict (`deny_unknown_fields`, an app name that is not plain, a name or path over 4096 UTF-16 units, a NUL in a path, more than 1024 locations and a direction outside `SYNC_FLAGS` are the fixed `<op>:bad-args`, which echoes nothing). `SaveLocation`, `PathFlavor`, `SavePorts` (`SavePorts::production` is the launch crate's `winepath`, the caller's `documents` and the host's style). `locations` may be `null` (the TS `undefined`).
- **`saves/save_path.rs`.** `default_gog_save_paths`: the remote-config request (92-19's `get_save_sync_location`, before the install folder is checked, as the TS did), a native Linux build answering `[]` first (quirk (c)), the `__default` location for a title that lists none (clientId from `goggame-<id>.info` as JavaScript template text, so a title with none gets `undefined`), the variable map (`<?INSTALL?>`, `<?SAVED_GAMES?>`, `<?APPLICATION_DATA_LOCAL?>`, `<?APPLICATION_DATA_LOCAL_LOW?>`, `<?APPLICATION_DATA_ROAMING?>`, `<?APPLICATION_SUPPORT?>`, `<?DOCUMENTS?>`), an already-defined non-empty path kept as the renderer sent it, a known variable with no folder leaving its location out with a warning, an unknown one inserted literally with a warning, then the path: `winepath` for a title that is not native (no realpath), else `expand_path_variables`, a JS trim, a normalize (posix `path_join`, or a private port of `path.win32.normalize` with the UNC and device cases) and the real path of one that exists (`canonicalize` without the Windows verbatim prefix; on failure a warning and the path kept). `LaunchSaveWine` is `get_wine_path(.., PathVariant::Unix, ..)` over the title's `game_settings` with the runner host's environment and the Darwin release a toolkit is checked against.
- **`saves/sync_saves.rs`.** `sync_saves` in the TS order: the direction check, the three fixed answers (`gogSaves is undefined`, `no credentials`, `game info not found`), then per location the stored timestamp (`<app>.<name>` through the store's dot-path, `0` when none) as `--ts`, the `Syncing saves for <title>` line, `run_gogdl(SaveSync)` under the app's abort id with the same message prefix, observed, a Helper; a failed run logs `Failed to sync saves for <app> <error>`; a non-empty stdout is stored trimmed; the answer is everything gogdl printed on either pipe, in arrival order. `forget_timestamps(ctx, app)` is `syncStore.delete(id)`.
- **`tests/saves_stub.rs`.** The tracer over a real `gamelib-gog-stub` process: an `osx` title, the recorded remote-config exchange of `path--darwin--app-support` replayed, the native `Application Support` folder resolved through `dispatch`, the stub's `save-sync <location> <id> --os osx --ts 0 --name saves --skip-upload` argv checked, the timestamp stored; the stored timestamp is the next run's `--ts`; a bad call (a planted app name, a NUL, an extra key, a direction outside the four, the empty one, a half location) spawns nothing and echoes nothing.
- **`tests/golden_saves.rs`.** The replay (below), `case_documents` with its own test, the partition and delta tests, the planted-mismatch test, the corrupt-store test, the closed-set-before-credentials test and the no-path-in-a-log test.

Unit tests in `save_path.rs` pin the expansion (T-92-116: `$(...)`, backticks, `;`, `&`, `|`, quotes and a newline stay literal), the ASCII-only variable scan, Node's documented `path.win32.normalize` results, and the two fixed lines; `sync_saves.rs` pins the four directions.

## Replay

| What | Compared | Floor |
|---|---|---|
| `golden/saves` `path--` and `sync--` (`golden_saves.rs`) | 61 | 61 (MANIFEST count and floor; the files of the directory that are `path--` or `sync--`) |
| `golden/*` families replayed by other plans (unchanged) | - | - |

A case compares the answer and whether it threw, every gogdl call (argv, runner, environment, sanitizer, abort id, message prefix, observe, skip-error-handler, the caller's own log writers), the `winepath` questions a Wine title asked, the `[level, prefix, text]` log lines, the exchanges (a `Replay` fails on a request that differs and on one left over), and `saveTimestamps.json` before and after (a file the recording does not name must be unchanged). The seed is read back from `input.seed` (installed record and platform, the title's `goggame-<id>.info` and gogdl manifest, folders, a link, cached credentials, stored timestamps, the recorded exchanges and replies) on a canonicalized temp root. The partition test shows every case file replayed exactly once and none outside `path--` and `sync--`; a tempdir copy with one field edited fails naming the case and the field.

The tracer printed `tracer saves locations=1 stored=1`. `cargo test -p gamelib-gog -p gamelib-gog-cli` (every result ok: 97 library tests, 9 in `golden_saves`, 3 in `saves_stub`, 30 in `scaffold`) and `cargo test -p gamelib-legendary --test golden_flows_other` (24 ok) pass; clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean. Prettier sees none of the written paths (`.rs` has no parser, `deltas.json` and `.planning/` are ignored), so `cargo fmt --check` is the formatter check. `gogFixtureRedaction.test.ts` was started twice and did not finish: vitest never got past `RUN` under the load of the concurrent session's cargo (the second run hit its 900 s bound). No fixture file was added (the floor, 725, is unchanged) and `deltas.json` holds no path or token, but the vitest run is unproven.

## Deltas

Each is a commit of its own naming its `deltas.json` (D-13) and is applied by exactly one entry of `TRANSFORMS`; a test applies every transform to all 61 cases and requires it to change the cases its key names and no other.

| Key | Cases | What differs | Commit |
|---|---|---|---|
| `gog-save-path-documents-read-by-the-caller` | the ten `path--win32--*` cases | boundary: the recorded shell-folder read and `reg.exe` query are the caller's (Decision 3); `case_documents` answers what the caller would | `dbaeb69f3e` |
| `gog-save-path-manifest-parse-failure-logs-no-excerpt` | `path--darwin--default-malformed-manifest` | 92-18's line writes no V8 excerpt (same kind as `gog-install-info-parse-failure-logs-length-only`); recorded here because the line is in a file this plan does not own | `dbaeb69f3e` |
| `gog-save-path-remote-config-failure-line-names-the-axios-category` | `path--darwin--remote-config-failure` | 92-18's line writes `AxiosError: <message>` where the TS wrote the message alone (92-19's CDN line does the same under its own key); recorded here for the same reason | `dbaeb69f3e` |
| `gog-sync-saves-arg-is-a-closed-set` | `sync--darwin--any-arg`, `--empty-arg`, `--conflict` | quirk (d): only the four directions pass, the empty word included; refused before credentials, store and run with `gog_sync_saves:bad-args` | `056abeedf3` |
| `gog-save-path-logs-no-path` | `path--darwin--disabled`, `--manifest-v1`, `--no-client-id`, `--no-install-path`, `--remote-config-failure` | quirk (b): the missing-input line and the realpath warning name the title and what is missing, never a value (the realpath line has no recorded case; a unit test pins it) | `8d3a143298` |
| `gog-linux-native-builds-have-no-save-locations` | `path--linux--native` | quirk (c): `[]` and one fixed Info line, before the remote-config request | `3719852f86` |

(a), the timestamp stored even after an error, stays **parity**, and the reason is in the code and here: gogdl logs everything to stderr and prints only the timestamp, so a non-empty stdout is a timestamp it reached, and the runner's settle (`call_runner`, as the TS one) empties the stdout of a failed run, so nothing is stored after one (`sync--darwin--error-with-stdout` stores nothing, as recorded). The rule is `if !stdout.is_empty() { store }` whatever the run's result, which is only ever observable through a runner that hands back both.

**Further quirks, kept as parity (no case differs):**
- A `winepath` answer of `""` (a prefix that cannot run `winepath`) is a location with an empty folder, as in the TS; `get_wine_path` logs its own fixed line. No recording holds it. See Owed forward.
- A remote-config location that is not a `{name, location}` pair of texts makes the op answer `gog_default_save_paths:failed` (the TS threw a `TypeError`).
- A stored timestamp that is not a text (a nested object where a location named `saves` has a dotted sibling `saves.slot1`) is read as `0`; the TS would have put `[object Object]` in the argv.

## Deviations from Plan

**1. [Rule 3 - Blocking] `SaveWine::wine_path` answers `Result<String, ()>`**
- **Found during:** Task 1 (the trait), Task 2 (the replay of `path--*--wine-winepath-rejects`)
- **Issue:** the plan's port answers `String`; the oracle's `winepath` rejected in two cases and the TS op threw, which an infallible port cannot show at parity.
- **Fix:** the port is fallible; the production seam never fails; an `Err` is the op's fixed `:failed`.
- **Commit:** `01be111b0d`

**2. [Plan, not a defect] `sync--darwin--any-arg` is compared in Task 2, with the direction word it can express**
- **Issue:** the plan says a case `SaveSyncFlag` cannot express replays in Task 3, but Task 2's verify requires 61 of 61 compared.
- **Fix:** at parity the case is replayed with `--skip-upload` (the first word of the recorded one) and the same word in the recorded call, so every other facet is compared (`PARITY_UNEXPRESSIBLE`); the commit that fixes (d) removes the list and the case is compared to the refusal.
- **Commit:** `dbaeb69f3e`, `056abeedf3`

**3. [Rule 2 - Missing critical functionality] Two more deltas keys than the four planned**
- **Issue:** two lines the replay meets are 92-18's (`get_save_sync_location`): the manifest parse failure (the recording quotes V8's excerpt, which names manifest content) and the failed request (the recording has the message alone, Rust writes `AxiosError: <message>`). Neither has a key in `golden/library/deltas.json`, and the plan forbids editing `library/`.
- **Fix:** recorded as `gog-save-path-manifest-parse-failure-logs-no-excerpt` and `gog-save-path-remote-config-failure-line-names-the-axios-category`, each with one transform and the one case it differs on.
- **Commit:** `dbaeb69f3e`

**4. [Plan, not a defect] `sync--darwin--conflict` is refused with the other empty-direction cases**
- **Issue:** the plan names `''` among the refused words (T-92-118), and the conflict recording sends `''`; the key therefore names three cases, not two.
- **Fix:** the case is refused like the other two; what the conflict case showed (that gogdl's output is only passed on) the other sync cases show.
- **Commit:** `056abeedf3`

**5. [Plan, not a defect] `golden_argv.rs`'s `UNEXPRESSIBLE` is kept**
- **Issue:** 92-13 owed "drop `UNEXPRESSIBLE` when 92-22 closes the any-arg op". The entry names the *recording*, which is the TS's and still holds `--skip-upload --anything-at-all`; `SaveSyncFlag` is still the closed set of four, so the argv sweep still has to name that one call, and removing the entry makes the sweep fail. The file is not this plan's (Ownership).
- **Fix:** none; its reason text still reads "(92-22 closes the op)", which is now true.

No authentication gates.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model. T-92-116 is held by `expand_path_variables` (no shell; unit vectors), T-92-117 by the (b) fix and `no_save_log_line_carries_a_path` (it reads every log line of all 61 cases for the profile, the install folder and every resolved location), T-92-118 by `SYNC_FLAGS` before credentials (a test shows not even `gogdl auth` runs), T-92-119 by the left-out location and `documents-unreadable`, T-92-120 by the sentinel credentials (the token never reaches a saves/ line; a bad call echoes nothing), T-92-121 by (c). T-92-122 and T-92-123 are accepted as planned: the run is under the app's abort id inside `guarded`, and stdout is only a timestamp.

## Owed forward

- "92-23: uninstall calls `saves::sync_saves::forget_timestamps(ctx, app)` (TS `syncStore.delete(id)`) and never opens `GogStore::SaveTimestamps` itself."
- "92-26: the `sync_saves` hook calls `saves::sync_saves::sync_saves(ctx, host, app, flag, Some(&locations))` with `SyncDirection::flag()` and the game's `gogSaves` setting."
- "92.1: makes `syncGOGSaves` native over `gog_sync_saves` (handler checks `SYNC_FLAGS` first; zod entry goes) and deletes `save_sync.ts`; its gog arm becomes a `gogDefaultSavePaths` shim in the legendary `saveShims.ts` shape (`[{ appName, alreadyDefined, documents }]`, Documents read TS-side), scheduled to 92.2."
- "92.2: makes `getDefaultSavePath` native once the nile and sideload `''` arms are gone; the shell then supplies `documents` (gamelib-shortcuts reader on win32)."
- "92.2: a synthetic save-sync case stays owed live (gate item 4)."

Also owed, from this plan's own findings:

- **92.1 (the shim):** `gog_default_save_paths` is `[{appName, alreadyDefined?, documents?}, RunnerHost]` and answers `[{name, location}]`; `documents` is the Documents folder the TS read itself (`readWindowsShellFolder('Personal')` on Windows, `paths.knownFolder('documents')` elsewhere) or `null` when it could not; the app name must be plain, a path at most 4096 UTF-16 units with no NUL. `gog_sync_saves` is `[{appName, arg, locations?}, RunnerHost]` (`locations: null` or left out is the TS `undefined`) and answers the text gogdl printed; its rejections are the fixed `gog_sync_saves:bad-args`, `:failed`, `:shutdown`, and `gog_default_save_paths:failed`, `:bad-args`, `:shutdown`. The renderer's zod `syncGOGSaves` entry must carry the four-word enum the legendary channel has.
- **92-26:** a native Linux build now yields no save locations from `gog_default_save_paths` (quirk (c)); whatever the hook holds in `gogSaves` for one is what it passes to `sync_saves`, which syncs exactly those locations.
- **A todo for 92.2 (not filed here, the todo gate wants its three keys by hand):** `LaunchSaveWine` can answer `""` (the launch crate logs `Couldn't get wine path` and returns it), and the TS pushed that as the location. `gogdl save-sync ""` is then run. No recording holds it, so it was kept at parity; a location with an empty folder should be left out like an unreadable Documents.
- **92-18's two lines** (the manifest parse failure and the remote-config failure) are now keyed here; if 92-18's file gains its own keys, the two keys here can go with them.
- **Pipe order:** over a real process the two pipes are read apart, so `gog_sync_saves`'s answer holds both lines but the kernel orders them (`saves_stub.rs` asserts the contents, not the order); the golden replay compares the order the scripted chunks arrive in.
- **Live:** nothing here ran a real `gogdl save-sync` (the 92-07 transcripts are synthetic and owed live, gate item 4), a real Windows registry read, or a real Wine prefix's `winepath`.

## Self-Check: PASSED

The four created and two modified files exist, the five task commits (`01be111b0d`, `dbaeb69f3e`, `056abeedf3`, `8d3a143298`, `3719852f86`) are ancestors of HEAD, and `cargo test -p gamelib-gog -p gamelib-gog-cli`, `cargo test -p gamelib-legendary --test golden_flows_other`, clippy with `-D warnings` and `cargo fmt --check` are clean. Three `fix(92-22)` commits touch `deltas.json`, all newer than the `at parity` commit; no 92-22 commit touches `lib.rs`, `ctx.rs`, `Cargo.toml`, `stores.rs`, `library/`, `gamelib-legendary/` or `save_sync.ts`. The tests ran in a private target directory because the shared one was held by the concurrent session's `cargo` for over an hour. STATE.md position fields were not advanced (the concurrent session owns them); ROADMAP.md got the `92-22-PLAN.md` line and the 22/26 count by hand, and the collective `92-02..92-26` line stays unticked. `graphify update .` ran.
