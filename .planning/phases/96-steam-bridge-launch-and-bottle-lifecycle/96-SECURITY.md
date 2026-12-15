---
phase: "96"
slug: steam-bridge-launch-and-bottle-lifecycle
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
block_on: high
register_authored_at_plan_time: true
created: "2026-12-10"
---

# Phase 96 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

---

## Trust Boundaries

The 29 boundaries below are deduplicated across the 26 plans. The plans column names every plan whose threat model lists the boundary.

| Boundary | Description | Plans |
|----------|-------------|-------|
| Recorder to committed golden | Anything the recorder captures becomes a committed file. | 96-01, 03, 05, 08, 20, 22 |
| Helper child stderr to Rust parser | Another process's announcement could be mistaken for this helper's. | 96-02 |
| Loopback socket to frame decoder | A frame's declared length is attacker-controlled. | 96-02 |
| Crate to OS process | The helper is a long-lived child that must not outlive GameLib. | 96-04 |
| Op args to filesystem path | The appId becomes a directory name under the state root. | 96-04 |
| Production TS (`gameBridgeLaunch.ts`) | A refactor on the live launch path. | 96-05 |
| Helper stderr to `gamelib.log` | Helper lines are relayed verbatim into the shared log. | 96-06 |
| `gamelib.log` to bridge census | The census's verified claim depends on the exact line shape. | 96-06 |
| GameLib to helper loopback port | The probe authenticates to a listener any local user can reach. | 96-07 |
| Readiness loop to process table | The Steam wait respawns helpers. | 96-07 |
| Recorder to helper binary | A kick against a real account signs a session out. | 96-09 |
| GameLib to Mac Steam (through the helper) | The kick disconnects another device's Steam session. | 96-10 |
| Helper stdout and stderr to log | Steam's own noise. | 96-10 |
| Recorder to CrossOver bottles | Lifecycle, discard and reap functions stop, create and delete bottles. | 96-11, 14 |
| Golden to Rust machine | The replay is the only proof the port preserved the guard and the Steam wait. | 96-12 |
| Sidecar to shell (`rustInvoke`) | Stop and hosting arrive from TS. | 96-13 |
| Shell boot | The helper context is built at boot. | 96-13 |
| Sidecar death to live helpers | A helper whose TS owner died. | 96-13 |
| Renderer to sidecar to shell | The Play-here appId is renderer input. | 96-15, 17 |
| Shell to sidecar (reply) | The ensure answer carries the per-spawn secret back to TS until 96.2. | 96-15, 17 |
| Test to real helper binary | The real helper loads Steam's dylib from HOME. | 96-16, 18 |
| GameLib exit to live helpers | The drain must end every helper. | 96-16 |
| Quit path | A wrong hosting answer ends a game without asking. | 96-17 |
| Sidecar boot | Removing a boot step must not reorder the rest. | 96-19 |
| Recorder to real processes and dialogs | The launch path runs wine and talks to Steam. | 96-20, 22 |
| Recorder to process table and windows | The monitor reads `ps` and raises windows. | 96-23 |
| Deletion to behaviour coverage | A deleted file's behaviour must live on in Rust under a golden. | 96-21, 24 |
| Recorder to wineserver, bottles and dialogs | The deadline and Stop kill and show in production. | 96-25 |
| Schedules to later sub-phases | A mis-dated row hides an overdue deletion. | 96-26 |

---

## Threat Register

63 threats: T-96-01 to T-96-62, plus T-96-SC counted once. The register was authored at plan time (`register_authored_at_plan_time: true`). One row per threat ID; the plan that declares each threat is in the first column. All paths are relative to the worktree root. `SC` means `src-tauri/crates/gamelib-steambridge`.

