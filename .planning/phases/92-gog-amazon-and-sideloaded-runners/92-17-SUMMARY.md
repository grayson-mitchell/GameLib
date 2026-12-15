---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 17
subsystem: rust-port
tags: [rust, gogdl, sign-in, sign-out, login-window, shutdown, golden, d-13, d-17, d-20, d-22]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-15 credentials::{seed_from_login, clear, epoch, is_fresh}, user::{user_details, GivenCredentials, UserData}, tests/golden_auth.rs (27 cases); 92-14 run_gogdl, RunOptions, the runner seam; 92-13 parse::output::login, GogdlCommand::AuthCode and Secret; 92-08 golden/auth (49 cases); 92-03 stores::{store, cache, GogStore, GogCache}, GogCtx login-window slot and ui()"
provides:
  - "auth::login::{login, LoginOutcome, LoginStatus, LOGIN_ABORT_ID}: GOGUser.login and the authGOG guard"
  - "auth::logout::{logout, LogoutError, GOG_COOKIE_HOSTS, COOKIE_CLEAR_NO_WINDOW_LABEL}: GOGUser.logout in the TS order and the macOS cookie wipe"
  - "auth::frame::{GogSignInChange, sign_in_payload, send_sign_in_change, GOG_SIGN_IN_FRAME_CHANNEL}: the gogSignInChanged one-way frame"
  - "CLI-only ops gog_login (runner host, arguments [code, host]) and gog_logout (no arguments)"
  - "tests/login_stub.rs, tests/logout_paths.rs, tests/golden_auth/signin.rs; golden/auth replayed whole (49 of 49 at the MANIFEST floor)"
  - "golden/auth/deltas.json: gog-login-parse-failure-logs-length-only, gog-logout-error-fixed-words, gog-logout-cookie-failure-answers-error, gog-logout-cleanup-runs-every-step, gog-http-transport-error-fixed-category"
affects: [92-18, 92-19, 92-20, 92-21, 92-22, 92-23, 92-24, 92-26, 92-25]

actuals:
  tokens: 27700   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (110798 chars)
  tasks: 3
  # MEASURED: git rev-list --count 23c0443213..HEAD is 7 and all seven are 92-17 commits (the docs commit follows).
  commits: 7
plan_head_before: 23c04432133a82965ede4428c5929c4aac4eeacf
plan_head_after: 8dd9a71af1b44c1f893d7a40199f14b0303f9bfd

tech-stack:
  added: []
  patterns:
    - "A sign-out is every credential step with nothing awaited, then the awaited window calls: its first poll runs the whole credential side and makes the first window call, which the replay measures by polling the future once before awaiting it"
    - "The test window yields once before it answers, as a JavaScript await of a settled value does, so a recorded await boundary is an observable Rust poll boundary"
    - "A replay's pending delta is a (case, facet) pair that skips that one facet and prints `pending delta`; each delta commit removes its pairs and the last leaves the list empty"
    - "The recorded timeline is projected onto the events a Rust run shows in the same words (runner call, request, window call, frame, the first yield), each sampled with auth.json and the credential cache"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/auth/frame.rs
    - src-tauri/crates/gamelib-gog/src/auth/login.rs
    - src-tauri/crates/gamelib-gog/src/auth/logout.rs
    - src-tauri/crates/gamelib-gog/tests/login_stub.rs
    - src-tauri/crates/gamelib-gog/tests/logout_paths.rs
    - src-tauri/crates/gamelib-gog/tests/golden_auth/signin.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/auth/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_auth.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/auth/deltas.json

