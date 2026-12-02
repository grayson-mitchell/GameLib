---
phase: 90-steam-services-and-typescript-depot-path
plan: 14
subsystem: steam
tags: [rust, steam, tauri-shell, rustinvoke, services-assembly, boot-jobs, shutdown-contract]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-07 token cache, trigger and probe; 90-08 session policy and configure gate; 90-09 client setup; 90-11 sign-in; 90-12 redeem; 90-13 the Rust Refresh; 90-10 the Refresh inputs
provides:
  - gamelib-steamsvc services.rs - Services (one CachedToken, one AuthTriggerState, one gated SessionPolicy, SignIn, ClientSetup, RefreshDeps) and the install/current slot
  - steamsvc_dispatch.rs - the production ports (config document, owner with the Mac arch check, sign-in sink, helper spawn and https download), install_steamsvc, the boot jobs and the exit/EOF hook
  - seven steamsvc_* rustInvoke channels (probe_credential, session_acquire, session_acquire_open, ensure_client_ready, note_auth_trigger, note_refresh_trigger, refresh), none carrying a token
  - the shell-only ack-less steamSignInChanged frame (schema and caller in sidecarInternal.ts)
affects: [90-15, 90-16, 90-17, 90-18]

status: complete
commits: 3
plan_head_before: 8f0a5491dd39ac81f13637eeb9e57ef9b684e1c7
plan_head_after: b9d7c2f7d1be6b3ace923f66d4d4f2b0574462c4
actuals:
  tokens: 27600
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "The shell reads the process-wide services slot per call (services::current()), so a rustInvoke handler is a thin decode, one asyncapi::block_on and a one-word log line; there is no sidecar fallback and a call before install answers steamsvc:not-ready"
    - "A boot job is run_bounded: its own thread holding a steamsvc-boot registrant, the caller waiting recv_timeout(bound), an abandoned job finishing alone - so a hung CM call ends the boot thread's wait at its bound without ever blocking setup or exit"
    - "The generated Args validate the shape and the handler re-decodes strictly (deny_unknown_fields, bounded text, closed word lists), the crate-side re-validation steamlib_dispatch also relies on, because the generator emits no deny_unknown_fields"
    - "A download writes <dest>.part and renames it only when the byte count matches the announced length, so the final name only ever holds a whole installer"

key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/src/services.rs
    - src-tauri/crates/gamelib-steamsvc/tests/services.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - .planning/phases/90-steam-services-and-typescript-depot-path/deferred-items.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/lib.rs
    - src-tauri/src/main.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src/backend/sidecar/sidecarRpc.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/__tests__/dialogOptionForwarding.test.ts

key-decisions:
  - "The sign-in sink does not latch or publish in Rust: the sign-in probe owner is TS until 94, so ShellSignInSink sends the labels-only steamSignInChanged frame and 90-15's listener applies it (P-10). The Rust epoch has already fenced a stale verdict, so a frame carries nothing to re-decide"
  - "install_steamsvc takes the user-data directory as a third argument and is called after knownfix_dispatch::install (still after install_steamlib_owner) because RefreshHost needs the known-fix context, which is built later in run_setup"
  - "steamsvc_session_acquire and steamsvc_refresh get the sidecar's finite 10-minute long ceiling (RUST_LONG_INVOKE_TIMEOUT_MS). The plan says the steamcm acquire and refresh are in that set today; they are in UNBOUNDED_RUST_CHANNELS today. The finite ceiling follows the plan's acceptance criterion and is safe: the Keychain read is bounded in Rust and the CM logon is bounded"
  - "Marking the services shutting down is one-way and is called from the sidecar-EOF hook as the plan asks: an EOF means the app is quitting or restarting (the dead-sidecar dialog's Restart is a full app.restart()), never an in-place sidecar respawn"
  - "ShellOwnerPort looks the owner up on every call and wraps verify_flipped_native (90-13's carry-over): on a Mac it skips apps with an active install poll, asks the owner's mac_arch_check_needed, runs steampoll's Mach-O probe and hands the verdict to the owner"

