---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 15
subsystem: rust-port
tags: [rust, gogdl, credentials, single-flight, sign-in-probe, user-details, golden, shutdown, d-13, d-17, d-20, d-22]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-14 run_gogdl, the users request builder and send, stores::store; 92-13 parse::output (json_parse, is_truthy, login) and GogdlCommand; 92-08 golden/auth (49 cases) and its two owed quirks; 92-05 real auth transcripts; 92-03 crate layout (AuthState, SLICE, scaffold)"
provides:
  - "auth::credentials::{get_with_verdict, get, seed_from_login, clear, epoch, is_fresh, GogCredentials, CredentialsWithVerdict, ABORT_ID}: TTL cache plus the one spawned gogdl auth fetch holding a gog-credentials registrant"
  - "auth::probe::{ProbeVerdict, Capture, classify_gogdl_auth, GogdlAuthRun}"
  - "auth::user::{is_logged_in, stored_user_data, user_details, GivenCredentials, UserData}"
  - "CLI-only ops gog_credentials, gog_probe_session, gog_is_logged_in, gog_user_details, gog_user_details_refresh"
  - "tests/golden_auth.rs (partitioned golden/auth replay, 92-17 extends), tests/credentials_stub.rs, tests/credentials_shutdown.rs"
  - "golden/auth/deltas.json: gog-http-bare-axios-bounded, gog-credentials-parse-failure-logs-length-only, gog-credentials-put-fenced-by-sign-in-epoch"
affects: [92-16, 92-17, 92-18, 92-19, 92-20, 92-21, 92-22, 92-23, 92-24, 92-26]

actuals:
  tokens: 30300   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (121270 chars)
  tasks: 3
  # MEASURED: git rev-list --count c869365f93..HEAD is 4 and all four are 92-15 commits (the docs commit follows).
  commits: 4
plan_head_before: c869365f93d9360bfc54e051e60369ec96a799a6
plan_head_after: ff7eef731edae1fb1e1b49e729d0d8ffaabcc275

tech-stack:
  added: []
  patterns:
    - "A fetch is a spawned task that answers on a tokio watch channel, so a dropped caller leaves the joiners answered; it holds a Shutdown registrant for exactly its run and races the token"
    - "The freshness check, the join and the start of a single-flight are one critical section on the slot, and the fetch puts before it clears its slot, so a finished fetch is seen as fresh and never raced"
    - "A cache write that is fenced by an epoch checks and writes under the same lock that clear and seed move the epoch under"
    - "A golden replay partitions its family by case-name prefix between plans, and a delta is a case list the replay reads its expectation for from the recording (the length from the scripted stdout, never from the line Rust wrote)"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
    - src-tauri/crates/gamelib-gog/src/auth/probe.rs
    - src-tauri/crates/gamelib-gog/src/auth/user.rs
    - src-tauri/crates/gamelib-gog/tests/credentials_stub.rs
    - src-tauri/crates/gamelib-gog/tests/credentials_shutdown.rs
    - src-tauri/crates/gamelib-gog/tests/golden_auth.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/auth/mod.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/auth/deltas.json

key-decisions:
  - "Assumption-delta 1: the fetch is a spawned task, so a dropped caller (an op cancelled by shutdown, a client that went away) leaves the joiners answered; tests/credentials_stub.rs aborts the starting caller and the joiner still gets the one run's answer"
  - "Assumption-delta 2: quirk (a) (String(error) quoting stdout) is never reproduced in code: the Rust parse-failure line is the length from the first commit, golden_auth held the three recorded lines in PENDING_DELTAS (credentials--darwin--unparseable-stdout, probe--darwin--aborted, probe--darwin--runner-error) in the Task 2 commit, and Task 3 commit A named them in the delta"
  - "Assumption-delta 3: no op answers a credential; gog_credentials answers {credentialsPresent, verdict}, gog_probe_session adds the epoch captured before the fetch, and the planted-token test finds no token in a log, an answer or an error"
  - "Assumption-delta 4: the Rust gog epoch (credentials::epoch, moved by seed_from_login and clear) is separate from the TypeScript sessionEpoch.ts one until 92.1 wires the probe pass to the op"
  - "GogCredentials wraps a JsValue parsed with parse::output::json_parse and tested with is_truthy, not the opaque parse::output::Credentials: that type's field is private and parse/ is not this plan's to edit, and the replay and the TTL need the whole object (seed_from_login reads a login's Credentials through its accessors)"
  - "A non-number expires_in is never fresh (the TS coerced a numeric string); a username is a non-empty string (the TS stored any truthy value); a write that the config store refuses logs one line the TS never had and answers None"
  - "The flight task also races the shutdown token and ends its run by abort id gogdl-get-credentials, so a context whose Shutdown is not the process-wide one the runner watches still ends the run"

