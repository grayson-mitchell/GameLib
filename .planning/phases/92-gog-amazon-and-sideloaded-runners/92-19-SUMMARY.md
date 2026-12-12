---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 19
subsystem: rust-port
tags: [rust, gog, library, install-info, builds, branch-password, updates, offline-installer, manifest, golden, d-13, d-17, d-20, d-21]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-18 library core (LibraryState, refresh, overlay, mirror::commit, the replay rig and the 92-18/19/20 partition); 92-15 auth::credentials::get and user::is_logged_in; 92-14 the request builders (builds, meta, products, v2/games), send, stores::{cache, store}, run_gogdl; 92-13 parse::output (install_info, import_data), command::{InfoArgs, Secret}; 92-09 golden/library (93 cases)"
provides:
  - "library::install_info::{install_info, install_info_for, install_info_key, ui_languages, InstallOptions}: gogdl info, cached per game, platform, branch and build"
  - "library::branches::{get_builds, password_of, branch_password, set_branch_password}: the builds list and the private branch password (a Secret)"
  - "library::updates::{list_updateable, meta_response, check_for_game_update, check_for_linux_installer_update, change_pinned_status, LinuxInstaller}"
  - "library::reads::{is_native, launch_options, executable, product_api, linux_installer_languages, games_data, reqs_array, extra_info, is_plain_app_name}"
  - "library::offline_installer::{check_for_offline_installer_changes, list_installed_products}, called at the head of load_local"
  - "library::manifest::{create_missing_gogdl_manifest, restore, MANIFEST_INFLATE_CAP, inflate_capped}: the gogdl manifest restore 92-20's boot reuses"
  - "12 CLI-only ops: gog_install_info, gog_list_updateable, gog_change_pinned_status, gog_branch_password_get, gog_branch_password_set, gog_is_native, gog_launch_options, gog_executable, gog_product_api, gog_linux_installer_languages, gog_check_offline_installer, gog_extra_info"
  - "tests/golden_library_reads.rs (47 cases, 24 tests) and the rig extensions in tests/library_golden/mod.rs (install-info and private-branch seeds, base64 bodies, ordered seed files, 92-19 online default)"
  - "golden/library/deltas.json: gog-install-info-key-omits-branch-password, gog-linux-update-unknown-is-not-an-update, gog-install-info-parse-failure-logs-length-only, gog-update-cdn-failure-logs-the-axios-category; the D-09 key's text extended"
affects: [92-20, 92-21, 92-22, 92-23, 92-24, 92-25, 92.1]

actuals:
  tokens: 40400   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (161708 chars)
  tasks: 3
  # MEASURED: git rev-list --count d75d584ccc..HEAD is 5 and all five are 92-19 commits (the docs commit follows).
  commits: 5
plan_head_before: d75d584ccc857fab4db3359a83bd235d124b1d9d
plan_head_after: 770c286ad6ba1ceb900024f72244d6e773fb91f0