key-decisions:
  - "Assumption-delta 1 (keep the TS order): every credential step runs before the only awaits, which are the cookie step's window calls, last. That is stronger than legendary's order, which keeps tokens live while window calls are pending; the replay proves it by polling the sign-out once and finding the credential steps, the frame and the first window call already made"
  - "Assumption-delta 2 (report a cookie failure, delta gog-logout-cookie-failure-answers-error): a failed window clear, a missing window on macOS and a zero removal from a jar the census proved non-empty answer gog_logout:cookies-remain after the cleanup; a failed census alone, a clean jar and every non-macOS platform answer null"
  - "Assumption-delta 3 (a failed credential step no longer skips the rest, delta gog-logout-cleanup-runs-every-step): each failure is a fixed log line with no path and the answer is chosen after the whole cleanup: cancelled, then credentials-remain (auth.json still on disk), then store-unavailable, then cookies-remain"
  - "Assumption-delta 4 (Rust sends the frame at the TS note points): gogSignInChanged through ctx.ui() with no new port, in the steamSignInChanged shape, after the config writes and before the credential seed on a sign-in, and right after credentials::clear on a sign-out; with no UI nothing is sent and a send never logs"
  - "Assumption-delta 5 (not in the plan): an exchange gogdl accepted without an access token (null, {}, a list) is refused before any store changes. The TS set isLoggedIn, sent its note and threw on null; 92-15's owed note said refuse it or name the parity. No golden case covers it; tests/login_stub.rs pins it"
  - "Assumption-delta 6 (not in the plan): a run that cannot start (no gogdl binary, a refused option) is a logged {status: error} with the runner's fixed text, where the TS rejected the channel handler"
  - "Assumption-delta 7 (not in the plan): the TS clearCache keepInstalled option is ported: the installed games' library entries (installed.json appName against the library's app_name) are read before the clear and written back after it, so an installed game keeps its title and art when the account goes (debug/signed-out-installed-games-hidden); a failed write-back is a warning, not a remaining account"
  - "A fifth delta, gog-http-transport-error-fixed-category, was needed beyond the plan's four: login--darwin--user-details-network-error records the transport's own connect error text in a log line, which Rust's fixed-category error cannot reproduce"

patterns-established:
  - "golden_auth.rs is one family replay: every case on disk, compared == MANIFEST.count at MANIFEST.floor, an unknown prefix failing naming itself; the 92-15 and 92-17 prefix partition is a known-prefix check, not a split"
  - "A delta that rewrites recorded text (a fixed word, a length, a moved line) reads what it needs from the recording or the scripted reply and fails a case no delta names"

requirements-completed: [STO-02]

duration: not measured (run beside a concurrent session sharing the cargo target dir)
completed: 2026-12-12
---

# Phase 92 Plan 17: GOG sign-in and sign-out in Rust Summary

**`gog_login` signs in through stub `gogdl auth --code` and sends one `gogSignInChanged` frame; `gog_logout` clears the credential side first and then the macOS cookies under a shutdown registrant; `golden/auth` replays whole at 49 of 49 with five named deltas.**

## Accomplishments