patterns-established:
  - "golden/auth partition: OWNED_BY_92_15 and OWNED_BY_92_17 prefix lists, an unknown prefix fails naming it, and 92-17 moves its three prefixes out of OWNED_BY_92_17"
  - "The replay runs the first half of a sign-in by hand (login_step) so a case that begins with one is measured from the same state, and names the two lines the flow logs as 92-17's"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan lands credentials, the probe verdict and user details and does not close it

duration: ~6h wall (shared target directory contended with the concurrent session)
completed: 2026-12-12
---

# Phase 92 Plan 15: GOG credentials, probe verdict and user details Summary

**Rust `gogdl auth` credentials with a TTL cache and one spawned, shutdown-registered fetch shared by every caller, the `gog_probe_session` verdict, the `users.gog.com` account read, and `golden/auth` replayed at 27 compared cases (floor 27), with the two quirks 92-08 owed fixed as named deltas.**

## Performance

- **Tasks:** 3 (the tracer, the probe and user details with the golden replay, the two owed deltas)
- **Files modified:** 8 (6 created, 2 modified), all under `src-tauri/crates/gamelib-gog`
- **Replay:** `golden/auth replay compared 27 floor 27`; `MANIFEST.json` untouched (49, floor 49); `gogFixtureRedaction` `FILES_FLOOR` stays 725 (no fixture file added, one existing `deltas.json` extended)

## Accomplishments

