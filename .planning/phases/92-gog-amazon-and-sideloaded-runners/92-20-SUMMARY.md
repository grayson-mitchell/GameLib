---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 20
subsystem: rust-port
tags: [rust, gog, presence, playtime, achievements, boot-init, mac-arch, shutdown-contract, golden, d-13, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-19 library::manifest::create_missing_gogdl_manifest; 92-18 library::refresh::refresh, overlay::{apply_mac_arch, game_info}, the replay rig tests/library_golden/mod.rs; 92-16 redist::{read_redist_manifest, required_redist_list, queue_element}; 92-15 auth::{credentials, user}; 92-14 the presence, sessions, achievements and repository request builders, send, stores::{cache, store}; 92-12 golden/presence_playtime (65 cases)"
provides:
  - "presence::{PresenceState, set_presence, delete_presence, hook_set_presence, hook_clear_presence, setting_changed, set_when_online, on_online, quit_drain, KEEP_ALIVE_PERIOD}: the 300 s keep-alive task stopped by the shutdown token, the per-tick gog-presence registrant, the bounded quit-time DELETE"
  - "playtime::{update_gog_playtime, drain, drain_when_online, clear_stranded_lock, get_playtime, DrainEnd}: the persisted queue, the lock guard that a dropped drain releases, the gog-playtime-drain registrant"
  - "achievements::{achievements, clear}: the comet-side list cached per game, one game or the whole cache cleared"
  - "boot::{init, init_bounded, run_bounded, when_online, restore_manifests, redist_check, reconcile_user, BOOT_INIT_TIMEOUT} and boot::mac_arch::{MacArchProbe, MacArchVerdict, Candidate, candidates, sweep, recorded}"
  - "10 CLI-only ops: gog_presence_{set,delete,setting_changed}, gog_playtime_{update,drain,get}, gog_achievements, gog_achievements_clear, gog_boot_init, gog_boot_when_online"
  - "tests/presence_keepalive.rs (the tracer, 4 tests), tests/golden_presence_playtime.rs (65 cases, 7 tests) and tests/golden_library_init.rs (14 cases, 13 tests)"
  - "golden/presence_playtime/deltas.json (4 keys); golden/library/deltas.json (2 new keys, the D-09 text extended)"
affects: [92-21, 92-22, 92-23, 92-24, 92-25, 92-26, 92.1]

actuals:
  tokens: 42750   # chars/4 over the added lines of the net diff in src-tauri (171008 chars)
  tasks: 3
  # MEASURED: git rev-list --count 77110c1e9a..HEAD is 8 and all eight are 92-20 commits (the docs commit follows).
  commits: 8
plan_head_before: 77110c1e9ad621d6de973d3f6aa7c7283dccdc9b
plan_head_after: 9edbe77c6c613724de83f6020b8125e76282226d

tech-stack:
  added: []
  patterns:
    - "A repeating background task is a spawned loop on a child of the shutdown token: interval_at(now + period, period), MissedTickBehavior::Delay, a biased select on the token before the tick and again around the tick's work, and a registrant held only for the request that must be seen by the exit drain"
    - "A lock a future must release even when it is dropped (the TS try/finally) is an RAII guard whose Drop deletes the entry; the loop's one write is its last statement, so a dropped drain leaves the queue as it read it"
    - "A TS online callback that found the app offline is an owed flag in the shared state, paid by one on_online call at the transition (Decision 3), not a task parked on the monitor"
    - "A replay whose recording is of an op that the Rust splits (the TS init registers, the monitor later runs) drives the Rust pieces in the recording's order and notes the TS-only steps in its own words; every runner call, request, log and store write in between is Rust's"
    - "A queue of the player's own data is read through entries(), which applies no cache lifespan; a CacheStore get() deletes a key older than its lifespan"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/boot/init.rs
    - src-tauri/crates/gamelib-gog/src/boot/mac_arch.rs
    - src-tauri/crates/gamelib-gog/tests/presence_keepalive.rs
    - src-tauri/crates/gamelib-gog/tests/golden_presence_playtime.rs
    - src-tauri/crates/gamelib-gog/tests/golden_library_init.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/presence.rs
    - src-tauri/crates/gamelib-gog/src/playtime.rs
    - src-tauri/crates/gamelib-gog/src/achievements.rs
    - src-tauri/crates/gamelib-gog/src/boot/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
    - src-tauri/crates/gamelib-gog/tests/golden_library_reads.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/presence_playtime/deltas.json
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/library/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, keep-alive): as planned. The task is armed by the first set that passes its guards (an op arms, a tick does not), runs on a child of the shutdown token, and a tick whose guards fail posts nothing and does not stop. The registrant is taken just before the tick's request and released with it; the whole tick is raced against the child token, so a drain after the token names nothing (tested: a held tick POST is named gog-presence, then gone)"
  - "Assumption-delta 2 (Decision 2, quit drain): quit_drain(ctx, host, bound) -> bool wraps delete_presence in timeout(bound) and is not raced against the token (the token has fired by the time the shell calls it); an overrun request is dropped. A never-answering Http answers true at exactly the bound under paused time; a 204 answers false after one DELETE"
  - "Assumption-delta 3 (Decision 3, runOnceWhenOnline): an owed flag per leg in PresenceState (presence set, playtime drain), taken by presence::on_online. The boot's manifests and redist legs are not flags: boot::init answers onlineLegs owed and the shell calls boot::when_online"
  - "Assumption-delta 4 (Decision 4, redist): boot::redist_check answers queue_element(...) or null; the already-queued check and addToQueue stay with the TS download manager"
  - "Assumption-delta 5 (Decision 5, Mac arch): MacArchProbe (legendary's signature, executable always None for GOG) is a parameter of init and sweep, none from the CLI; the sweep records gog:<app> in store/mac-arch like legendary and applies through overlay::apply_mac_arch; gog_apply_mac_arch stays verdict-in"
  - "Assumption-delta 6 (Decision 6, dates): update_gog_playtime takes ISO text and parses it with gamelib_info::cache_view::parse_js_date; an unreadable one is the fixed failed, and the op answers gog_playtime_update:failed"
  - "Assumption-delta 7 (Decision 7, bound): BOOT_INIT_TIMEOUT is 45 s, bounds the whole op with the token and the gog-boot registrant; no case reaches it and it has no key. The refresh a cut op started is the library's one shared flight and is not the boot op's to end (the token ends it with the exit)"
  - "boot::init_bounded answers the plan's bool; boot::run_bounded answers the outcome, which the gog_boot_init op uses (a cut op answers completed: false and claims nothing else)"
  - "Quirk (e) is fixed in its own commit (D-13): an offline session joins failed once and is not posted. The TS posted it anyway, so a flickering connection left a posted session queued and a run offline throughout queued every session twice"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan closes the presence, playtime and boot-init half of SC1