patterns-established:
  - "A shell test installs a Services built over fake ports (a refusing CM with hang switches, no owner, a real StoreHost on a FakeHome profile) and calls the handler on a plain thread"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SC2 / D-10: the shell installs one Services at boot (session policy with the configure gate, the cached token over the Keychain or gated dev-vault source, trigger, sign-in, redeem, client setup and Refresh) and steamsvc_probe_credential is answered through rustInvoke on a plain thread"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/services.rs (5 tests) and src-tauri/src/steamsvc_dispatch.rs tests (cargo test --bin gamelib-shell steamsvc_dispatch, 27 passed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "P-01/P-11/T-90-41/T-90-42: the seven steamsvc_* channels exist with generated Args as their schema; none takes or returns a token; note_auth_trigger admits six words and never boot-probe; every handler runs through asyncapi::block_on and logs channel and outcome only"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts (steam services block); src-tauri/src/steamsvc_dispatch.rs decode and handler tests"
        status: pass
    human_judgment: false
  - id: D3
    description: "P-08: steamsvc_session_acquire and steamsvc_refresh carry the sidecar's finite long rustInvoke ceiling"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/dialogOptionForwarding.test.ts (the long-set equality)"
        status: pass
    human_judgment: false
  - id: D4
    description: "P-10: steamSignInChanged is a shell-only ack-less frame whose payload is a label and, for a verdict, one of three outcome words"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts (steamSignInChanged); steamsvc_dispatch each_sign_in_change_is_one_labels_only_frame_payload"
        status: pass
    human_judgment: false
  - id: D5
    description: "D-19: the configure (10 s), the owed Mac Steam go-online (5 s) and the legacy refreshToken removal run on a thread of their own, each bounded, none able to hold up setup or exit; the legacy line is logged only when the key was present; exit and the sidecar EOF mark the services shutting down before the steamcm close with no new wait"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamsvc_dispatch tests (a_hung_configure_ends_at_its_bound..., a_hung_restore_ends_at_its_bound, the_legacy_key_is_removed_once..., marking_shutting_down_...) and tauriShellSource.test.ts (two ordering pins)"
        status: pass
    human_judgment: false
  - id: D6
    description: "T-90-44: the client setup's installer is fetched over https only (every redirect hop too) to a temporary name and renamed only when whole; helpers are spawned through gamelib-proc SpawnClass::Helper with the console hidden on Windows"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamsvc_dispatch tests (a_download_over_http_is_refused_before_any_request_or_file, a_download_lands_on_its_final_name_only_when_whole, a_helper_run_is_its_exit_code_or_a_fixed_category)"
        status: pass
    human_judgment: false
  - id: D7
    description: "SC3 of Phase 85 (no new Keychain prompt in a live app) and a live run of the new boot jobs"
    requirement: "STM-02"
    verification:
      - kind: human
        ref: "owed: no TS caller reaches a steamsvc_* channel yet and the Rust boot jobs read no Keychain slot, so a live run here would measure nothing; the prompt count is first observable when 90-16/90-18 route callers onto the Rust token read"
        status: deferred
    human_judgment: true
    notes: "Carried forward from 90-07 D5. Not self-approved."
  - id: D8
    description: "The download streaming path and the helper spawn against a real server and a real process"
    requirement: "STM-02"
    verification:
      - kind: human
        ref: "owed to a live guided Steam-client install (Windows and macOS): the unit tests cover the https refusal, the rename-when-whole rule, the throttle and the exit-code mapping, not a real HTTPS transfer or a UAC launch"
        status: deferred
    human_judgment: true

duration: 32min
completed: 2026-12-02
---

# Phase 90 Plan 14: Steam services installed in the shell Summary

**The Steam services are assembled over production ports and installed at boot, seven token-free `steamsvc_*` rustInvoke channels reach them, the configure / owed go-online / legacy-key jobs run in-process under their bounds, sign-in changes leave as a labels-only frame, and exit plus sidecar EOF fence late acquires with no added wait.**

## Performance

- **Duration:** 32 min (2026-12-02T08:12:39Z to about 08:45Z)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 16 changed in the three task commits (4 created)

## Accomplishments