| Threat ID | Category | Component | Severity | Disposition | Status | Evidence |
|---|---|---|---|---|---|---|
| T-96-01 (96-01) | Info disclosure | `helper_protocol` goldens | low | mitigate | CLOSED | The only 64-hex values in the committed goldens are `aaaa...` and `6161...` synthetic patterns. No `/Users/` appears in any golden. The one stray hex is an unrelated hash in `coverage--shim-tables.json`. |
| T-96-02 (96-02) | Info disclosure | `helper/secret.rs` | high | mitigate | CLOSED | `SC/src/helper/secret.rs:40-49` uses `getrandom::getrandom` and hex-encodes it. `Secret` (line 14) has no Debug or Display. An RNG failure returns the error word `helper:no-rng`, never a weak fallback. WR-04 adds a redacting `Debug` for `ProcSpec` at `src-tauri/crates/gamelib-core/src/process.rs:97-117`. Test at `SC/src/prod.rs:1031`. `SpawnRequest`, `Entry`, `EnsureAnswer` and `HelperCtx` derive no Debug. |
| T-96-03 (96-02) | DoS | `helper/protocol.rs` decode | medium | mitigate | CLOSED | `MAX_FRAME_BYTES = 65536` at `protocol.rs:20`. `checked_frame_end` (lines 169-197) rejects an oversize declared length before any slice. |
| T-96-04 (96-02) | Spoofing | `helper/lines.rs` | medium | mitigate | CLOSED | `lines.rs:85-93` and the READY and INIT parsers accept a line only when `appid` equals the expected id. The port must be at least 1024 and fit a u16 (`MIN_EPHEMERAL_PORT`, line 24). |
| T-96-05 (96-03) | Info disclosure | `helper_spawn` goldens | medium | mitigate | CLOSED | The spawn golden holds `envKeys` only, with `"secret": "<secret>"`. No 64-hex string and no `/Users/` appear in `golden/helper_spawn`. |
| T-96-06 (96-04) | Elevation of privilege | `ProcHelperSpawner` | high | mitigate | CLOSED | The spawn goes through `gamelib_core::ProcSpec` and `SpecProcRunner.run_streamed` (`SC/src/prod.rs:631-657`), which `gamelib-proc/src/spec.rs:1` documents as the Helper class. The crate source has zero `Command::new`, `libc::kill` or `PR_SET_PDEATHSIG` (grep). The source-rule gate is `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts:644-650`. |
| T-96-07 (96-04) | DoS | helper lifetime | high | mitigate | CLOSED | `SC/src/prod.rs:596` and `:655` hold a `steambridge-helper` Registrant for the child's life. `Registry::stop` and `stop_all` cancel `entry.stop` (`registry.rs:222`, `:246`, `:299`). The drain proof is `tests/shutdown_helper.rs:87-` (passes). |
| T-96-08 (96-04) | Tampering | helper binary path | high | mitigate | CLOSED | `spawn.rs:242` takes the program only from `ctx.helper_path`. The shell fills it from `lexically_guarded_bundled_helper` (`src-tauri/src/steambridge_dispatch.rs:679`; guard at `steaminstall_dispatch.rs:244-256`: absolute, no `..`, filename `steam-bridge-helper`). No op argument carries a path. |
| T-96-09 (96-04) | Tampering | state dir | medium | mitigate | CLOSED | `is_valid_app_id` (digits only, `spawn.rs:76-78`) runs before `state_dir_for` joins a path (`spawn.rs:233-246`). `create_state_dir` uses mode 0o700 (`spawn.rs:126-134`). |
| T-96-10 (96-05) | Info disclosure | `helper_ready` goldens | medium | mitigate | CLOSED | `<secret>` appears in 20 `helper_ready` goldens. No bare 64-hex string appears in that family. |
| T-96-11 (96-05) | Tampering | `ensureLaunchHelperReady` extraction | medium | mitigate | CLOSED | `src/backend/storeManagers/steam/gameBridgeLaunch.ts:112-120` is the extracted function. `ensureLaunchHelperReady.test.ts` exists, and the launch oracle covers the path. |
| T-96-12 (96-06) | Info disclosure | GameLib helper log lines | high | mitigate | CLOSED | The spawn log lines in `spawn.rs` name no secret, helper path or pin path. `SC/tests/helper_log_contract.rs:348` (`no_line_gamelib_writes_for_the_helper_holds_the_secret_or_a_path`) plants the secret and the paths and carries a non-empty guard (passes). |
| T-96-13 (96-06) | Repudiation | census verified claim | high | mitigate | CLOSED | `helper_log_contract.rs:182` reads the census regex literals. Line 285 plants a dropped prefix and a lowercased HELLO, and both fail. |
| T-96-14 (96-06) | Info disclosure | admitting bridge INFO lines | medium | mitigate | CLOSED | `src-tauri/crates/gamelib-log/src/bridge.rs:49-81` records the 46-site INFO census and leaves the exclusion list empty. `grep` finds no `log::*` site that formats a secret. |
| T-96-15 (96-07) | Spoofing | `TcpHelperProbe` | medium | mitigate | CLOSED | `SC/src/helper/probe.rs:86-90` connects to `Ipv4Addr::LOCALHOST` only. A wrong request id breaks the probe, and so do oversize and range frame errors. The port comes from the appid-matched LISTEN line via `Registry::connection`. |
| T-96-16 (96-07) | Tampering | auth failure handling | medium | mitigate | CLOSED | `ready.rs:325-329` answers unreachable with its own log line for a refused HELLO. Test `ready/tests.rs:638` and `tests/helper_probe_loopback.rs:150`. |
| T-96-17 (96-07) | DoS | the Steam wait | medium | mitigate | CLOSED | Budget 60,000 ms and interval 3,000 ms (`ports.rs:149-150`). `ready.rs:566-568` checks the budget before every respawn. The clock port sleeps in 50 ms slices that wake on shutdown (`prod.rs:SystemHelperClock`, monotonic after WR-02). `ready.rs` contains no `thread::sleep`. |
| T-96-18 (96-08) | Info disclosure | `helper_ready` goldens | medium | mitigate | CLOSED | Same golden scan as T-96-10 and T-96-05: no hex, no `/Users/`, no `unscripted`. `steamBridgeFixtureRedaction.test.ts` scans the whole golden root for account paths and SteamID64s. |
| T-96-19 (96-09) | DoS | the kick in a recorder | high | mitigate | CLOSED | `harness.ts:449-460` makes `runHelper` a scripted function that rejects with "unscripted helper run" otherwise. No process starts. |
| T-96-20 (96-09) | Info disclosure | recorded stderr tails | low | mitigate | CLOSED | The runner is scripted. The kept tail is 300 characters (`other_session.rs:136-143`). `golden/other_session` holds 36 case files plus the manifest. |
| T-96-21 (96-10) | Elevation of privilege | `kick_other_session` | high | mitigate | CLOSED | The only production call is `play_here_op` (`helper/ops.rs:201-210`). The crate source test is at `ops.rs:687-700`. The C helper refuses unless signed in and another session is playing (`native/steam-bridge/helper/gamelib_playingsession.h:~200-215`, `"nobody-playing"` and `signed-out`). See IN-02 below. |
| T-96-22 (96-10) | Info disclosure | helper stderr in logs | medium | mitigate | CLOSED | `other_session.rs:54-55` and `:136-143` (`STDERR_TAIL_CHARS = 300`). Test at `:608`. |
| T-96-23 (96-10) | DoS | a hung helper run | low | mitigate | CLOSED | `HELPER_TIMEOUT` 10 s and `KICK_TIMEOUT` 15 s (`other_session.rs:41,52`). `ShellHelperRun` spawns through `SpecProcRunner` with the timeout and cancel (`steaminstall_dispatch.rs:340-375`). |
| T-96-24 (96-11) | Tampering | operator's real bottles | high | mitigate | CLOSED | `bottleRig.ts:289` throws on an unscripted program. The oracle runs inside `withSteamBridgeOracleProfile`, which builds `createFakeHomeProfile` (`harness.ts:343-356`). `fakeHomeIsolation.test.ts` exists. |
| T-96-25 (96-11) | Tampering | sibling per-game bottle | high | mitigate | CLOSED | `steamBridgeBottleLifecycle.oracle.test.ts:830-968` takes the sibling digest before and after and asserts the sibling is never named (`bridgeBottleNameOf`). `bottle-remove-sibling-untouched` is floored at 7. `sharedBridgeBottleRetired.test.ts` exists. |
| T-96-26 (96-12) | Repudiation | replay strength | medium | mitigate | CLOSED | `tests/golden_helper_ready.rs:333` (ports `finish()`), `:576`, `:653` (planted mutations fail), and the floor at `:61` and `:511`. Deltas are listed with reasons (`:601`, `:617`). |
| T-96-27 (96-12) | Elevation of privilege | guard order | high | mitigate | CLOSED | `ready.rs:518-520` asks the guard before the first spawn. `:526-530` asks it before the identity-only respawn. `:595-597` asks it before each hold respawn. The replay uses the real `LaunchGuard` (`golden_helper_ready.rs:360`). |
| T-96-28 (96-13) | Tampering | `steambridge_helper_stop` args | medium | mitigate | CLOSED | The generated Args decode (`ipc_contract.rs:4318-4319`, `steambridge_dispatch.rs:824-826`) runs first. `HelperStopArgs` has `deny_unknown_fields` and a UTF-16 bound (`ops.rs:111-125`). `registry.stop(&app_id)` touches only the named entry. Test at `steambridge_dispatch.rs:2646`. |
| T-96-29 (96-13) | DoS | boot | medium | mitigate | CLOSED | `helper_ctx_over` builds handles only (`steambridge_dispatch.rs:636-692`). The runtime is a `OnceLock` built on first spawn (`SC/src/helper/runtime.rs:13`). Test `steambridge_dispatch.rs:2131` runs over a nonexistent path and spawns nothing. |
| T-96-30 (96-13) | DoS | orphan helpers after sidecar crash | high | mitigate | CLOSED | `src-tauri/src/sidecar.rs:654` calls `on_sidecar_eof_stop_helpers`, which calls `registry.stop_all()` (`steambridge_dispatch.rs:630-634`). A source-order test is at `:2638`. WR-03 stop generations (`registry.rs:100-258`) stop an in-flight ensure from respawning after the stop. |
| T-96-31 (96-13) | Tampering | pinned dylib path | high | mitigate | CLOSED | `parse_pin_reply` (`steambridge_dispatch.rs:296-338`) requires source `cached`, `snapshot` or `fetched`, an absolute path, the suffix `/libsteam_api.dylib`, and no NUL, CR or LF. The helper re-validates by content (sha256, owner and mode checks, `native/steam-bridge/helper/gamelib_steam_api_pin.h:55,116`). |
| T-96-32 (96-13) | Info disclosure | shell log lines | low | mitigate | CLOSED | `run_op` logs the channel and `answered` or `refused` only (`steambridge_dispatch.rs:787-795`). The pin path line is the documented parity exception (IN-03). |
| T-96-33 (96-14) | Tampering | discard and reap in recordings | high | mitigate | CLOSED | Same rig as T-96-24 and T-96-25. Goldens `bottle_lifecycle--discard-refused-foreign-name`, `--discard-new-bottle-removes-only-its-own` and `--reap-*` exist (manifest 60/60). |
| T-96-34 (96-15) | Info disclosure | ensure reply `secret` | high | mitigate | CLOSED | `run_op` never logs the answer. `parseHelperEnsureReply` (`bridgeReplies.ts:460-508`) validates 64 lowercase hex and logs only a rejection word. `bridgeConfig.ts` logs only the secret's length. `gameBridgeLaunch.ts` never logs the secret. |
| T-96-35 (96-15) | Tampering | `steambridge_play_here` appId | medium | mitigate | CLOSED | `rustInvoke.ts:318-320` and `:1220-1222` (zod `^\d{1,10}$`, `.strict()`). The shell decode is `SteambridgePlayHereArgs` (`ipc_contract.rs:4428`). The crate re-checks via `is_app_id_arg` (`ops.rs:~190-196,205`). |
| T-96-36 (96-15) | Elevation of privilege | the kick | high | mitigate | CLOSED | Source test at `ops.rs:687-700` pins the kick's callers outside `other_session.rs` to `play_here_op`. The helper's idle-account guard is as in T-96-21. See IN-02. |
| T-96-37 (96-15) | DoS | a long ensure | medium | mitigate | CLOSED | `INIT_WAIT_BUDGET_MS = 20_000` at `ready.rs:41`. The 60 s and 3 s schedule is as in T-96-17. `sidecarRpc.ts:468` caps `RUST_STEAMBRIDGE_HELPER_ENSURE` at 10 minutes. |
| T-96-38 (96-16) | DoS | exit with a live helper | high | mitigate | CLOSED | `tests/shutdown_helper.rs:87-` asserts `drain(ExitBudget::DEFAULT.drain_budget())` is empty and within budget. The in-flight ensure answers `steambridge:shutting-down`, no `steambridge-helper` Registrant remains, and both pids are dead. Passes. |
| T-96-39 (96-16) | Info disclosure | real-helper test | medium | mitigate | CLOSED | `tests/helper_real.rs:12-16,68-75,198-203` use a fake HOME (0700) with the HOME and XDG variables appended to every spawn. |
| T-96-40 (96-17) | Info disclosure | `parseHelperEnsureReply` | high | mitigate | CLOSED | `bridgeReplies.ts:471-507` checks the secret against `LAUNCH_SECRET`, the port range 1024-65535, and the ready and status consistency, then fails closed to unreachable. No log line holds the reply. WR-01 adds a distinct `rejected` status handled at `gameBridgeLaunch.ts:571-582`. |
| T-96-41 (96-17) | DoS | quit dialog | high | mitigate | CLOSED | `bridgeReplies.ts:534-536` is false only for exactly `{hosting:false}`. `quitHandler.ts:201-206` treats a rejection or throw as hosting. `quitHandler.test.ts:103` and `:116` pin both. |
| T-96-42 (96-17) | Tampering | `steamPlayHere` appId | medium | mitigate | CLOSED | `steamFlowRegistration.ts:495-501` checks string and `/^\d{1,10}$/` before any call. zod and the crate re-check (T-96-35). |
| T-96-43 (96-17) | Tampering | two registries | medium | mitigate | CLOSED | The four TS helper files are in `DELETED` in `steamLaunchPortComplete.test.ts:122-134` and stay absent (`bridge/helper*` does not exist). The TS registry no longer exists. |
| T-96-44 (96-18) | Info disclosure | helper spawns in the C suite | medium | mitigate | CLOSED | `helperIntegration.test.ts:21` and `:409-423` spawn with `createFakeHomeProfile().childEnv()`, plus the secret via `authedEnv()`. `fakeHomeIsolation.test.ts` exists. |
| T-96-45 (96-18) | Repudiation | coverage of `bridge_helper.c` | medium | mitigate | CLOSED | `grep -cE '^\s+(test\|it)\('` on `helperIntegration.test.ts` is 65, matching the 96-18 SUMMARY before/after table (65 and 65). |
| T-96-46 (96-19) | DoS | quit path | high | mitigate | CLOSED | Hosting read: `src/backend/sidecar/bootstrap.ts:1727-1731` (Rust-backed, fail-closed narrower). `quitHandler.test.ts` and `quitTeardownWiring.test.ts` exist. |
| T-96-47 (96-19) | Tampering | two registries | medium | mitigate | CLOSED | `grep bridgeHelpers` finds only a negative assertion (`bridgeHelperStops.test.ts:187`). |
| T-96-48 (96-20) | Elevation of privilege | launch recorder | high | mitigate | CLOSED | `launchRig.ts:5-9` runs no wine and no helper. `harness.ts:388` rejects an unscripted Rust channel by name. The oracle asserts the golden contains no "unscripted" (`steamBridgeLaunchFlow.oracle.test.ts:1041`). |
| T-96-49 (96-20) | Info disclosure | recorded cfg and env | medium | mitigate | CLOSED | `steamBridgeLaunchFlow.oracle.test.ts:1037-1039` asserts no `/Users/` and no `[0-9a-f]{64}`. 30 `launch_flow` goldens use `<secret>`. A grep over the golden root finds no real secret. |
| T-96-50 (96-21) | Repudiation | coverage lost by deletion | medium | mitigate | CLOSED | `harness.ts:890-907` (`retiredCases`) fails in compare mode when a retired case's golden is missing. The replays `golden_helper_protocol.rs`, `golden_helper_spawn.rs` and `golden_helper_ready.rs` exist. |
| T-96-51 (96-21) | Tampering | a revived helper file | low | mitigate | CLOSED | `steamLaunchPortComplete.test.ts:123-134` (`DELETED`, "stays deleted", no surviving import). The plan named `steamLaunchPortComplete.test.ts`, which is the right file. |
| T-96-52 (96-21) | Tampering | `bridge_helper.c` | low | mitigate | CLOSED | `git diff ab9aa16aa4~1 ab9aa16aa4 -U0 -- native/steam-bridge/helper/bridge_helper.c`, filtered for non-comment lines, returns nothing. The change is comment-only. |
| T-96-53 (96-22) | Elevation of privilege | launch recorder | high | mitigate | CLOSED | Same rig and harness rejection as T-96-48. |
| T-96-54 (96-22) | Info disclosure | recorded cfg and env | medium | mitigate | CLOSED | Same assertions as T-96-49. `steamBridgeFixtureRedaction.test.ts` scans the golden root. |
| T-96-55 (96-23) | Info disclosure | recorded process listings | low | mitigate | CLOSED | `sessionRig.ts:155-156` and `:177-178` reject an unscripted ps listing or command. No `/Users/` in goldens. |
| T-96-56 (96-23) | Tampering | sibling bottle's process | medium | mitigate | CLOSED | Golden `session_monitor--sibling-bottle-process-never-matches.json` exists. |
| T-96-57 (96-24) | Repudiation | guard and kick coverage | high | mitigate | CLOSED | `tests/golden_other_session.rs` and `golden_helper_ready.rs` exist. `golden/other_session` holds 38 files. The oracle is retired and its goldens kept. |
| T-96-58 (96-24) | Tampering | Play here regressing to a launch | medium | mitigate | CLOSED | `bridgeReplies.ts:566-568` returns `raw.ok === true` only. Kick single-caller pin as in T-96-36. |
| T-96-59 (96-24) | Repudiation | orphaned channels | low | mitigate | CLOSED | `.planning/todos/pending/2026-12-10-retire-steam-api-pin-resolve-and-loginusers-offline-mode-channels.md` carries `severity: minor`, `platform: any` and `ready: code` in its first 14 lines, and names 96.4. |
| T-96-60 (96-25) | Tampering | deadline and Stop recordings | high | mitigate | CLOSED | Golden `session_monitor--stop-bridge-session-foreign-bottle-refused.json` exists (45/45 manifest). `sharedBridgeBottleRetired.test.ts` exists. Engine ops are scripted. |
| T-96-61 (96-26) | Repudiation | re-dated rows | medium | mitigate | CLOSED | `steamLaunchPortComplete.test.ts:544-588` (`PHASE_96_ROW`, `PHASE_96_FIXTURES` census). `deletedByProblems` is used in the six `*ShimSchedule.test.ts` files. |
| T-96-62 (96-26) | Repudiation | live-gate mapping | medium | mitigate | CLOSED | `SC/tests/gate_tags.rs:69-83` (`TAG_FLOOR`, 13 entries), with the planted-failure guards named at `gate_tags.rs:12-13`. |
| T-96-SC (all 26 plans) | Tampering | npm, pip and cargo dependencies | low | accept in every plan except 96-02 and 96-06 (mitigate) | CLOSED | `git diff d184455a6f~1 HEAD -- src-tauri/Cargo.lock` shows only 4 added dependency edges (`gamelib-log`, `gamelib-steamfiles`, `getrandom 0.2.17`, `regex`) and no new `[[package]]` block. `getrandom 0.2.17` and `regex 1.13.1` were already in the lock (`Cargo.lock:2485`, `:4706`). Nothing changed in `package.json` or `pnpm-lock.yaml`. Accepted-risk text: see AR-96-01 below. |

