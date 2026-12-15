---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 14
subsystem: rust-port
tags: [rust, gogdl, runner, http, stores, golden, idle-bound, d-13, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-03 crate layout (runner.rs seam, http.rs and stores.rs stubs, GogCtx slots, stub harness); 92-13 command.rs (GogdlCommand, to_argv) and the argv decoder; 92-06 golden/runner; 92-05 and 92-07 real transcripts; 92-12 and 92-09 golden http recordings"
provides:
  - "runner::{run_gogdl, call_args, RunOptions, RunError, resolve_gogdl_bin, resolve_comet_bin, spawn_class_for, sanitizer_for}; op gog_version (CLI-only, runner host)"
  - "http::{send, Accept, GogHttpError, BARE_AXIOS_TIMEOUT, AXIOS_CLIENT_TIMEOUT, META_MAX_BODY, encode_uri_component, gamelib_user_agent, PresencePayload} and the 14 request builders"
  - "stores::{GogCache, GogStore, cache, store, StoreUnavailable} and the five CacheParams constants"
  - "tests/common/mod.rs (Rig, RecordingLog, scripted and held cases, launch_ctx_at/launch_ctx_timed), tests/argv_decode/mod.rs (the shared decoder)"
affects: [92-15, 92-16, 92-17, 92-18, 92-19, 92-20, 92-21, 92-22, 92-23, 92-24, 92-26]

actuals:
  tokens: 42800   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (171397 chars)
  tasks: 3
  # MEASURED: git rev-list --count e2787407b0..HEAD is 3 and all three are 92-14 task commits (the docs commit follows).
  commits: 3
plan_head_before: e2787407b0c830e29ce64bd2d0e5953f9c7d7aa7
plan_head_after: dc1b46697f533f0c464034cdb10009e83c731f7f

tech-stack:
  added: []
  patterns:
    - "The op layer holds nothing the seam owns: the spawn class, the sanitizer and the config path follow the command and the context, so a caller cannot pick a wrong one"
    - "A request builder returns a plain Request and is proved by sending it over Replay of its recorded twin, one exchange at a time, with finish() the verdict"
    - "A recorded request no builder claims is named by method, host and path template only"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/tests/common/mod.rs
    - src-tauri/crates/gamelib-gog/tests/runner_stub.rs
    - src-tauri/crates/gamelib-gog/tests/shutdown_stub.rs
    - src-tauri/crates/gamelib-gog/tests/idle_bound.rs
    - src-tauri/crates/gamelib-gog/tests/golden_runner.rs
    - src-tauri/crates/gamelib-gog/tests/argv_decode/mod.rs
    - src-tauri/crates/gamelib-gog/tests/http_requests.rs
    - src-tauri/crates/gamelib-gog/tests/stores.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/runner.rs
    - src-tauri/crates/gamelib-gog/src/library/mod.rs
    - src-tauri/crates/gamelib-gog/src/http.rs
    - src-tauri/crates/gamelib-gog/src/stores.rs
    - src-tauri/crates/gamelib-gog/tests/golden_argv.rs

key-decisions:
  - "The three assumption-deltas: (1) the Http port is gamelib-info's Http/ReqwestHttp/Replay through the ctx http slot (92-03), not a humble-style copy; (2) the spawn class (Game only for Launch) and the sanitizer (GogAuth for Auth and AuthCode) follow the command, never the caller's options, so RunOptions has neither; (3) the bare-axios requests (users, galaxy releases, sessions get and post) get BARE_AXIOS_TIMEOUT (30 s, delta gog-http-bare-axios-bounded) where the TS had no timeout, and send no User-Agent, which is the recorded header set"
  - "An error never carries a URL: GogHttpError is Timeout, Network, TooLarge, Cancelled or a bare Status(n), and a recorded status of 0 (no response) is Network"
  - "Builders take the TS's own app-version inputs explicitly (the users builder, the presence payload version) because the golden harness records appInfo.version as 0.0.0-test while the axiosClient agent carries the package version 0.11.0; the agent itself comes from the context's info app_version"
  - "gog_version answers stdout, or invalid on an error or a refusal; an abort answers the (empty) stdout as the TS did, since an abort has no error"

patterns-established:
  - "Caller-chosen fields of a run (abort id, log message prefix, observe, skip-error-handler, env, log writers) are RunOptions passed through; only what the crate adds is compared against a golden"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan lands the run, request and store seams and does not close it

duration: 190min
completed: 2026-12-12
---

# Phase 92 Plan 14: run_gogdl, the GOG request builders and the store accessors Summary

**`run_gogdl` over `call_runner` (gogdl and comet resolved as the TS does, the config path and the auth prefix added by the crate, spawn class and sanitizer chosen by the command), a bounded idle watch, the 14 GOG request builders proved against 237 recorded requests, and the nine store accessors, with the `gog_version` op as the tracer.**

## What was built

- **Task 1, tracer (`3e45d4f7da`).** `runner.rs`: `RunOptions`, `RunError`, `resolve_gogdl_bin`/`resolve_comet_bin` (the compile-time architecture, no environment read), `spawn_class_for`, `sanitizer_for`, `call_args` (`--auth-config-path <auth.json>` then `to_argv()`, caller env then `GOGDL_CONFIG_PATH` set in place, runner `Gog`, log prefix `Gog`) and `run_gogdl` (the binary path reduced out of `error` and `stderr`; stdout never logged). `library/mod.rs` gains `gog_version`: `Version` under abort id `gogdl-version`. The CLI prints the real `version` transcript's answer (`"1.3.0"`) through the stub, and the stub's record shows the recorded argv and the config root. A failed `auth` run printing `tok-PLANTED-1` and an `AuthCode` run with `code-PLANTED-2` put neither literal in a log line (the runner log writer was attached so the sanitized stdout does reach the log: `access_token` is in it), a `RunError` or `ExecResult.error`. A held `gog_version` run ends with the process-wide token inside the 3.5 s drain budget with no orphan.
- **Task 2 (`96723b19cf`).** The idle machinery (activity table, stamping sink, `gog-idle-N` ids, the token-racing `select!`, ending only through `abort_run`) with `RunOptions::idle_timeout`. `golden_runner.rs` replays all 33 `golden/runner` cases through `run_gogdl` against a recording runner, and the real non-launch transcripts through the stub and the production seam. `argv_decode/mod.rs` is `golden_argv.rs`'s decoder moved verbatim (only `decode` is `pub`).
- **Task 3 (`dc1b46697f`).** `http.rs`: 14 builders, `send`, `Accept`, `GogHttpError`. `stores.rs`: `GogCache` (five) and `GogStore` (four) with `cache` and `store`. `http_requests.rs` and `stores.rs` tests.

## Compared counts and floors

| Replay | Compared | Floor | Where the floor is held |
| --- | --- | --- | --- |
| `golden/runner` through `run_gogdl` (`golden_runner.rs`) | 33 | 33 | `RUNNER_REPLAY_FLOOR` equals the MANIFEST floor and count |
| real non-launch transcripts through the stub and `CallRunnerSeam` | 16 | 16 | `REAL_TRANSCRIPT_FLOOR`, measured (18 real, minus `launch-capture-title` (92-24's) and `comet-session`) |
| `golden/runner` argv round trip (`golden_argv.rs`, unchanged) | 33 | 33 | held, still prints both lines |
| golden argv sweep (`golden_argv.rs`, unchanged) | 216 | 216 | held |
| recorded HTTP requests through the builders and `Replay` (`http_requests.rs`) | 237 | 237 | `HTTP_SWEEP_FLOOR`, measured: 234 golden `.http[]` requests plus the 3 real library-refresh exchanges |
| `gogFixtureRedaction` `FILES_FLOOR` | not touched | 725 | no fixture file was added |

Each replay is proved able to fail. `golden_runner`: eight tempdir copies with one field edited (env, sanitizer, runner prefix, command parts, stream id, delivered, abort id of the version op, runner bin) each fail naming the case and the field. `http_requests`: a request no builder claims fails naming `GET gameplay.gog.com/clients/<ID>/users/<ID>/leaderboards` and none of its query, header or ids, and an edited `user-agent` fails naming the header and the builder.

## Builder coverage

All 14 builders are recorded; `UNRECORDED` is empty, and the test also fails if a builder listed there gains a recording. TS call sites: the scan of `storeManagers/gog/*.ts` (comments stripped) finds 15 `axios`/`axiosClient` request calls, covered by the 14 builders because the import path (library.ts 205) and `getMetaResponse` (1292) share `meta_request`; every GOG request URL in that source starts with one builder's prefix, and every prefix is found. The only GOG URL that is not a request (`images.gog-statics.com`, a default image) is named in `NOT_A_REQUEST`.

| Builder | TS site | Client |
| --- | --- | --- |
| `users_request` | user.ts 267 | bare axios, hand-written `HeroicGamesLauncher/<version>` agent |
| `galaxy_releases_request` | library.ts 426 | bare axios |
| `gamesdb_request` | library.ts 1614 | axiosClient |
| `remote_config_request` | library.ts 387 | axiosClient |
| `builds_request` | library.ts 1257 | axiosClient |
| `meta_request` | library.ts 205, 1292 | axiosClient, 64 MiB cap |
| `product_request` | library.ts 1665 | axiosClient |
| `games_v2_request` | library.ts 1401 | axiosClient |
| `redist_repository_request` | redist.ts 78 | axiosClient |
| `achievements_request` | games.ts 215 | axiosClient |
| `sessions_get_request` | games.ts 1852 | bare axios |
| `sessions_post_request` | library.ts 317 | bare axios |
| `presence_post_request` | presence.ts 84 | axiosClient |
| `presence_delete_request` | presence.ts 163 | axiosClient |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The real library-refresh recording pins no `User-Agent`, the golden recordings do**
- **Found during:** Task 3, the first sweep.
- **Issue:** `recorded/real/library-refresh` was captured by `meta/captureGogTranscripts.ts` with its own `fetch`, which sends the token and the library certificate and no agent, while the app's `axiosClient` sends `GameLib/<version> (+<repository>)` and the golden gamesdb requests pin it. `Replay` pins `user-agent` in both directions, so no one builder satisfies both.
- **Fix:** the real case is replayed from a tempdir copy in which the builder's own agent is written into the exchanges where the builder sends one (the capture script's client, not the TS, is why it was absent). The real recording still pins method, host, path, query, token and certificate, and its three real response bodies come back through `send`.
- **Files modified:** `tests/http_requests.rs`.
- **Commit:** `dc1b46697f`.

**2. [Rule 1 - Bug] A recorded status of 0 is not a response**
- **Found during:** Task 3.
- **Issue:** some goldens record `status: 0` (a request that produced no response), which `Replay` serves as a `Response` with status 0.
- **Fix:** `send` answers `GogHttpError::Network` for a status of 0, so no caller reads it as an answer.
- **Files modified:** `src/http.rs`. **Commit:** `dc1b46697f`.

### Plan reading choices (no behaviour deviation)

- `comet-session` is a real transcript but a comet argv (`--access-token ...`), not a gogdl run, so the real-transcript sweep names it in `NOT_GOGDL` with the reason (and a test shows it is real and not a gogdl argv): the floor is 16, not 17.
- The caller-chosen fields of a `run_gogdl` call are read from the recording and passed through `RunOptions`, so editing one in a tempdir copy cannot fail the replay (the abort id is proved on the `version--*` cases, where the op chooses it). Only the crate-added fields are checked against a recording. `logTargets` is compared for the `run_gogdl` path (round-tripped through `LogHandOff`) and not for `gog_version`, which hands none (the sidecar's hand-off supplies them).
- `tests/common/mod.rs`'s info context now carries app version `0.11.0` (it was `0.0.0`) so the `axiosClient` agent equals the golden's; no test read the old value.

## Auth gates

None.

## Known Stubs

None. `RunOptions::idle_timeout` is set by no op (the plan's D-13 note); it is exercised through `run_gogdl` in `idle_bound.rs`.

## Threat Flags

None. No endpoint, auth path or file access beyond what the TS already made; the builders add no host the TS did not call.

## Owed forward

- 92.1: the shell builds `GogCtx` on the shared `Arc<LaunchCtx>`, and ops before install answer `<op>:not-ready`.
- 92-15 … 92-24 and 92-26: gogdl only via `run_gogdl`, GOG HTTP only via the `http` builders and `send`, gog stores only via `stores::cache`/`stores::store`; a missing endpoint is added by the first plan needing it, alone in its wave.
- A plan that sets `RunOptions::idle_timeout` on an op records a named `deltas.json` key; 92-18/92-19 keep the `gog_version` arm.
- 92-20: `gog_playtime_sync_queue` expires after 360 minutes; the TS read its `lock` with `has` (no expiry).

Also owed, from this plan's own findings:

- **The delta key `gog-http-bare-axios-bounded`** is named in `http.rs` and this summary but is in no `deltas.json` yet (every family's file is `{}` and the recordings hold requests, not timeouts). The first plan whose op sends a bare-axios builder (92-15 users, 92-18 galaxy releases, 92-20 sessions) writes it into its family's `deltas.json` with the 30 s reason.
- **92-22 (save sync):** a corrupt `saveTimestamps.json` (and `privateBranches.json`) opens read-only: it reads as empty, its bytes are copied aside as `<name>.corrupt.<time>.json`, and every write is refused with `PermissionDenied`. The TS `clearInvalidConfig` reset the file and carried on, so its next timestamp write succeeded. The save-sync flow must survive a refused write; `tests/stores.rs` pins the behaviour.
- **Every op plan that calls a builder** validates what it interpolates: the builders write ids, app names, client ids and the galaxy user id into the URL as the TS templates did (raw, as `users_request` is the one place the TS encoded). An app name from the renderer needs a URL-safe check at the op boundary, as `legendary`'s `is_url_safe_app_name` does.
- **`meta_request` has a 64 MiB body cap** (the TS had none on `arraybuffer`); a plan that reads a larger manifest raises `META_MAX_BODY`, not the default.

## Self-Check: PASSED

All twelve created or modified files exist and the three task commits (`3e45d4f7da`, `96723b19cf`, `dc1b46697f`) are ancestors of HEAD. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green (every test result ok), clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean, and no 92-14 commit touches the crate's `Cargo.toml`, `src/lib.rs` or `src/ctx.rs`. Prettier sees none of the written `.rs` paths (`inferredParser: null`), so `cargo fmt --check` is the formatter check. STATE.md position fields were not advanced (the concurrent session owns them); ROADMAP.md got the `92-14-PLAN.md` line and the 14/26 count by hand.