- **Tracer (Task 1):** `Services::new(ServicesConfig)` builds one shared `CachedToken`, `AuthTriggerState`, `SessionPolicy` (with `with_configure_gate`, which the goldens built without), `SignIn`, `ClientSetup` and `RefreshDeps`; `install` / `current` / `install_for_test` / `reset_for_test` are the slot. The shell's `steamsvc_dispatch.rs` supplies the ports - the `steam_store/config.json` document over the store host (origin Rust), the owner, the emitter, a spawner - and `install_steamsvc` chooses the token source with `steam_secrets::steam_token_source()` (the gated dev vault or the Keychain slot). `steamsvc_probe_credential` is a generated-contract channel, a zod tuple, a `rust_dispatch` arm and a handler answering `"unknown" | "healthy" | "expired"`.
- **Six more channels (Task 2):** `session_acquire`, `session_acquire_open`, `ensure_client_ready`, `note_auth_trigger`, `note_refresh_trigger`, `refresh`. A strict, bounded re-decode sits behind each generated Args. `boot-probe` is not in the trigger enum and the handler refuses it too. `RUST_STEAMSVC_SESSION_ACQUIRE` and `RUST_STEAMSVC_REFRESH` are in the sidecar's finite long-timeout set.
- **Sign-in frame, ports, boot and exit (Task 3):** `ShellSignInSink` sends `steamSignInChanged`; `ShellSpawnPort` spawns helpers through `gamelib-proc` and downloads https-only through a `.part` rename; the boot thread runs `ConfigureGate::ensure` (10 s), `wrap_restore_if_owed(Boot)` (5 s, skipped when the configure failed) and the legacy `refreshToken` removal (logged only when present); `handle_exit` and the sidecar EOF hook call `steamsvc_mark_shutting_down()` before the steamcm close, pinned in `tauriShellSource.test.ts`.

## Task Commits

1. **Task 1 (tracer): Services installed at boot, probe answered through rustInvoke** - `c5a769cb0`
2. **Task 2: the six remaining channels, long timeouts for acquire and refresh** - `c491f823b`
3. **Task 3: sign-in frame, spawn and download ports, boot jobs, exit and EOF hooks** - `b9d7c2f7d`

The tracer gate: default `end-of-phase` mode with an automated-only `<verify>`, so Task 1's checks were re-run end to end before expansion (contract check, 6 shell tests, crate tests, clippy on the touched files, jest, codecheck, prettier) and passed.

## Verification

- `pnpm check:ipc-contract`: up to date. `pnpm codecheck`: clean.
- `cargo test --bin gamelib-shell`: 1108 passed (27 in `steamsvc_dispatch`). `cargo test -p gamelib-steamsvc`: all 17 binaries pass, including the new `services` (5).
- `cargo clippy --bin gamelib-shell --tests`: no finding in any file this plan touched (the 12 pre-existing findings remain in untouched files). Touched Rust files are `rustfmt`-clean.
- jest: `rustInvokeSchemas`, `tauriShellSource` (303 + 2 new pins), `sidecarInternal`, `dialogOptionForwarding`, `sidecarShutdownFlagSource`, `quitTeardownWiring`, `rustChannelAllowlist` all pass. Prettier over every written TS path: clean (`ipcSchemaSnapshot.json` is prettier-ignored, generated).
- Acceptance: `grep -c steamsvc_probe_credential src-tauri/src/ipc_contract.rs` is 3; `install_steamsvc` is called once in `main.rs`, after `install_steamlib_owner`; seven `RUST_STEAMSVC_*` constants; no steamsvc Args field is a refresh token; `steamSignInChanged` appears 3 times in `sidecarInternal.ts`; no `Command::new` in `steamsvc_dispatch.rs`.

## Decisions Made

