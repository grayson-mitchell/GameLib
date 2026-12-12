---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 18
subsystem: rust-port
tags: [rust, gog, library, refresh, single-flight, overlay, mirror, golden, shutdown, d-09, d-11, d-13, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-15 auth::credentials::get and user::is_logged_in; 92-14 the request builders (galaxy_releases_request, gamesdb_request, remote_config_request), send, stores::{cache, store}, the runner seam; 92-09 golden/library (93 cases, MANIFEST floor 93); 92-17 auth::logout (the sign-out the sign-out-mid-pass case drives); 92-03 crate layout (LibraryState, MirrorState cells, SLICE, scaffold)"
provides:
  - "library::LibraryState / LibraryInner (rev, library, installed_games, missing), LibraryEvent and LibraryState::observe (testing seam), load_local, stored_games"
  - "library::refresh::{begin, refresh, RefreshEnd, RefreshOptions, MAX_REFRESH_PASSES}: the single-flight refresh, joined at call time"
  - "library::overlay::{overlay_entry, refresh_installed, games_list, game_info, install_and_game_info, apply_mac_arch, REDIST_APP_NAME}"
  - "library::gamesdb::{get_galaxy_library, Batch, get_gamesdb_data, gog_to_unified_info, get_save_sync_location} and library::info_file::read_info_file"
  - "mirror::{commit (crate), snapshot, resend_full, wait_idle, queued, full_pending, overflows, GogMirrorFrame, GogSnapshot, FULL_FRAME_LOG, GOG_MIRROR_FRAME_CHANNEL, GOG_MIRROR_QUEUE_CAP}"
  - "CLI-only ops gog_refresh (runner host), gog_refresh_installed, gog_games_list, gog_game_info, gog_apply_mac_arch, gog_library_snapshot"
  - "tests/library_golden/mod.rs (the replay rig and the 92-18/19/20 partition), tests/golden_library.rs, tests/mirror.rs, tests/refresh_flight.rs"
  - "golden/library/deltas.json: gog-library-log-no-response-body, gog-gamesdb-404-keeps-cached-entry, gog-install-and-game-info-reads-a-copy, gog-library-reconciles-install-state-and-marks-missing-folder"
affects: [92-19, 92-20, 92-21, 92-22, 92-23, 92-24, 92-26, 92-25]

actuals:
  tokens: 57400   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (229437 chars)
  tasks: 3
  # MEASURED: git rev-list --count 896091a5a5..HEAD is 6 and all six are 92-18 commits (the docs commit follows).
  commits: 6
plan_head_before: 896091a5a5f72372a4b4d2f59a5a4d119a4b02df
plan_head_after: 7493d71fba519b7a21c65f69ab567d41b3be7cf9

tech-stack:
  added: []
  patterns:
    - "A refresh is joined or started when it is CALLED (a non-async fn that returns the future), as the TS refresh() registers refreshInFlight before its first await, so a hook that calls it from inside a pass joins the flight that is in flight"
    - "A read of a store's change count follows a barrier: StoreHost::post answered after every change already queued, waited on a blocking thread so a paused test clock cannot run it out"
    - "The in-memory api-info batch is the TS Map: stored entries keep their nested __timestamp object, entries set in the pass carry literal dotted timestamp keys; commit writes one Op::Replace with the timestamps nested"
    - "A replay rig compares a recorded timeline by writing the same words from the Rust run (runner call, request, batch step, store write, retry sleep) through an observer, and each log line at the timeline position it was written at"
    - "A delta over a log line is applied to what is EXPECTED from the recording's own facts (the status of the recorded failing exchange), never read back from Rust's line"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/library/refresh.rs
    - src-tauri/crates/gamelib-gog/src/library/gamesdb.rs
    - src-tauri/crates/gamelib-gog/src/library/overlay.rs
    - src-tauri/crates/gamelib-gog/src/library/info_file.rs
    - src-tauri/crates/gamelib-gog/tests/library_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_library.rs
    - src-tauri/crates/gamelib-gog/tests/mirror.rs
    - src-tauri/crates/gamelib-gog/tests/refresh_flight.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/library/mod.rs
    - src-tauri/crates/gamelib-gog/src/mirror.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/library/deltas.json
    - .planning/todos/pending/2026-11-24-library-install-state-disagrees-with-disk-racine-bloody-hell.md

key-decisions:
  - "Assumption-delta 1 (clear generation, Decision 1): one host listener counts every Clear applied to gog_library or gog_api_info, whoever made it; each read follows a StoreHost::post barrier (2 s bound, no answer is taken for a clear). A clear of a cache that holds nothing changes nothing in the host and is not counted (the TS counted every clear() call), so a pass also reads isLoggedIn going false as a sign-out: the one clear that matters on empty caches. The replay plants a key before each recorded clear so each one empties something"
  - "Assumption-delta 2 (overlay computed, never stored, Decision 2): library entries are the persisted ones and the overlay is applied at every read, frame and push. The TS kept the overlay in the in-memory entries set at load, so a seeded or kept entry older than the installed list (mac-arch--darwin--cached-and-stored) differs; the replay expects the overlay on the recorded in-memory entries"
  - "Assumption-delta 3 (cell split, Decision 3): gog_apply_mac_arch takes the verdict as an argument; a refresh carries the mac_arch the entry already has (in memory, else persisted) where the TS read macArchStore, so the crate never opens the TS-only store"
  - "Assumption-delta 4 (partition, Decision 4): init-- (14) goes to 92-20; CASES_92_19 is empty, measured: no refresh--, overlay-- or mac-arch-- case makes the offline-installer check's runner call, build request or manifest write. The partition is 32 / 47 / 14 = 93"
  - "Assumption-delta 5 (D-09, Decision 6): reconciled both ways and with the disk, the path never rewritten, one Warning when a game becomes missing; the delta covers the twelve cases that seed an installed game with no folder, not only the two premise cases"
  - "Assumption-delta 6 (the commit, Decision 2): one commit per pass from the changes the pass told it, so the tracer is one frame; a discarded pass still commits what it set in memory (the TS did not roll the in-memory library back)"
  - "Not in the plan: gog_refresh takes [{ disableLogs? }, host] (the TS read the global setting, which the crate never reads); the batch commit nests the timestamps (the TS wrote literal dotted top-level keys that no reader could find); a missing token or user id in the credentials is the one fixed 'There was an error Loading games library' line with no request; the Games List sort is an approximation of localeCompare; the Games List never claims the runner log's rotation (the runner's writer owns it)"
  - "Quirk (b), kept as parity: an empty page after a full one empties the whole list and nothing is written, because an empty 200 page cannot be told from a truncated listing and writing page one alone drops the games of page two (debug/gog-offline-empties-cache.md); T-92-93 holds either way"
  - "Quirk (g), kept as parity: the in-pass api-info cache never serves an entry from an earlier run (its timestamp is nested, the lookup is literal), so every pass asks GOG again; making it hit would show metadata up to six hours old. Quirk (h) (install-info--darwin--unknown-app) is install info, 92-19's"

patterns-established:
  - "golden_library.rs is one family replay: every 92-18 case at the floor, a partition test over the three owners, one test per delta naming the cases whose recorded facts it covers, and an edit-proof test that fails naming case and facet"
  - "tests/library_golden/mod.rs is the rig 92-19 and 92-20 replay their prefixes over: Rig, Expect (the recording with the caller's deltas applied), CaseHooks { drive, expect }, quick() for tests that are not replays"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan closes the library core half of SC1

duration: 3h40m  # by file clocks, 2026-12-12
completed: 2026-12-12
---

# Phase 92 Plan 18: GOG library core Summary

**The Rust GOG library: a single-flight refresh that writes the two caches once and sends one mirror frame, the installed overlay computed at every read, and `mirror.rs` as the one commit point for the 92.1 mirror, with `golden/library` replayed at 32 cases and four named deltas, D-09 last.**

## What was built

- `mirror.rs`: `commit` is the one write path (rev +1 and one `gogLibraryChanged` frame `{ rev, full, games, installed, removedGames, removedInstalled }` per changing write, none for a no-op), a 64-frame queue that collapses to one resend-full flag, one writer thread that holds no library lock while it writes and a `gog-mirror` registrant only while frames are queued, and one Info line per full frame. With no UI the revision moves and nothing is queued.
- `library/refresh.rs`: `begin` joins the flight in flight or starts one (a task holding `gog-library-refresh`, ended by the shutdown token); a flight runs at most three passes; a pass is the TS pass in the TS order (installed overlay, load, redist entry, online and credentials checks, galaxy listing, per-game gamesdb with five tries and 2 s waits, the in-memory batch, the all-fail guard, one batch commit and one `games` write, the `Games List` to the gog runner log).
- `library/overlay.rs`, `gamesdb.rs`, `info_file.rs`: the overlay and its reads, the galaxy and gamesdb reads and the unified entry, the cloud-save lookup, the `goggame-*.info` reader.
- Replay: `tests/library_golden/mod.rs` (the rig and the partition), `golden_library.rs` (compared 32 floor 32), `mirror.rs` (10 tests), `refresh_flight.rs` (6 tests).

## Replay

`golden/library core replay compared 32 floor 32`; the partition is 32 (`refresh--` 22, `overlay--` 7, `mac-arch--` 3) / 47 (92-19: the reads, `offline-installer--` 6 included) / 14 (`init--`, 92-20) = the manifest's 93, floor untouched. The tracer prints `tracer refresh--darwin--single-pass frames=1`. Every case compares `result`, the runner calls, the requests (a `Replay`, left-overs fail), the timeline in the recording's words, the logs with their timeline positions, the retry sleeps (and the paused clock's elapsed time against their sum), the `emits`, the gog runner log, `store.before` and `store.after`, the in-memory library and installed map, the files under `<CONFIG>` and the case's `extra`. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green, `cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check -p gamelib-gog` are clean. Counts (this plan's targets): lib 77, `golden_library` 16, `mirror` 10, `refresh_flight` 6, `scaffold` 30; `jest` over `gogFixtureRedaction.test.ts` passes (20 tests, FILES_FLOOR stays 725: no fixture was added).

## Deltas

| key | cases | what differs |
|-----|-------|--------------|
| `gog-library-log-no-response-body` | `refresh--darwin--all-fetches-fail` (16 lines), `refresh--darwin--gamesdb-404` (1), `refresh--darwin--partial-fetch-failure` (5) | the TS logged `error.response?.data` (the server's body, `[object Object]`); Rust writes the prefix and axios's category text (`Request failed with status code <n>`); the expected status is read from the recorded failing exchange |
| `gog-gamesdb-404-keeps-cached-entry` | `refresh--darwin--gamesdb-404` (replays as recorded: nothing cached) | a 404 is a failed fetch: counted for the all-fail guard, the cached entry kept, not retried; two tests over edits of the case's seed pin the kept entry and the guard |
| `gog-install-and-game-info-reads-a-copy` | `overlay--darwin--install-and-game-info-mutates-cache` (replays as recorded) | reads answer copies; a test pins that the persisted list, its file bytes and the in-memory library carry no install field after a read whatever the caller does to the answer |
| `gog-library-reconciles-install-state-and-marks-missing-folder` | the twelve `D09_CASES` (the two `premise: D-09` cases and ten others that seed an installed game with no folder), plus `offline-installer--darwin--missing-folder-skipped` for 92-19 | one Warning per game that becomes missing, `missingInstallFolders` on a full frame and the snapshot and on an incremental frame when it moved, a stale `is_installed: true` with no record reads not installed (the redist entry is left alone); the path is never rewritten |

The two log lines, verbatim: `gog library mirror: full frame sent rev=<n> games=<n>` (Info, `Gog`) and `gog library: install folder missing for <appName>` (Warning, `Gog`).

Commits: D-09 is the newest `fix(92-18)`; the four delta commits are `0b8ed2b5a0`, `ede3ff853b`, `e875a2ab92`, `7493d71fba`, each naming `deltas.json`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] A sign-out with empty caches would not have stopped a pass**
- **Found during:** Task 1 (reading `StoreHost::apply`)
- **Issue:** the plan counts clears through the host listener, but a `Clear` of an empty store is a no-op that queues no change, so a sign-out during a first-ever refresh (empty caches) would be missed and the pass would write a library for a signed-out account (T-92-91).
- **Fix:** a pass also reads `isLoggedIn` going false as a clear (assumption-delta 1); the replay plants a key before each recorded clear so each counts.
- **Files modified:** `library/refresh.rs`, `tests/golden_library.rs`. **Commit:** 9c281e1e21.

**2. [Rule 1 - Bug avoided] The TS's api-info commit wrote literal dotted timestamp keys at the top level**
- **Found during:** Task 1
- **Issue:** `Object.fromEntries(in_memory_store)` wrote `"__timestamp.gog_<id>"` as top-level keys, which the dot-path store never reads back.
- **Fix:** `Batch::commit` nests them under `__timestamp` in one `Op::Replace`. The in-pass behaviour (quirk (g)) is unchanged.
- **Files modified:** `library/gamesdb.rs`. **Commit:** 9c281e1e21.

**3. [Rule 2 - Missing critical functionality] No path or error text in a new log line**
- **Found during:** Task 1
- **Issue:** the TS logged an info-file path and a parse error text; the crate's rule (T-92-90) is fixed words only.
- **Fix:** `Error reading goggame-<id>.info, could not complete operation`, `Error reading goggame-<id>.id, not adding buildId to game metadata`, and `GOG library: <what> could not be saved` for a store that refuses a write (a line the TS never had; it threw). No recorded case holds these lines.
- **Files modified:** `library/info_file.rs`, `library/mod.rs`. **Commit:** 9c281e1e21.

### Plan wording that did not meet the measurement

- **`CASES_92_19` is empty.** The plan expected a case showing the offline-installer check acting to move; none of the 32 does.
- **The delta for D-09 covers twelve cases, not the two `premise: D-09` ones.** Ten more cases seed an installed game whose folder does not exist (the real-exchange refresh cases seed Balrum and Bloody Hell that way), so Rust writes the Warning there too; the replay expects it from the recording's own seed.
- **Delta (c) changes no code.** The deployed store returns a fresh object per read, so the recording already shows no install fields in the store; Rust's reads were copies from the first commit. The commit adds the key, the reason and the pinning test.
- **Task 1's commit carries the whole flight and the whole of `library/`** (the tracer runs through them); Task 2's commit adds the 32-case replay, the flight and drain tests and the mirror cap and registrant tests. The tests were split by task, the source was not.

## Quirks

(a) gamesdb 404: delta. (b) empty page two: parity, reason above. (c) copies: delta. (g) a seeded api-info entry is never used inside a pass: parity, reason above. (h) `install-info--darwin--unknown-app` (the real transcript exits 1, so the "Game doesn't support content system api" branch is not reached): not this plan's, it is install info; 92-19 decides.

## Authentication Gates

None.

## Known Stubs

None. `library::check_for_offline_installer_changes` is an empty async function by design: it is the call site 92-19 fills (library.ts:465-467), and no 92-18 case depends on it.

## Threat Flags

None beyond the plan's threat model (T-92-90 to T-92-96): no endpoint, auth path, file access or schema at a trust boundary was added. T-92-90 is held by the log-body delta and the fixed-word lines; T-92-91 by the listener, the barrier and the sign-out read; T-92-92 by the registrant, the token race and the drain tests; T-92-93 by the all-fail guard (404 included); T-92-94 by the writer holding no library lock; T-92-95 by the mark-only D-09.

## Owed forward

- "92-19: adds ops, arms and `mod` lines to `library/mod.rs` only; puts the offline-installer check in its own file, called at the head of `library::load_local`; replays `PREFIXES_92_19`/`CASES_92_19` in its own binary over `tests/library_golden/mod.rs` (the D-09 premise case under the D-09 key); never edits `refresh.rs`, `gamesdb.rs`, `overlay.rs`, `info_file.rs` or `mirror.rs`."
- "92-20: replays `init--` in its own binary over `tests/library_golden/mod.rs`; boot init calls `library::refresh::refresh` and `overlay::apply_mac_arch`."
- "92-19 … 92-23: every GOG library or installed-map write goes through `mirror::commit`."
- "92.1: the shell emits `gogLibraryChanged`; the TS `GogLibraryMirror` validates its keys (with `missingInstallFolders`) strictly; reachability tests pin `gog library mirror: full frame sent` and `gog library: install folder missing for`; the D-09 todo closes once the Rust library serves the app."

Also owed, from this plan's own findings:

- **92-19:** the file to fill is `library::check_for_offline_installer_changes` in `library/mod.rs` (an empty async fn at the head of each installed game's load, called when online); `tests/library_golden/mod.rs` reads text bodies only (a `bodyBase64` exchange is refused naming the case) and refuses `installInfo`/`privateBranches` seeds: extend both there. `PREFIXES_92_19` lists 13 prefixes (47 cases) and `D09_CASES` in `golden_library.rs` is 92-18's list of the cases it expects the Warning in; 92-19's own cases that seed an installed game with no folder need the same expectation under the D-09 key.
- **92-21:** `withdraw_install_after_setup_failure` (92-16) and every install-flow write of `installed.json` call `library::overlay::refresh_installed(ctx)` afterwards, which loads the map, commits one frame and keeps the missing-folder set current; the in-memory library entry of a newly installed game is set through `LibraryInner::set_game` and `mirror::commit`.
- **92-20 and 92.1:** `gog_refresh` takes `[{ disableLogs? }, host]`; the shell supplies `disableLogs` from the global setting. The runner log's rotation belongs to the runner's own writer: this crate never claims it (`rotate: false`), so the shell must keep rotating the gog runner log at boot.
- **92.1:** boot ordering: the version-change cache clear is ordered before or serialized with the startup `gog_refresh`; the listener already makes a clear that lands in a pass drop its batch, but a clear that lands before the pass's generation read is not seen as a clear (nothing in the pass predates it).
- **92-17 note kept:** `logout.rs` reads the library `games` key and `installed.json`'s `installed[].appName`; neither was renamed.
- **92-25:** the four delta keys above belong in the phase's delta ledger.

## Self-Check: PASSED

The eight created files, the four modified ones and `golden/library/deltas.json` exist, and the six task commits (`9c281e1e21`, `537af041f6`, `0b8ed2b5a0`, `ede3ff853b`, `e875a2ab92`, `7493d71fba`) are ancestors of HEAD. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green with `golden/library core replay compared 32 floor 32` and no `pending delta`; clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean; `pnpm planning-gates` passes (12/12) with the annotated todo. Prettier ignores `deltas.json` and the planning files (`ignored: true`) and has no parser for the `.rs` paths, so `cargo fmt --check` is the formatter check. The acceptance greps hold: seven `gog_*` arms in `library/mod.rs`, the full-frame line once in `mirror.rs`, no `reqwest` or `std::env` in `gamesdb.rs`, `MAX_REFRESH_PASSES` and one `register("gog-library-refresh")` in `refresh.rs`, one `gog library: install folder missing for` in `overlay.rs`, `deltas.json` holding four keys, `## 92-18` in the todo, four `fix(92-18)` commits each naming `deltas.json`, the D-09 commit the newest. No 92-18 commit names `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs`, `runner.rs`, `http.rs`, `stores.rs`, `tests/common/mod.rs` or `auth/`. STATE.md was not touched (the concurrent session owns its position fields); ROADMAP.md got the `92-18-PLAN.md` line and the 18/26 count by hand, and the collective `92-02..92-26` line stays unticked.