- **Tracer (Task 1, `e0289d52e0`).** `gog_login` over the stub's real `auth-refresh` case: argv `--auth-config-path <auth.json> auth --code <code>` (abort id `gogdl-auth`, the `gogAuth` sanitizer), `isLoggedIn` true and `expired` gone, the credential cache seeded so the next `gog_credentials` spawns nothing, one `gogSignInChanged [{"kind":"signedIn"}]`, the account answered, the epoch +1. An empty, non-string or `null` code answers `error` with no spawn and one Backend warning; `{"error": true}` answers `error` with no store change, no frame and no epoch move; an unparseable stdout logs `stdoutLength: <N>` only. `tests/login_stub.rs` (9 tests) finds the planted `code-PLANTED-17` and token in no log, answer, frame or error.
- **Sign-out and the full replay (Task 2, `f5dec8a885`).** `logout.rs`: wiki cache and four gog caches (with the installed games' library entries kept), config store, `auth.json`, `credentials::clear`, the `signedOut` frame, `Logging user out`, then the macOS cookie wipe through the login window, raced against the shutdown token under a `gog-logout` registrant. `golden_auth.rs` now replays every case in one family: `golden/auth replay compared 49 floor 49`. `signin.rs` owns the login-window double, the sampling UI and the timeline projection. `tests/logout_paths.rs` proves a cancel during a held census answers `gog_logout:cancelled` with `auth.json` gone, the cache empty, `signedOut` sent and `drain(ExitBudget::DEFAULT.drain_budget())` empty, and that the op's spawned task finishes when the guard answers `gog_logout:shutdown`.
- **Five deltas, each in its own commit (Task 3).** See below.

## The family count and floor

`golden/auth replay compared 49 floor 49` (MANIFEST `{count: 49, floor: 49}`, never lowered). 27 of the cases are 92-15's prefixes and 22 are `login--` (8), `channel--` (3) and `logout--` (11); the sign-out probe case, a 92-15 prefix, is replayed through the real `logout` too. The measured `PENDING_DELTAS` is empty at the end (`pending_deltas_is_empty` passes); it held nine `(case, facet)` pairs in the Task 2 commit and the delta commits removed them one delta at a time. No fixture file was added, so `gogFixtureRedaction` `FILES_FLOOR` (725) is unchanged.

## Deltas (`golden/auth/deltas.json`, each its own `fix(92-17)` commit)

| Commit | Key | Cases | What differs |
| ------ | --- | ----- | ------------ |
| `dcdddec00c` | `gog-login-parse-failure-logs-length-only` (T-92-83) | `login--darwin--unparseable-stdout` | the recorded line ends `, error <JSON_PARSE_ERROR excerpt=yes>` (V8 quotes gogdl's token exchange); Rust ends at `stdoutLength: <N>`, N read from the scripted stdout |
| `dcf065ee8c` | `gog-logout-error-fixed-words` (T-92-86) | `census-fails`, `clear-throws`, `seam-missing`, `wiki-clear-rejects` (logs) | the seam's JS `Error` text is the fixed word (`failed`, `no-window`); the wiki warning carries `info_wiki_cache_clear:store-unavailable` and comes first (Rust clears the wiki with the other caches, the TS settled it after the cookie step) |
| `b5c854fcf7` | `gog-logout-cookie-failure-answers-error` (T-92-85) | `clear-throws`, `seam-missing`, `clear-removes-nothing` (answer) | the recording resolves null; Rust answers `gog_logout:cookies-remain` after the cleanup |
| `be91207dd3` | `gog-logout-cleanup-runs-every-step` (T-92-84) | none recorded | an `auth.json` that is a non-empty directory and a config store or cache that is not JSON are pinned in `logout_paths.rs` |
| `8dd9a71af1` | `gog-http-transport-error-fixed-category` | `login--darwin--user-details-network-error` (one log line) | the recorded line carries the connect error naming a host and port; Rust logs axios's `Network Error` |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] A fifth delta for a difference the plan did not list**
- **Found during:** Task 2, replaying `login--darwin--user-details-network-error`.
- **Issue:** the recorded log line is `Error getting login information AxiosError: connect ECONNREFUSED oracle.invalid:443`. `GogHttpError` is a fixed category by design (92-15's `axios_text`), so Rust logs `Network Error`. D-13 wants every deliberate difference named; the plan's four deltas do not cover it.
- **Fix:** `gog-http-transport-error-fixed-category` in its own commit, with a test that names the case and fails a transport text in an unnamed case.
- **Files modified:** `tests/golden_auth.rs`, `tests/fixtures/golden/auth/deltas.json`.
- **Commit:** `8dd9a71af1`.
- **Consequence for the plan's acceptance line:** `grep -oE '"gog-[a-z-]+"' deltas.json | sort -u | wc -l` reads 8, not 6. The plan's "2 after 92-15" was already 3 (92-15 registered three keys), so the expected 6 was one short before this fifth key. The task's own check (`gog-(login|logout)-` keys == 4) holds.

**2. [Rule 2 - Missing critical functionality] `keepInstalled` ported**
- **Found during:** Task 2, reading user.ts 412-413.
- **Issue:** the TS sign-out calls `clearCache(deps, 'gog', {keepInstalled: true})`, which keeps the installed games' library entries; the plan's text said "the four caches". Dropping it would hide installed games after a sign-out (debug/signed-out-installed-games-hidden).
- **Fix:** `logout.rs` reads the kept entries before the clear and writes them back after the library clear; a failed write-back is a warning. No golden case seeds an installed game, so no recording differs.
- **Commit:** `f5dec8a885`.

**3. [Rule 3 - Blocking issue] `mod signin;` needs a path**
- **Found during:** Task 2. A test target's root is the file itself, so `mod signin;` looked for `tests/signin.rs`.
- **Fix:** `#[path = "golden_auth/signin.rs"]`, keeping `signin.rs` where the plan put it and the replay one binary.
- **Commit:** `f5dec8a885`.

**4. [Rule 1 - Bug in the plan text] "`logout() returned` comes before the first window call"**
- The recording has `seam.cookiesForDomain`, then `logout() returned`, then `seam.clearCookies`: the first window call is made in the synchronous prefix (the TS made it before its first await) and the marker follows it. The replay compares what was recorded; the marker sits after the first window call and before the first clear.

### Other notes

- The `logout--` cases are driven by polling `logout::logout` once and then awaiting it, so the timeline's first-yield marker is observable; `channel--darwin--logout-send` and the op's answers go through `dispatch("gog_logout")`. The op's arm spawns the sign-out, so a poll-once of `dispatch` cannot show the marker; `logout_paths.rs` covers the arm's answers and its shutdown behaviour.
- `signIn.pushed` (what the TS note handlers pushed to the renderer) is not compared; `signIn.notes` is compared as the frames Rust sent.
- The plan's acceptance for `golden_auth.rs` `compared N floor N` with N >= 49 holds with N == 49.

## Authentication gates

None.

## Known Stubs

None.

## Owed forward

- "92.1: native `authGOG` passes its raw argument to `gog_login`; `logoutGOG` stays a send (D-14) and logs a `gog_logout` error answer; the shell installs `ShellLoginWindow` via `with_login_window`; macOS `STORE_LOGOUT_COOKIE_DOMAINS` takes `gamelib_gog::auth::GOG_COOKIE_HOSTS` (the `EPIC_COOKIE_DOMAINS` precedent)."
- "92.1: the TS `gogSignInChanged` listener (`steamSignInChanged` shape) maps `signedIn`/`signedOut` to `noteSignInSucceeded`/`noteSignedOut('gog')` and `verdict` to `applySignInVerdict`; the Rust `Verdict` emitter lands with the probe-pass port (D-22)."

Also owed, from this plan's own findings:

- **92.1:** the sign-out answers are `gog_logout:cookies-remain`, `credentials-remain`, `store-unavailable` and `cancelled`; the `logoutGOG` send should log them (a cookie-remain answer is the case T-91.1-26 made Epic show the user). The shell's login-window cookie calls for the label `gog-cookie-clear-no-window` route to the macOS default data store.
- **92.1:** `gog_login` answers `{status: "error"}` for an exchange gogdl accepted without a token and for a run that could not start (a log line each); the TS rejected the second.
- **92-18:** the library's `games` key and `installed.json`'s `installed[].appName` are what `logout.rs` reads for the kept entries; if 92-18 renames either, `installed_library_entries` follows.
- **92-25:** the five delta keys above belong in the phase's delta ledger; `gog-logout-cleanup-runs-every-step` has no recorded case, only `tests/logout_paths.rs`.

## Threat Flags

None: no endpoint, auth path, file access pattern or schema at a trust boundary was added beyond the plan's threat model (T-92-82 to T-92-89).

## Self-Check: PASSED

The six created files and the three modified ones exist, and the seven task commits (`e0289d52e0`, `f5dec8a885`, `dcdddec00c`, `dcf065ee8c`, `b5c854fcf7`, `be91207dd3`, `8dd9a71af1`) are ancestors of HEAD. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green (lib 77, login_stub 9, logout_paths 10, golden_auth 14, scaffold 30, and every other target) with `golden/auth replay compared 49 floor 49` and no `pending delta`; `cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check -p gamelib-gog` are clean; `jest` over `auth.oracle.test.ts` and `gogFixtureRedaction.test.ts` passes (74 tests). Prettier ignores `deltas.json` (`ignored: true`) and has no parser for the `.rs` paths, so `cargo fmt --check` is the formatter check. No 92-17 commit names `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs`, `tests/common/mod.rs`, `credentials.rs`, `probe.rs`, `user.rs` or `library/`. The acceptance greps hold: `OWNED_BY_92_17` 0 outside comments (0 anywhere), `"gog_login"`/`"gog_logout"` arms 2, `"gogSignInChanged"` once in `frame.rs`, `fix(92-17)` commits 5, `gog-(login|logout)-` keys 4 (the file holds 8 `gog-` keys in all: 92-15's three, the plan's four and the fifth transport delta). STATE.md position fields were not advanced (the concurrent session owns them); ROADMAP.md got the `92-17-PLAN.md` line and the 17/26 count by hand.