See `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `steam_secrets.rs` was missing from `SHELL_SOURCE_FILES`/`SHELL_SOURCE_PARTS`**
- **Found during:** Task 1 (`cargo test --bin gamelib-shell` ran the guard `shell_source_files_names_every_shell_module_file`, red since 90-07 added the module)
- **Fix:** named it in both lists (and `steamsvc_dispatch.rs` too); the source-text gates now scan it
- **Files modified:** `src-tauri/src/main.rs`
- **Commit:** `c5a769cb0`

**2. [Rule 1 - Plan inconsistency] The generated Args structs do not deny unknown fields**
- **Issue:** the plan's tests say each Args struct rejects an unknown field; `genIpcContract` emits plain `Deserialize`, with `.strict()` enforced only by zod on the sending side
- **Fix:** each handler re-decodes with a local `deny_unknown_fields` struct and bounded text (the crate-side re-validation `steamlib_dispatch` already relies on) and the tests assert rejection there; the generated Args still run first, so `boot-probe` is refused twice
- **Commit:** `c491f823b`

**3. [Rule 1 - Plan inconsistency] "as the steamcm acquire and refresh are today" is not so**
- **Issue:** `RUST_STEAMCM_SESSION_ACQUIRE` and `RUST_STEAMCM_REFRESH` are in `UNBOUNDED_RUST_CHANNELS` today, not the long set
- **Fix:** the two steamsvc channels join `LONG_RUST_CHANNELS` (a finite 10 minutes), as the acceptance criterion requires; the existing `dialogOptionForwarding` census test, which pins that set, was extended
- **Files modified:** `sidecarRpc.ts`, `dialogOptionForwarding.test.ts`
- **Commit:** `b9d7c2f7d`

**4. [Rule 3 - Blocking] `install_steamsvc` signature and call site**
- The plan's `install_steamsvc(app, store_host)` needs the user-data directory, and `RefreshHost.known_fix` needs the known-fix context built after `install_steamlib_owner`. It takes `user_data` as a third argument and is called after `knownfix_dispatch::install`, inside the same `if let Some(paths)` block; still after `install_steamlib_owner`.

**5. [Rule 3 - Blocking] Census tests that count channels and arms**
- `rustInvokeSchemas.test.ts` (240 -> 247 channels), `tauriShellSource.test.ts` (247 dispatch arms, the arm allow-list) and `sidecarInternal.test.ts` (17 -> 18 channels, the new fixture) pin counts the new channels change.

**6. [Rule 1 - Plan inconsistency] The Task 2 constant-count grep cannot be met under prettier**
- `grep -cE "^export const RUST_STEAMSVC_[A-Z_]+ = 'steamsvc_"` counts 2, because prettier wraps the other five declarations onto two lines. The equivalent `^export const RUST_STEAMSVC_[A-Z_]+ =` count is 7.

**Total deviations:** 6 (3 Rule 3, 3 Rule 1), none changing a behaviour the plan describes.

### Known interim state (owed to 90-15)

`ipcSchemaCoverage.test.ts` ("every channelSchemas key is registered or declared") is red from this plan: the plan adds `steamSignInChanged` to `sidecarInternal.ts` and its sidecar listener is 90-15's. See `deferred-items.md`. Nothing sends the frame before a TS caller reaches a `steamsvc_*` channel.

## Issues Encountered

- Pre-existing failures left alone (logged in `deferred-items.md`): `cargo clippy --bin gamelib-shell -D warnings` (12 errors in untouched files), workspace `cargo fmt --check` on `src/ipc_contract.rs`, `steamLibPortComplete.test.ts` (D-30 expects `deletedBy: 90`, the schedule says `90.2` since 90-03) and `humbleFixtureRedaction.test.ts` (the untracked Humble `recorded/real` capture).
- A full `cargo test -p gamelib-steamsvc` stalled for tens of seconds launching `golden_trigger` for the first time after a rebuild, as 90-08 and 90-09 recorded, and completed on its own.
- `cargo clippy` caught `Option::is_none_or` against the shell's MSRV 1.77.2 (stable since 1.82); replaced with `map_or(true, ..)`.

## Known Stubs

None. `ShellSignInSink` still only sends a frame and the sidecar listener does not exist until 90-15; that is the plan's staging, not a stub in this plan's goal.

## Threat Flags

None beyond the register. The one new network path (the guided installer download) is T-90-44: https-only at every redirect hop, `.part` then rename, helpers through `gamelib-proc`. T-90-41 (boot-probe not noteable, origin allowlist), T-90-42 (no token in any channel, frame or log line), T-90-43 (configure 10 s and restore 5 s on a spawned thread, exit adds a flag only) are mitigated by the tests under `coverage`; T-90-SC: no package was installed.

## Next Phase Readiness

90-15 can move the renderer channels onto `steamsvc_dispatch` (it adds `STEAMSVC_SLICE` routes and the sign-in listener, which turns `ipcSchemaCoverage` green). 90-16/17 call the seven channels from the TS shim layer. The configure is idempotent, so the TS session policy and this one coexist until 90-18. The live no-new-Keychain-prompt run (coverage D7) is still owed and is first measurable once a TS caller reaches the Rust token read.

## Self-Check: PASSED

- Created files exist: `services.rs`, `tests/services.rs`, `steamsvc_dispatch.rs`, `deferred-items.md`.
- Commits `c5a769cb0`, `c491f823b`, `b9d7c2f7d` are ancestors of HEAD; `git rev-list --count 8f0a5491d..HEAD` was 3 at SUMMARY time, matching `commits: 3`.