*Status: CLOSED means the declared mitigation was found in the implemented code or tests. No row is open, so nothing is counted toward `threats_open`.*
*Severity: critical > high > medium > low. `block_on` is `high`; only open threats at or above it would count.*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party).*

Counts: 63 found, 63 closed, 0 open. Open at or above `high`: 0. Open below `high`: 0.

Verification of the audit: targeted Rust runs passed (`helper_log_contract` 7, `shutdown_helper` 1, `gamelib-steambridge --lib` filters 18, `gamelib-core --lib process` 3).

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-96-01 | T-96-SC | No dependency is added by Phase 96. The only lock change is four dependency edges onto packages already locked or in-repo, and no new package block. | Plan-time disposition in the Phase 96 threat models (96-01 to 96-26, except 96-02 and 96-06 which mitigate), re-verified by gsd-security-auditor | 2026-12-10 |

*Accepted risks do not resurface in future audit runs.*

---

## Informational Notes (non-blocking, unregistered)

These come from `96-REVIEW.md` and have no threat ID in any plan. None blocks ship, and none counts toward `threats_open`. All six remain `open` in `96-REVIEW-DISPOSITION.md`.

| Finding | Note |
|---------|------|
| IN-02 | `play_here` and `play_here_value` (`SC/src/helper/other_session.rs:~382-400`) are public functions that call the kick and are used only by tests and the golden replay. `play_here_op` does not delegate to them. The T-96-36 doc wording ("the one caller") is slightly inexact. The security property holds: the renderer reaches the kick only through `steambridge_play_here`. |
| IN-03 | `steambridge_dispatch.rs:~491` logs the pin path. T-96-32 explicitly accepts this as parity with the old TS line. |
| IN-04 | `other_session_op` and `stop_op` bound the appId by UTF-16 length only, with no digit check. The appId can reach log lines. There is no path join, so T-96-09 is not affected. |
| IN-06 | `LineRelay.carry` (`lines.rs:166-184`) is an unbounded unterminated-line buffer fed by helper stderr. |
| IN-07 | A shutdown during the pin wait can surface as `unreachable` with a setup frame. That feeds the WR-01 session-poisoning path, which WR-01 only closed for a rejected ensure. |
| IN-08 | A missing helper binary surfaces as `unreachable`, not `helper:helper-missing`, for the same reason as IN-07. |

All 26 SUMMARY `## Threat Flags` sections say "None" or map to a registered threat ID, so no SUMMARY flag is unmapped.

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-10

## Security Audit 2026-12-10

| Metric | Count |
|---|---|
| Threats found | 63 |
| Closed | 63 |
| Open | 0 |