tech-stack:
  added: []
  patterns:
    - "A secret that must reach a child process is a command::Secret from the store to the argv: Debug is <redacted>, expose() is called at the argv, the builds query and the one op that answers it, and a planted-sentinel test searches every log, answer, error and cache key for it"
    - "An op whose arguments end in the runner host and whose middle ones are optional pads the missing ones with null before the strict tuple decode (pad_host_args), so the scaffold's arm scan still sees the host in the decode type"
    - "A recorded state the Rust model cannot hold (a library entry that says installed with no installed record) replays with the record the entry's own install holds put in the installed map, and the delta text says so"
    - "A delta over a log line is applied to what is EXPECTED from the case's own recorded facts (the scripted stdout's length, the recorded exchange's status), never read back from Rust's line"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/library/install_info.rs
    - src-tauri/crates/gamelib-gog/src/library/branches.rs
    - src-tauri/crates/gamelib-gog/src/library/updates.rs
    - src-tauri/crates/gamelib-gog/src/library/reads.rs
    - src-tauri/crates/gamelib-gog/src/library/offline_installer.rs
    - src-tauri/crates/gamelib-gog/src/library/manifest.rs
    - src-tauri/crates/gamelib-gog/tests/golden_library_reads.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/library/mod.rs
    - src-tauri/crates/gamelib-gog/tests/library_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_library.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/library/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, manifest restore): lives in library/manifest.rs; 92-20 depends on 92-19 and calls create_missing_gogdl_manifest. It writes the manifest whole or not at all (a file beside it, then a rename), only to manifests/<app>, and its failure lines carry a fixed reason or the length of an unparseable import stdout, never an error text"
  - "Assumption-delta 2 (Decision 2, UI language): the catalog's (launch.engine.i18n.language(), underscore spelled as hyphen), then en; the catalog is a type tests cannot build (no gamelib-i18n dependency), so install_info_for takes the languages and the replay of install-info--darwin--preferred-language hands it the seed's [de, en]"
  - "Assumption-delta 3 (Decision 3, tokens): get_builds, check_for_game_update, meta_response and product_api take Option<&Secret>; list_updateable and the offline check fetch it through auth::credentials::get and pass it down; no op takes a token"
  - "Assumption-delta 4 (Decision 4, the password answer): only gog_branch_password_get answers it, and the planted-password test finds it nowhere else"
  - "Assumption-delta 5 (Decision 5, no idle bound on info): RunOptions::idle_timeout stays None; guarded ends the op at exit"
  - "Assumption-delta 6 (Decision 6, store URL): affiliate_store_url rewrites the host and sets one as parameter by hand over the form-urlencoded rules, with unit tests (an as already there is replaced and a repeat dropped, port and credentials kept)"
  - "Quirk (h) of 92-18, kept as parity: install-info--darwin--unknown-app exits 1, so the 'Game doesn't support content system api' stub is returned only for a run that exits 0 with that stderr line, as in the TS (the recorded real transcript returns null). The stub itself is replayed by install-info--darwin--no-content-system-api"
  - "92-13's one quirk assigned here (info passes the branch 'null' for none) is the mapping InfoArgs::branch Option does: no delta, the cache key still carries the word null as before"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan closes the library-reads half of SC1

duration: about 5h elapsed, 2026-12-12
completed: 2026-12-12
---

# Phase 92 Plan 19: GOG library reads Summary