duration: about 7h elapsed, 2026-12-12 (cargo ran slowly beside the concurrent session)
completed: 2026-12-12
---

# Phase 92 Plan 20: GOG presence, playtime, achievements and the bounded boot init Summary

**GOG presence, playtime, achievements and `GOGLibraryManager.init` in Rust under the shutdown contract: a 300 s keep-alive that stops on the token and holds nothing between ticks, a quit-time DELETE that answers inside its bound, a queue drain whose lock a dropped future releases, and a boot op bounded by the token, a registrant and 45 s, with `golden/presence_playtime` replayed at 65 of 65 and the `init--` cases at 14 of 14.**

## What was built

- **`presence.rs`.** `PresenceState` (current game, the armed keep-alive's child token, the owed flags). `set_presence` runs the guards in the TS order (`disableGOGPresence`, `disablePlaytimeSync`, signed out, offline), asks for credentials, arms the keep-alive and POSTs `{application_type, force_update, presence, version, game_id?}`; `delete_presence` stops the keep-alive first and unconditionally (D-DRS-01) and then applies its guards. The keep-alive is a spawned loop on `interval_at(now + 300 s, 300 s)` with `MissedTickBehavior::Delay` and a `biased` select on a child of the shutdown token. The hooks, the settings listener, `set_when_online`, `on_online` and `quit_drain` are the TS call sites as functions. Three ops.
- **`playtime.rs`.** `update_gog_playtime` (under a minute dropped, offline or failed appended to `queue[galaxyUserId]` as `{session_date, time, appName}`), `drain` (lock entry, `failed` list, the one write last, `LockGuard` deleting the lock however it ends, token checked per session and each post raced against it, `gog-playtime-drain` registrant), `drain_when_online`, `clear_stranded_lock` (the boot's Block D), `get_playtime`. Three ops.
- **`achievements.rs`.** `achievements(app, lang)` (cache hit, signed out, no credentials or no `items` give `[]`; the list is stored in GOG's key order) and `clear(Option<app>)`. Two ops.
- **`boot/`.** `init` (clear a stranded lock, refresh, `Checking for existing gog manifests`, the manifests folder, the online legs when online, the sweep), `restore_manifests` (one `getCredentials`, then 92-19's `create_missing_gogdl_manifest` per game with the token checked between), `redist_check` (`checkForRedistUpdates` over 92-16's reader and required list), `reconcile_user`, `run_bounded`/`init_bounded`, and `mac_arch` (`MacArchProbe`, `candidates`, `sweep`, the `gog:<app>` verdict in `store/mac-arch`). Two ops.

## Replay

| What | Compared | Floor |
|---|---|---|
| `golden/presence_playtime` (`golden_presence_playtime.rs`) | 65 | 65 (MANIFEST; the plan's "N >= 45" was written before the count was known) |
| `golden/library` `init--` (`golden_library_init.rs`) | 14 | 14 |
| `golden/install` `setup--` and `redist--` (`golden_setup.rs`, now with `redist--darwin--offline`) | 15 | 18 (was 17) |
| `golden/library` core and reads (92-18, 92-19, unchanged) | 32, 47 | 32, 47 |

No `pending delta` is left in any of them. `cargo test -p gamelib-gog -p gamelib-gog-cli` is green, clippy with `-D warnings` over all targets and features and `cargo fmt --check` are clean, `gogFixtureRedaction` is green (no fixture was added, so its floor stays 725). Prettier ignores `deltas.json` and the planning files (`ignored: true`) and has no parser for `.rs`, so `cargo fmt --check` is the formatter check.

A `presence_playtime` case compares the result, whether it threw, the requests (`Replay` pins method, URL, body and headers, and fails on a left-over exchange), the runner calls, the log lines, every store file the case changed (before and after, with the key order inside a queue item kept), `onlineRegistrations`, `keepAlivePending` and the timeline. The recording puts `http` events into its timeline lazily, so their place among the markers is not chronological; the replay compares the events (`http`, `log`) with each other and the markers with each other. One field edited in a case fails naming the case and the field (four edits tested). The recorded payload's `"version":"0.0.0-oracle"` is replayed as `0.11.0` (the oracle's `appInfo.version` and its `User-Agent` disagreed; Rust has one version), a recording artifact and not a delta.

An `init--` case is the TS boot driven in its recorded order: offline, `boot::init` (the replay notes `call refresh`, then the two registrations and the sweep registration in the TS words), then online with `restore_manifests` and `redist_check` in turn, noting `online callback #n` between them and the two `getDownloadQueue` calls the TS made when a redist update is due.

## Deltas

Each is a commit of its own naming its `deltas.json` (D-13).

| Key | File | What differs | Commit |
|---|---|---|---|
| `gog-playtime-drain-offline-skips-post` | presence_playtime | quirk (e): an offline session joins `failed` once and is not posted (TS: pushed and posted anyway, so queued twice offline throughout) | `94415adc42` |
| `gog-playtime-lock-expires` | presence_playtime | the lock is read with the cache's 360 minute expiry (TS `has()` never expired it) | `a90923e0c9` |
| `gog-playtime-queue-never-expires` | presence_playtime | the queue is read through `entries()`: a session older than 360 minutes was lost by the TS `get()` | `a471a541f2` |
| `gog-presence-playtime-failure-logs-status-only` | presence_playtime | a presence request with no response logs `Network Error`, not `connect ECONNREFUSED host:port` | `2c1c383028` |
| `gog-manifest-restore-parse-failure-logs-length-only` | library | `Unable to get data of <app>: stdoutLength: <N>` for `init--darwin--import-unparseable` | `9edbe77c6c` |
| `gog-redist-check-parse-failure-logs-length-only` | library | `Failed to read gog redist manifest manifestLength: <N>` for `init--darwin--redist-manifest-unreadable` | `9edbe77c6c` |

The D-09 key's text names the nine `init--` cases that seed an installed game with no folder (each logs the one Warning). The credentials failure line (`Error getting GOG credentials: Unexpected end of JSON input`) in four presence and playtime cases is 92-15's `gog-credentials-parse-failure-logs-length-only`. The three expiry and offline deltas have no recorded case that differs except offline-flicker and offline-throughout; the lock and queue ones are pinned by tests in `golden_presence_playtime.rs` over a clock moved past the lifespan. This plan is the only writer of `golden/library/deltas.json` in wave 11 (SUMMARY says so, as the plan asked).

## API coverage (for COVERAGE.md; replayed endpoints only)

- `presence.gog.com` `POST users/{id}/status` and `DELETE users/{id}/status` (`presence--` 29 cases, the tracer test and the quit-drain tests).
- `gameplay.gog.com` `GET games/{app}/users/{id}/sessions` and `POST games/{app}/users/{id}/sessions` (`playtime--` 27 cases), `GET clients/{app}/users/{id}/achievements` with `X-Gog-Lc` (`achievements--fetch--` 7 cases).
- `content-system.gog.com` `GET dependencies/repository?generation=2` (`init--darwin--redist-build-id-differs`, `redist-same`), and, through 92-19, `GET products/{id}/os/{os}/builds` and the manifest CDN (`init--darwin--manifest-restore-gen1`, `gen2`, `no-current-build`).
- gogdl `auth` and `import` through the runner seam; gogdl and comet internals are opted out.

## Deviations from Plan

**1. [Rule 3 - Blocking] Two files outside the ten were edited.**
- `tests/golden_library_reads.rs` pins the whole key set of `golden/library/deltas.json` (`deltas_json_names_exactly_the_deltas_this_file_names`), so the two keys this plan adds made it fail. Its `DELTAS` list gained the two names (commit `9edbe77c6c`). `golden_library.rs` tolerates extra `gog-` keys and needed nothing.
- `tests/golden_setup.rs` held `OWNED_BY_92_20 = ["redist--darwin--offline"]` (92-16's owed-forward, restated in this dispatch). The case is `checkForRedistUpdates`' offline gate; `replay_redist` now drives it through `boot::redist_check` over an offline context, the list is gone, the partition test names the case, the measured count is 15 and `SETUP_FLOOR` is 18 (raised, never lowered). Commit `790d2288e8`.

**2. [Plan wording] `init_bounded` answers a bool, so `run_bounded` answers the outcome.** The plan's signature is `-> bool`; the `gog_boot_init` op needs what the op did, so `run_bounded -> Option<InitOutcome>` is the work and `init_bounded` is its bool.

**3. [Plan wording] `redist_check(ctx)` takes no host.** Nothing in the check spawns gogdl or asks for credentials (`user::is_logged_in` and the repository GET); the first online leg owns the one `getCredentials`.

**4. [Rule 1 - Bug avoided] A second, path-only read of the redist manifest's depots.** 92-16's `read_redist_manifest` keeps a depot's executable only when it has `arguments` too (its setup needs both), and the recorded manifests in the `init--` cases have a `path` and no `arguments`; the TS here read `executable.path` alone. `redist_check` uses 92-16's reader for the classification, `HGLInstalled` and `build_id`, and reads the `(dependencyId, executable.path)` pairs itself. No manifest text is logged either way.

**5. [Plan wording] `reconcile_user` has no failure warning.** The TS bootstrap warned only when `getUserDetails()` rejected. `user::user_details` never rejects (every failure is a log line of its own and a `None`), so the warning arm has nothing to say, and writing it for a `None` would log a second line the TS never wrote. A panic is `guarded`'s `<op>:panic`.

**6. [Plan wording] The TS 20 s delay before the Mac arch sweep is not here.** The shell's boot task owns the delay (as for Epic); `sweep` begins at once.

## Quirks

- **(e) fixed** (above). `playtime--drain--offline-flicker` replays with the connection offline for the whole drain, where the TS dropped it for one check.
- The credentials lines of `playtime--update--no-credentials` and two others come from 92-15's code, not this plan's.
- `presence--set--200` shows the recording's lazy `http` sync (its marker is before its request); no behavior.

## Authentication Gates

None.

## Known Stubs

None. Every function here is wired to a caller in this crate or to an op; the callers that are not in 92 (the shell's exit drain, the boot task, the online transition) are 92.1's and are listed below.

## Threat Flags

None beyond the plan's register. T-92-104 (no token, user-id URL or body in a log): the presence and playtime failure lines carry the lead text and a status, an axios code or axios's category, and `no_log_error_or_answer_carries_the_token_or_the_endpoint` plants `tok-PLANTED-20` and searches every log line and answer; the boot lines carry a length or a category. T-92-105 and T-92-106: the tracer test and `a_tick_holds_the_registrant_only_while_its_post_runs_and_the_token_ends_it`, and the quit drain's never-answering endpoint. T-92-107: `a_held_import_ends_with_the_token...` and `a_held_request_ends_with_the_token_and_a_held_one_ends_at_the_bound` (no partial manifest, `gog-boot` released). T-92-108: the drain keeps the queue on a cancel and the lock is released by a guard. T-92-109: `the_sweep_probes_at_most_twenty...` and `the_sweep_is_for_a_mac_and_needs_a_probe`.

## Owed forward

- "92-26: `GogHooks` calls `presence::{hook_set_presence, hook_clear_presence}` and `playtime::update_gog_playtime`; it adds no presence or playtime logic."
- "92.1: adds `presence::quit_drain` to `handle_exit`'s drains as `gog-presence` in `ExitBudget::DEFAULT` (`hold_exit_drain_open` on overrun); starts the keep-alive from the boot task; runs `boot::init_bounded` with the shell's Mac arch probe under the shared `LIBRARY_INIT_TIMEOUT` after the version-change clear (D-11); calls `boot::when_online` and `presence::on_online` at the online transition; wires `playtime::drain_when_online` at boot and `presence::setting_changed` to `disableGOGPresence`; makes `clearCache` (`gog_achievements`) a Rust op over `achievements::clear`; hands a boot `redistQueue` element to the TS download queue and 32-bit verdicts to the Windows-reinstall offer."
- "92.1: moves each `presence.rs` and `boot` op that gains a channel from `CLI_ONLY_OPS` to `OPS`."

Also owed, from this plan's own findings:

- **92.1 (boot wiring detail):** `boot::init` runs the online legs itself when the app is online and answers `onlineLegs: "owed"` when it is not; the shell then calls `boot::when_online` (or `gog_boot_when_online`) at the transition, which runs the manifests restore, the redist check and the user reconcile. `playtime::clear_stranded_lock` is part of `init`; `playtime::drain_when_online` is the separate boot call (it logs the disabled-sync debug line and owes the drain when offline), and `presence::set_when_online` the presence one. `init` reads `disableLogs` from the global setting itself; the CLI op has no argument for it. The 20 s sweep delay and the probe (`lipo`, `file` through `gamelib-proc`, each bounded) are the shell's.
- **92.1:** the refresh a cut boot op started is the library's shared single flight: it ends with the token at exit, not with the boot op's bound.
- **92-25:** the four `presence_playtime` keys and the two `library` keys above, and the D-09 key's extended text, belong in the phase's delta ledger; `golden_library_reads.rs` pins the whole `library` key set and `golden_library.rs` a subset.
- **92-21 / 92-24:** the install and launch flows that end a play session call `playtime::update_gog_playtime` through 92-26's `GogHooks` with the two times as ISO 8601 text.

## Self-Check: PASSED

The five created source and test files, the five modified ones and the two `deltas.json` files exist, and the eight task commits (`c02edfa107`, `f6a7d657c3`, `94415adc42`, `a90923e0c9`, `a471a541f2`, `2c1c383028`, `790d2288e8`, `9edbe77c6c`) are ancestors of HEAD. The tracer printed `tracer presence posts=2 after-cancel=0 drain-overran=true`. `golden_presence_playtime` prints `compared 65 floor 65`, `golden_library_init` `library init compared 14 floor 14`; no `pending delta` remains. The acceptance greps hold: three `gog_presence_*` arms in `presence.rs`, none of `reqwest`, `std::env`, `std::process`, `Command::new`, `libc::kill`, `PR_SET_PDEATHSIG`, `thread::sleep` outside comments in `presence.rs`, none of `reqwest`, `std::env`, `std::process`, `Command::new`, `toJSON` in `playtime.rs` and `achievements.rs`, `create_missing_gogdl_manifest` twice in `boot/init.rs` and none of `flate2`, `ZlibDecoder`, `gogdl-redist-manifest`, `reqwest`, `std::env`, `Command::new` in `boot/`, four `fix(92-20)` commits each naming a `deltas.json`. STATE.md was not touched (the concurrent session owns its position fields); ROADMAP.md got the `92-20-PLAN.md` line and the 20/26 count by hand, and the collective `92-02..92-26` line stays unticked. No commit touches `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs`, `runner.rs`, `http.rs`, `stores.rs`, `mirror.rs`, `refresh.rs`, `redist.rs`, `overlay.rs` or `tests/{common,library_golden}/mod.rs`.