- **Tracer (D-20).** Two concurrent `gog_credentials` over the real `auth-refresh` transcript and the stub make one spawn and both answer `{"credentialsPresent":true,"verdict":"healthy"}`; a third call is a cache hit. The TTL is measured at the edge on a `FixedClock` (3_539_999 ms hits, 3_540_000 spawns), a non-number `expires_in` is never fresh, offline spawns nothing and warns, and a planted token is in no log line, answer or error.
- **D-17.** The fetch is a spawned task holding a `gog-credentials` registrant. `credentials_shutdown.rs` (its own binary, `global()`) holds a real stub run under two waiters, drains, and finds both answered `{None, unknown}`, no registrant left at the deadline, the drain inside the budget and the stub pid gone.
- **D-22.** `gog_probe_session` answers `{credentialsPresent, verdict, epoch}` and never an error (no binary, a refusal and an abort are `unknown`).
- **D-13, D-15.** `golden_auth.rs` replays the 27 cases of the four 92-15 prefixes (6 credentials, 14 probe, 5 user-details, 2 is-logged-in) against: result and verdicts, every runner call field, what the observer was handed, logs in order, the Replay-pinned HTTP, the config store after, auth.json, the epoch and the credential cache. Fourteen one-field edits each fail naming the case and the field. The 22 other cases (`login--`, `channel--`, `logout--`) are in `OWNED_BY_92_17`.
- **The two owed quirks, each its own commit and key.** `gog-credentials-parse-failure-logs-length-only` (T-92-72) and `gog-credentials-put-fenced-by-sign-in-epoch` (T-92-73). `PENDING_DELTAS` is empty.
- **Carry-forward registered.** `gog-http-bare-axios-bounded` (92-14's owed key) is in `golden/auth/deltas.json`, registered by the first plan to send a bare-axios builder (`users_request`), with a `TimingHttp` wrapper in the replay proving the users request carries `BARE_AXIOS_TIMEOUT`.

## Task Commits

1. **Task 1: tracer, concurrent `gog_credentials` share one stub `gogdl auth`** - `fdae50d772` (feat)
2. **Task 2: `gog_probe_session`, user details, the `golden/auth` replay at parity** - `99a51e994b` (feat)
3. **Task 3a: parse failure logs the stdout length only (delta)** - `e84ba6e482` (fix)
4. **Task 3b: an in-flight fetch no longer re-seeds the cache after sign-out (delta)** - `ff7eef731e` (fix)

**Plan metadata:** the docs commit that follows this file.

## Files Created/Modified

- `src/auth/credentials.rs` - the TTL cache, the single flight, `seed_from_login`, `clear`, `epoch`, the epoch-fenced put
- `src/auth/probe.rs` - `classify_gogdl_auth` (classify.ts order), the 64 000-unit `Capture`
- `src/auth/user.rs` - `is_logged_in`, `stored_user_data`, `user_details` with the TS log lines
- `src/auth/mod.rs` - `AuthState` fields and the five CLI-only ops
- `tests/credentials_stub.rs` - 14 tests over the real stub and a held runner
- `tests/credentials_shutdown.rs` - the orphan and registrant proof
- `tests/golden_auth.rs` - the partitioned replay, the edit proofs, the delta checks
- `tests/fixtures/golden/auth/deltas.json` - three keys

## Decisions Made

See `key-decisions` (the four assumption-deltas first). The two lock-ordering rules worth keeping: slot lock before cache lock everywhere, and the fetch puts before it clears its slot.

## Deviations from Plan

### Auto-fixed / judgement calls

**1. [Rule 3 - Blocking] `GogCredentials` holds a `JsValue`, not `parse::output::Credentials`**
- **Found during:** Task 1
- **Issue:** `Credentials`' field is private and `parse/` is outside this plan's files, so the full object (for the TTL, the replay and `seed_from_login`'s result) is out of reach through it.
- **Fix:** parse with `parse::output::json_parse` and test with `is_truthy` (the two functions `credentials()` itself calls); `seed_from_login` still takes a `Credentials` and reads it through its accessors.
- **Files modified:** `src/auth/credentials.rs`

**2. [Plan ordering] The `gog-http-bare-axios-bounded` key landed in the Task 2 commit**
- **Why:** 92-14 owes it to the first plan whose op sends a bare-axios builder; `gog_user_details_refresh` (Task 2) is that op. `deltas.json` is in the plan's `files_modified`.

**3. [Rule 2 - Missing critical] Four additions the plan did not list**
- the flight task races the shutdown token and aborts its run by id (robustness for a non-global `Shutdown`); `join_or_start` checks freshness under the slot lock (no second fetch beside a finished one); `user_details` logs one new line when the config store refuses the write (`Could not save the username to the config file`) and answers `None`; the `Timeout` log text says 30000 ms (the bound this crate gives bare axios) instead of `axios_message()`'s 10000.
- A `TimingHttp` wrapper in the replay and a `HeldRunner` in `credentials_stub.rs` (test-local) back the bare-axios and the mid-fetch checks. `tests/common/mod.rs` was not touched.

**4. [Process] Task 1 was committed with Task 2's files held back**
- `user.rs` and the four other ops were written before Task 1's commit; they were set aside so Task 1's commit and its verify (clippy, fmt, scaffold) ran over the tracer alone, then restored.

**Total deviations:** 4 (1 blocking, 1 ordering, 1 additions, 1 process). **Impact:** none on a recorded behaviour; every difference from the TS is a named delta or listed in `key-decisions`.

## Issues Encountered

- The shared `target/` directory is contended by the concurrent session's `cargo run`: test and clippy runs that took seconds elsewhere took 9 to 15 minutes at times, and one `cargo clippy` started during an edit saw a half-formatted `user.rs`. Re-running after the edit was clean.

## Known Stubs

None.

## Threat Flags

None. `users.gog.com` and `gogdl auth` were both in the plan's threat model; no new endpoint, file access or schema.

## Owed forward

- "92-17: `gog_login` seeds via `credentials::seed_from_login` and passes the fresh token to `user::user_details`; `gog_logout` calls `credentials::clear` at the TS position; move `login--`/`channel--`/`logout--` out of `OWNED_BY_92_17`; add the login parse-failure delta key."
- "92-18 … 92-24 and 92-26: credentials only via `auth::credentials::get`; never cache or log a token outside `credentials.rs`."
- "92.1: moves `gog_probe_session` to `OPS` and wires it into the TS probe pass's GOG arm, bounded by abort id `gogdl-get-credentials`."

Also owed, from this plan's own findings:

- **92-17:** the replay's `login_step` in `golden_auth.rs` is a hand-run copy of the first half of the sign-in (the `auth --code` run, `isLoggedIn`, the `expired` delete, `seed_from_login`, `user_details` with the fresh token); once `gog_login` exists the case should call it, and `LOGIN_FLOW_LINES` (the two lines the flow logs) then joins the compared logs. The sign-out case's `store`, `authJson`, `logs`, `rust` and `loginWindow` facets are skipped for 92-17 to compare.
- **92-17:** `user::GivenCredentials { access_token, user_id }` is what `user_details` takes; `login` accepts a `null` answer in the TS (`Login::Accepted` keeps that, 92-13), so the Rust login must refuse it or name the parity.
- **92.1:** `credentials::ABORT_ID` is `gogdl-get-credentials`; the Rust epoch and the TS `sessionEpoch.ts` one are two counters until the pass is wired to `gog_probe_session`'s `epoch`.
- **92-18 and 92-20:** `gog-http-bare-axios-bounded` is registered; their builders (`galaxy_releases_request`, the sessions pair) are covered by it and need no new key.

## Self-Check: PASSED

The six created files and the two modified ones exist, and the four task commits (`fdae50d772`, `99a51e994b`, `e84ba6e482`, `ff7eef731e`) are ancestors of HEAD. `cargo test -p gamelib-gog` (lib 69, credentials_stub 14, credentials_shutdown 1, golden_auth 9, scaffold 30) is green with `golden/auth replay compared 27 floor 27` and no `pending delta`; clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean; `jest` over `auth.oracle.test.ts` and `gogFixtureRedaction.test.ts` passes (74 tests). Prettier sees none of the written `.rs` paths (`inferredParser: null`) and ignores `deltas.json` (`ignored: true`), so `cargo fmt --check` is the formatter check. No 92-15 commit names `lib.rs`, `ctx.rs`, `Cargo.toml`, `parse/`, `runner.rs`, `http.rs`, `stores.rs` or `tests/common/mod.rs`. STATE.md position fields were not advanced (the concurrent session owns them); ROADMAP.md got the `92-15-PLAN.md` line and the 15/26 count by hand.