**The Rust GOG library reads: `gog_install_info` runs `gogdl info` once and caches it under a key that no longer holds the branch password, builds, update checks, the pinned flag, the offline-installer check and the gogdl manifest restore at parity, `golden/library` replayed at 47 more cases (the whole of it but 92-20's boot `init--`), and four named deltas.**

## What was built

- `library/install_info.rs`: `install_info` in the TS order (cache, offline, signed out, no game data, one `gogdl info` run under abort id the app, one library refresh when the library lacks the game, the cloud-save location, `folder_name` and `gog_save_location` onto the library entry through `set_game` and `mirror::commit`, language and size sums with JS `||`, cache write, answer). The no-content-system stub, the parse-failure line (length only) and the cache hit are replayed.
- `library/branches.rs`: `get_builds` (the stored password in the query as a `Secret`, the token as a bearer), `branch_password`, `set_branch_password` (which also drops the app's cached install info).
- `library/updates.rs`: `list_updateable` (credentials once, pinned skipped with the Warning, Linux against the installer's version, the rest against the manifest etag), `meta_response` (each CDN URL tried, a failure one Debug line), `check_for_game_update`, `change_pinned_status` (installed record, installed store, frame, `pushGameToLibrary`).
- `library/reads.rs`: `is_native`, `launch_options`, `executable` (the TS throw texts as the op error, `join_path` per platform), `product_api`, `linux_installer_languages`, `games_data`, `reqs_array`, `extra_info`, `is_plain_app_name`.
- `library/offline_installer.rs`: `list_installed_products` (a hand-written matcher for the unanchored `goggame-<digits>.info`), the DLC list and gogdl manifest rewrite, the build-id change that removes and restores the manifest. `load_local` calls it first for each installed game while online (`check_into`, into the pass's own `Change`).
- `library/manifest.rs`: `create_missing_gogdl_manifest` (skip if present or Linux; `import`, builds, meta, gen-2 inflate capped at `MANIFEST_INFLATE_CAP`, `HGL*` fields, atomic write).
- `library/mod.rs`: 12 `cli_only_ops` arms (`gog_install_info`, `gog_list_updateable` and `gog_check_offline_installer` also `runner_host_ops`), `LibraryEvent::StoreSetKeyed`, the module lines, the `load_local` head call.
- Replay: `tests/golden_library_reads.rs` over the shared rig.

## Replay

`library reads compared 47 floor 47`: the 13 prefixes of `PREFIXES_92_19` (install-info 15, offline-installer 6, updates 9, extra-info 4, is-native 3, builds 2, executable 2, and one each of branch-password, branches, launch-options, linux-installer-languages, pinned-status, product-api). `golden/library core replay compared 32 floor 32` is unchanged, the manifest floor (93) and `gogFixtureRedaction`'s `FILES_FLOOR` (725) are untouched (no fixture was added; jest over it passes, 20 tests). `CASES_92_19` stays empty. The tracer prints `tracer install-info miss runs=1 hit runs=0`. No `pending delta` is left.

Counts: lib 84, `golden_library_reads` 24, `golden_library` 16, `mirror` 10, `refresh_flight` 6, `scaffold` 30. `cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check -p gamelib-gog` are clean. Prettier ignores `deltas.json` (`ignored: true`) and has no parser for `.rs`, so `cargo fmt --check` is the formatter check.

Behavior tests besides the replay: a case with one field edited fails naming the case and the field (12 facets); a planted `pw-PLANTED-19` is in the `gogdl info` argv once and in no log, answer, error, cache key or `Debug`; `gog_branch_password_set` with an empty app, a password past 1024 UTF-16 units (a 513-character emoji string included) or a wrong argument is `gog_branch_password_set:bad-args` and stores nothing; every read op refuses a missing, extra, mistyped or non-plain argument with the fixed text and never echoes it; an app name with a separator or `..` writes no manifest and makes no run; a gen-2 manifest past the cap writes nothing and is one fixed line; the manifest restore leaves the very files the recorded `init--` gen-1 and gen-2 cases left on disk.

## Deltas

| key | cases | what differs |
|-----|-------|--------------|
| `gog-install-info-key-omits-branch-password` (quirk d) | `install-info--darwin--private-branch-password` | the key ends where an empty password would and holds no password or `<TOKEN>`; setting a password drops the app's `<app>_` install-info keys (not `10_`'s for `1`), so the next read runs `info`; the builds query and the `info` argv keep the password |
| `gog-linux-update-unknown-is-not-an-update` (quirk e) | `updates--darwin--linux-no-product-api` | only another installer version is an update; no product answer or no Linux installer is not (`Found 0 game(s) to update`) |
| `gog-install-info-parse-failure-logs-length-only` | `install-info--darwin--unparseable-stdout` | `stdoutLength: <N>` where the TS logged V8's parse error, which quotes gogdl's stdout; N is read from the case's scripted stdout |
| `gog-update-cdn-failure-logs-the-axios-category` | `updates--darwin--cdn-error-is-304` | `AxiosError: Network Error` where the TS logged `connect ECONNREFUSED <host>:<port>`; a response status is logged as recorded |
| `gog-library-reconciles-install-state-and-marks-missing-folder` (92-18's, text extended) | eleven more cases: `offline-installer--darwin--missing-folder-skipped`, `pinned-status--darwin`, the nine `updates--` cases | the same Warning from the overlay load; and `executable--darwin`, `executable--win32`, `launch-options--darwin` replay with the record their entries' `install` holds put in the installed map first (they were recorded with an entry that says installed and no record, which Rust reads as not installed) |

Commits: `7d62f610b5`, `16cad9349a`, `1c453bb112`, `770c286ad6`, one per delta, each naming `deltas.json`.

## API coverage (for COVERAGE.md; replayed endpoints only)

content-system `products/{id}/os/{os}/builds?generation=2&_version=2` (+ `&password=`), the build meta URL (`If-None-Match`, 200 or 304), api.gog.com `products/{id}?locale=<lang>[&expand=downloads|changelog]` and `v2/games/{id}?locale=en-US`; gogdl `info` (`--os`, `--branch`, `--build`, `--password`), `import <folder>` and `auth` through `credentials::get`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The replay rig and 92-18's deltas test are edited**
- **Found during:** Task 1 and Task 3
- **Issue:** the plan's Ownership says never to edit `tests/library_golden/mod.rs` or `tests/golden_library.rs`, but 92-18's own Owed forward (and the dispatch) say the rig reads text bodies only and refuses `installInfo` and `privateBranches` seeds and is to be extended there, and the rig's `LibraryEvent` match is exhaustive. `golden_library.rs`'s `deltas_json_names_exactly_the_deltas_this_file_names` asserts the key set of `deltas.json` equals its own four, which Task 3's four new keys break.
- **Fix:** the rig gains the `StoreSetKeyed` arm, the two seeds, base64 bodies (92-20 will need them), the 92-19 online default (a case was recorded online unless it says so: `OFFLINE_92_19`), and the seeded `files` read in the recording's key order (the loaded case sorts them, which reordered a rewritten manifest). `golden_library.rs` asserts its four keys are present and any other key is a `gog-` one; `golden_library_reads.rs` pins the whole set.
- **Files modified:** `tests/library_golden/mod.rs`, `tests/golden_library.rs`. **Commits:** `44242bcafb`, `7d62f610b5`.

**2. [Rule 2 - Missing critical functionality] App names are validated before they become a URL, a path or an argv word**
- **Issue:** the TS passed any string; `https://api.gog.com/products/<app>` and `gogdl info <app>` built from a renderer string are an injection (`../`, `?x=`, a leading `-` as a flag).
- **Fix:** `reads::is_plain_app_name` (ASCII letter or digit first, then letters, digits, `-`, `_`, up to 128) on every op that takes an app name except the two password ops (settings.ts parity: non-empty, 4096); a failure is the fixed `<op>:bad-args`, never echoed.
- **Files modified:** `library/reads.rs`, `library/mod.rs`. **Commit:** `44242bcafb`.

**3. [Rule 2 - Missing critical functionality] The manifest write is atomic and the inflate is capped**
- **Issue:** the TS wrote the manifest with `writeFileSync` (a crash mid-write left half a file gogdl then fails on) and `unzipSync` had no ceiling.
- **Fix:** a file beside it and a rename; `inflate_capped` stops one byte past `MANIFEST_INFLATE_CAP` (256 MiB), with a unit test over a 16 MiB zero bomb under a 1 MiB cap.
- **Files modified:** `library/manifest.rs`. **Commit:** `44242bcafb`.

**4. [Rule 3 - Blocking] The install-info language is a parameter of `install_info_for`**
- **Issue:** the replay of `preferred-language` needs the UI language `de`, and `Catalog` is a type `gamelib-gog` cannot name (no `gamelib-i18n` dependency, and `Cargo.toml` is not this plan's).
- **Fix:** `install_info` is `install_info_for` over `ui_languages(ctx)`; the replay calls `install_info_for` with the seed's languages for that case. The dispatch path is replayed by every other install-info case.
- **Commit:** `44242bcafb`.

### Plan wording that did not meet the measurement

- **Tasks 1 and 2 are one commit.** The tracer (`gog_install_info`) shares `library/mod.rs` and the replay rig with the reads, and cutting the tracer's version out of them needs those tracked files reverted to an earlier content, which this concurrent checkout's rules forbid. The tracer was run end to end (`tracer install-info miss runs=1 hit runs=0`, the real `info-1769415595-osx` transcript) before the other reads were built on it; the combined commit is `44242bcafb`. The three Task 3 steps are four commits (the plan's "remaining pending deltas" were two cases, one commit each).
- **The branch password reaches the key at no point after Task 3.** Task 2 replayed the key at parity (the recording's `<TOKEN>` suffix) and Task 3 removed it, as planned; because Tasks 1 and 2 are one commit, the parity state exists only in the working tree before `7d62f610b5`.
- **`refresh.rs` is not edited.** `load_local` already took the pass's `change` and `host`, so `check_into` is called from it directly.
- **92-13's assigned rows.** The only row for this plan (`info` passes the branch `'null'` for none) is the `InfoArgs::branch` mapping, so no delta; the other import quirk (V8's parse text) is 92-23's.

## Quirks

(a) to (c) and (g) are 92-18's. (d) delta, (e) delta, (h) parity, reason above. New here, kept as parity: a gogdl `info` that exits 0 with an empty stdout and the content-system stderr line returns the stub, and any other empty stdout is `null`; `gogdl info` has no idle bound; a branch name with a dot nests in the install-info cache the way the TS key did (the dot-path store), which only shows for a branch such as `beta.1`.

## Authentication Gates

None.

## Known Stubs

None. `library::check_for_offline_installer_changes` (92-18's empty stub) is replaced.

## Threat Flags

None beyond the plan's threat model. T-92-97 is held by the `Secret`, the key delta and the planted-password test; T-92-98 by `axios_message()` only and the CDN delta; T-92-99 and T-92-100 by `is_plain_segment`, the capped inflate and the atomic write (each with a test); T-92-101 by the strict decode and the fixed `bad-args`; T-92-102 by `guarded` and `run_gogdl` (a Helper); T-92-103 (`gog_branch_password_get` answers the password) is accepted as planned and CLI-only until 92.1.

## Owed forward

- "92-20: depends on 92-19; boot init calls `library::manifest::create_missing_gogdl_manifest` and never ports it again."
- "92-21 / 92-23: builds and install info come from `library::{branches, install_info}`; the branch password reaches gogdl only as `Secret` after `--password`."
- "92.1: makes `getGOGLinuxInstallersLangs` and `get/setPrivateBranchPassword` native over `gog_linux_installer_languages` and `gog_branch_password_{get,set}`; moves the shortcuts inputs and the `callTool` offline check to `gog_product_api`, `gog_executable`, `gog_check_offline_installer`."

Also owed, from this plan's own findings:

- **92-20:** `create_missing_gogdl_manifest(ctx, host, app, token)` does not create the `manifests` folder (the TS boot did, before it); its failure lines are `Unable to get data of <app>: <fixed reason>` (the import stdout's length as `stdoutLength: <N>`), so `init--darwin--import-unparseable`'s recorded `<JSON_PARSE_ERROR excerpt=yes>` needs a delta of the 92-15 kind. The rig already decodes `bodyBase64` and reads seeded files in the recording's key order; `online_of` is unchanged for `init--`. The manifest restore is replayed here against the recorded gen-1 and gen-2 `disk`.
- **92-21:** the install flow calls `install_info::install_info` for the sizes and `library::overlay::refresh_installed` after every `installed.json` write; a changed branch password must go through `branches::set_branch_password` (it drops the cached info).
- **92-23:** an `import` flow that wants the manifest restored calls `manifest::create_missing_gogdl_manifest` after it has written the installed record.
- **92.1:** the shell appends the runner host to `gog_install_info`, `gog_list_updateable` and `gog_check_offline_installer`; `gog_install_info` takes `[appName, platform?, { branch?, build? }?, host]` with `null` for a left-out middle argument (the op also accepts them left out); an app name that is not plain is `bad-args`; `gog_executable`'s error is the text the TS threw, not a `<op>:` code; `gog_list_updateable` answers `gog_list_updateable:builds-unavailable` when a game's builds list cannot be had (the TS rejected); the callTool offline check's `pushGameToLibrary` is the caller's.
- **92-25:** the four new delta keys above, and the D-09 key's extended text, belong in the phase's delta ledger; `golden_library.rs` now asserts a subset of `deltas.json`'s keys and `golden_library_reads.rs` the whole set.

## Self-Check: PASSED

The seven created files, the four modified ones and `golden/library/deltas.json` exist, and the five task commits (`44242bcafb`, `7d62f610b5`, `16cad9349a`, `1c453bb112`, `770c286ad6`) are ancestors of HEAD. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green with `library reads compared 47 floor 47`, `golden/library core replay compared 32 floor 32` and no `pending delta`; clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean. The acceptance greps hold: `"gog_install_info"` three times in `library/mod.rs` outside comments, twelve distinct `gog_*` arms, no `reqwest`, `std::env`, `std::process` or `Command::new` in the six new files, no `\d` in `offline_installer.rs`, four `fix(92-19)` commits each naming `deltas.json`, and `install_info_key_holds_no_password` passes. STATE.md was not touched (the concurrent session owns its position fields); ROADMAP.md got the `92-19-PLAN.md` line and the 19/26 count by hand, and the collective `92-02..92-26` line stays unticked. No commit touches `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs`, `runner.rs`, `http.rs`, `stores.rs`, `mirror.rs`, `refresh.rs`, `gamesdb.rs`, `overlay.rs` or `info_file.rs`.
