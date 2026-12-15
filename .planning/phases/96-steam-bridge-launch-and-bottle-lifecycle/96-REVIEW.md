---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
reviewed: 2026-12-10T06:43:21Z
depth: standard
files_reviewed: 99
files_reviewed_list:
  - meta/__tests__/gen_vtables.test.ts
  - meta/backendDiCeilings.cjs
  - meta/backendDiCeilings/storeManagers.steam.bridge.json
  - native/steam-bridge/helper/bridge_helper.c
  - src-tauri/crates/gamelib-log/src/bridge.rs
  - src-tauri/crates/gamelib-steambridge/Cargo.toml
  - src-tauri/crates/gamelib-steambridge/src/helper/lines.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/other_session.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/ports.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/probe.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/protocol.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/ready.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/ready/tests.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/registry.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/runtime.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/secret.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/spawn.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/wait_notice.rs
  - src-tauri/crates/gamelib-steambridge/src/lib.rs
  - src-tauri/crates/gamelib-steambridge/src/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/prod.rs
  - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_helper_protocol.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_helper_ready.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_helper_spawn.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_other_session.rs
  - src-tauri/crates/gamelib-steambridge/tests/helper_log_contract.rs
  - src-tauri/crates/gamelib-steambridge/tests/helper_ports/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/helper_probe_loopback.rs
  - src-tauri/crates/gamelib-steambridge/tests/helper_real.rs
  - src-tauri/crates/gamelib-steambridge/tests/shutdown_helper.rs
  - src-tauri/src/ipc_contract.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/sidecar.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/steaminstall_dispatch.rs
  - src/backend/__tests__/diPhaseGates.test.ts
  - src/backend/__tests__/dialogOptionForwarding.test.ts
  - src/backend/__tests__/engineWineShimSchedule.test.ts
  - src/backend/__tests__/fakeHomeIsolation.test.ts
  - src/backend/__tests__/launchPortComplete.test.ts
  - src/backend/__tests__/loggerPortComplete.test.ts
  - src/backend/__tests__/moduleStateCensus.test.ts
  - src/backend/__tests__/nativeSeamPortComplete.test.ts
  - src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeHelperProtocol.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeHelperSpawn.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeOtherSession.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeSessionMonitor.oracle.test.ts
  - src/backend/__tests__/quitHandler.test.ts
  - src/backend/__tests__/quitTeardownWiring.test.ts
  - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
  - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
  - src/backend/__tests__/steamLaunchPortComplete.test.ts
  - src/backend/__tests__/steamLaunchShimSchedule.test.ts
  - src/backend/__tests__/steamLibShimSchedule.test.ts
  - src/backend/__tests__/steamServicesShimSchedule.test.ts
  - src/backend/__tests__/tauriShellSource.test.ts
  - src/backend/host/openExternal.ts
  - src/backend/quitHandler.ts
  - src/backend/services/managerDeps.ts
  - src/backend/services/types.ts
  - src/backend/sidecar/__tests__/appShellFlows.test.ts
  - src/backend/sidecar/__tests__/bootstrap.test.ts
  - src/backend/sidecar/__tests__/phase70PassthroughCensus.test.ts
  - src/backend/sidecar/__tests__/playtimeQueueBootDrain.test.ts
  - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/sidecar/sidecarRpc.ts
  - src/backend/sidecar/steamFlowRegistration.ts
  - src/backend/storeManagers/__tests__/createStoreManagers.test.ts
  - src/backend/storeManagers/index.ts
  - src/backend/storeManagers/steam/__tests__/bridgeHelperStops.test.ts
  - src/backend/storeManagers/steam/__tests__/ensureLaunchHelperReady.test.ts
  - src/backend/storeManagers/steam/__tests__/removeCopies.test.ts
  - src/backend/storeManagers/steam/__tests__/steamPlayHereRegistration.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts
  - src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts
  - src/backend/storeManagers/steam/bridge/bridgeStopProbe.ts
  - src/backend/storeManagers/steam/gameBridgeLaunch.ts
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
  - src/backend/storeManagers/steam/localFiles/__tests__/fixtures/stubRustSteamFiles.ts
  - src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts
  - src/backend/storeManagers/steam/session/bridgeReplies.ts
  - src/backend/storeManagers/steam/session/bridgeShims.ts
  - src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts
  - src/backend/testUtils/steamBridgeHelperWire.ts
  - src/backend/testUtils/steamBridgeOracle/bottleRig.ts
  - src/backend/testUtils/steamBridgeOracle/harness.ts
  - src/backend/testUtils/steamBridgeOracle/helperRig.ts
  - src/backend/testUtils/steamBridgeOracle/launchRig.ts
  - src/backend/testUtils/steamBridgeOracle/sessionRig.ts
  - src/backend/testUtils/testServices.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/common/types/sidecarTransport.ts
findings:
  critical: 0
  warning: 4
  info: 8
  total: 12
  necessity: 1
status: issues_found
---

# Phase 96: Code Review Report

**Reviewed:** 2026-12-10T06:43:21Z
**Depth:** standard
**Files Reviewed:** 99
**Status:** issues_found

## Summary

The review covered the new Rust helper (`gamelib-steambridge/src/helper/*`, `prod.rs`), the shell wiring
(`steambridge_dispatch.rs`, `sidecar.rs`, `steaminstall_dispatch.rs`, `ipc_contract.rs`, `rust_dispatch.rs`), the
TypeScript cutover (`bridgeShims.ts`, `bridgeReplies.ts`, `gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`, the
stop probe, the deadline path, the quit handler, `bootstrap.ts`, the play-here registration) and the test rigs. For
modified files only the diff since `fd168a544` was reviewed.

Most of the hard properties the phase set out to hold do hold:

- The secret is checked as 64 lowercase hex on both sides.
- The probe binds `Ipv4Addr::LOCALHOST` only.
- The appId is checked as digits in `ensure_spawned` before any path is built.
- The registry lock is never held across a spawn or a wait.
- The helper spawn goes through `gamelib-proc` and holds a Registrant until `on_exit`.
- Every clock sleep wakes on the global shutdown token within 50 ms.
- The real-binary tests (`helper_real.rs`, `helperIntegration.test.ts`) run under a fake HOME.
- No golden fixture holds a real-looking secret: the 64-hex values are `aaaa…`/`6161…` patterns.

Four defects need fixing:

- **WR-01:** the fail-closed narrowing of a *rejected* ensure now poisons the bridge session and offers the
  bottled-Steam fallback. Before the cutover, a rejection did neither.
- **WR-02:** the readiness budgets run on the wall clock.
- **WR-03:** an ensure that is already running is not cancelled by the new sidecar-EOF stop-all, so it can register a
  fresh "playing" claim after the stop-all.
- **WR-04:** the per-spawn secret is handed to `ProcSpec`, which derives `Debug`. This contradicts the crate's
  T-28-04 claim.

## Warnings

### WR-01: A rejected or unreadable helper ensure poisons the bridge session and offers the bottled-Steam fallback

**File:** `src/backend/storeManagers/steam/gameBridgeLaunch.ts:566-597`, `src/backend/storeManagers/steam/session/bridgeReplies.ts:447-492`
**Issue:** `parseHelperEnsureReply` maps every rejection to `{ status: 'unreachable', ready: false }`. This includes
`steambridge:shutting-down`, `steambridge:not-ready`, `helper:no-runtime`, `helper:no-rng`, `helper:state-dir` and a
lost reply at the 10-minute long ceiling.

The launch body treats `unreachable` as a bridge defect:

- it calls `markBridgeFailedThisSession`;
- it sends `steamBridgeSetupRequired` with `fallbackAvailable: true`, which offers bottled Steam.

Before the cutover, a rejection from `ensureBridgeHelperReady` (a spawn failure) went through the
`try { … } finally { … }` with no `catch`. The launch failed without poisoning the session and without offering a
fallback.

So a quit that races a Play, or a transient Rust-side refusal, now records the game as bridge-failed for the session
and routes the user toward bottled Steam. Project policy says known-bad must not reroute to bottled Steam. It also
cannot tell "the bridge for this game is broken" apart from "the ensure never ran".

**Fix:** Keep the rejection distinct from a real `unreachable`, and do not poison or offer a fallback for it:

```ts
// bridgeReplies.ts
export type HelperEnsureStatus = /* … */ | 'rejected'
export function parseHelperEnsureReply(raw: unknown): HelperEnsureReply {
  if (raw instanceof Error) {
    logWarning(`steambridge_helper_ensure: rejected (${rejectionWord(raw)})`, LogPrefix.Steam)
    return { status: 'rejected', ready: false }
  }
  // …
}
// gameBridgeLaunch.ts
const steamStateCause = /* … */ || helperReady.status === 'rejected'
```

Alternatively, have `ensureLaunchHelperReady` let the rejection propagate, as the pre-cutover code did.

### WR-02: The readiness budgets use the wall clock, so a clock step can stretch "bounded" waits without limit or cut them short

**File:** `src-tauri/crates/gamelib-steambridge/src/prod.rs:680-684`, `src-tauri/crates/gamelib-steambridge/src/helper/ready.rs:222-227,530,545`
**Issue:** `SystemHelperClock::now_ms` reads `SystemTime::now()`. `ready.rs` measures three budgets as
`now_ms().saturating_sub(start)`:

- `wait_until` (the 1.5 s LISTEN wait and the 20 s READY wait);
- the 60 s Steam wait.

If the clock steps backwards (an NTP correction, a manual change, a time-zone or sleep/wake resync), `saturating_sub`
pins `elapsed` at 0 until the wall clock catches up. A 20 s READY wait can then last as long as the step. A forward
step ends the 60 s Steam hold at once.

`sleep()` itself is monotonic (`Instant`), so only the budget arithmetic is affected. That breaks the documented
contract: "Every wait inside is bounded (the 60 s Steam wait, the 20 s READY wait…)". Shutdown still ends the wait,
but the user is left at a frozen "Waiting for Steam".

**Fix:** Make `now_ms` monotonic:

```rust
pub struct SystemHelperClock { shutdown: Shutdown, origin: std::time::Instant }
fn now_ms(&self) -> u64 {
    u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
}
```

No caller needs epoch milliseconds. The `now_ms() > 1_700_000_000_000` test assertion would change.

### WR-03: An ensure that is already running is not cancelled by `on_sidecar_eof_stop_helpers` or a per-app stop, and keeps spawning full-AppID helpers

**File:** `src-tauri/src/steambridge_dispatch.rs:630-634`, `src-tauri/crates/gamelib-steambridge/src/helper/ready.rs:528-578`, `src-tauri/crates/gamelib-steambridge/src/helper/spawn.rs:208-307`
**Issue:** The new sidecar-EOF hook stops every registered helper, "so none keeps a playing claim with nobody to end it"
(T-96-30). Each `rustInvoke` runs on its own detached thread (`sidecar.rs:577`), and an ensure can hold for 60 s or
more. Nothing tells that ensure the sidecar is gone:

1. Its next loop iteration (`ready.rs:577`, `entry = spawns.spawn(false)?`) spawns a new full-AppID helper. That
   helper's `SteamAPI_InitFlat` registers "playing" with Mac Steam.
2. No one is left to stop it. `on_sidecar_eof_stop_helpers` has already run, and the TS monitor is gone.
3. The claim stays for as long as the dead-sidecar dialog stays up. That is exactly the claim T-96-30 is meant to
   prevent, and it can sign another device out ("Logged In Elsewhere").

The same applies to a user's Stop during the "Waiting for Steam" hold. `stopBridgeSession` calls
`steambridge_helper_stop`, which removes the current entry. The hold loop then respawns one at the next interval and
can answer `ready`.

**Fix:** Give the registry a generation (or a `CancellationToken` per appId) that `stop`/`stop_all` advance. Capture it
at the top of `ensure_ready` and check it before each `spawns.spawn(..)`; a changed generation answers
`ReadyError::ShuttingDown` (or a new `Stopped`). For example:

```rust
// registry.rs
epoch: AtomicU64, // bumped by stop_all() and stop(app_id)
pub fn epoch(&self) -> u64 { self.epoch.load(Ordering::SeqCst) }
// ready.rs, before every spawn
if ctx.registry.epoch() != started_epoch { return Err(ReadyError::ShuttingDown); }
```

### WR-04: The per-spawn secret is placed in `ProcSpec.env`, and `ProcSpec` derives `Debug`

**File:** `src-tauri/crates/gamelib-steambridge/src/prod.rs:638-640`, `src-tauri/crates/gamelib-core/src/process.rs:57-63`
**Issue:** `ProcHelperSpawner::spawn` copies `req.env` (which holds `GAMELIB_BRIDGE_SECRET=<64 hex>`) into
`ProcSpec.env`. `ProcSpec` is `#[derive(Debug, Clone)]`.

The helper module documents T-28-04 in two places:

- `helper/mod.rs:11-12`: "no type here that holds one derives either";
- `ports.rs:9-11`: "neither HelperCtx nor anything that holds a secret derives Debug".

Once the secret is inside `ProcSpec`, a single `{:?}` of a spec anywhere in `gamelib-proc` or a caller (a diagnostics
line, an error path, a `dbg!`-style trace) writes the launch secret to `gamelib.log`. Nothing in the tree prints a spec
today, so the leak is latent. But it rests only on discipline, which is the class T-28-04 was written to rule out.

`SpawnRequest` (`ports.rs:25`) is also `Clone`, and that leaves further copies of the secret in memory.

**Fix:** Redact env values in `ProcSpec`'s `Debug`, with a manual impl that prints env keys only. Or add a
`secret_env: Vec<(String, Secret)>` field that is never `Debug`, and have `run_spec` apply it at `cmd.envs(..)` time:

```rust
impl fmt::Debug for ProcSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProcSpec")
            .field("program", &self.program)
            .field("env_keys", &self.env.iter().map(|(k, _)| k).collect::<Vec<_>>())
            /* … */
            .finish()
    }
}
```

## Info

### IN-01: Already-defended-elsewhere: `ensure_op` re-checks the shutdown token that `ops::dispatch` checked just before

**File:** `src-tauri/crates/gamelib-steambridge/src/helper/ops.rs:151-153`
**Category:** necessity
**Issue:** `crate::ops::dispatch` (`ops.rs:97-99` of the crate root) already returns `steambridge:shutting-down` when
`ctx.shutdown.token().is_cancelled()`. In the shell, `BridgeCtx.shutdown` and `HelperCtx.shutdown` are the same
`global()` token (`steambridge_dispatch.rs:81` and `helper_ctx_over`). The second check only covers the few
microseconds between the two calls, and any later shutdown is caught by the clock's `Slept::ShuttingDown`.
**Fix:** Drop the check, or keep it with a comment saying it exists for callers that bypass `dispatch`.

### IN-02: Two copies of `is_app_id_arg`, and a production `play_here` path that `play_here_op` does not use

**File:** `src-tauri/crates/gamelib-steambridge/src/helper/ops.rs:183`, `src-tauri/crates/gamelib-steambridge/src/helper/other_session.rs:382-400`
**Issue:** `play_here` and `play_here_value` are public production functions that call `kick_other_session`. Only
tests and the golden replay use them, and `play_here_op` duplicates their validation and calls the kick directly. The
doc on `play_here_op` says it "is the one place in the crate that calls the kick (T-96-36; a source test pins it)",
which these functions contradict.
**Fix:** Have `play_here_op` delegate to one shared validator and kick path (export `is_app_id_arg` once), or mark
the golden-only entry points `#[doc(hidden)]` and correct the T-96-36 claim.

### IN-03: The pinned dylib path is logged, contrary to the spawn module's stated delta, and a shutdown is logged as a timeout

**File:** `src-tauri/src/steambridge_dispatch.rs:459-463,491-495`
**Issue:**

- `ShellSteamApiPin::resolve` logs `steam api pin: source={source} path={path} …`. The path is under the user's home,
  so it names the account. `spawn.rs:20-21` claims "no log line names … the pinned dylib (a deliberate delta from
  `helperSpawn.ts`)", which is only true of the spawn line.
- When shutdown cancels `await_reply`, the call is counted as a late waiter and logs "UNPINNED (still resolving after
  10000ms)", which is false.

**Fix:** Log `source` and `elapsedMs` only, and return a distinct result for the shutdown case so it logs nothing or
"shutting down".

### IN-04: `other_session_op` and `stop_op` accept a non-numeric appId, which then appears in log lines

**File:** `src-tauri/crates/gamelib-steambridge/src/helper/ops.rs:172-179`, `src-tauri/crates/gamelib-steambridge/src/helper/other_session.rs:271-283`
**Issue:** Both ops bound the appId only by UTF-16 length (zod `steamsvcText(64)` adds no pattern). `LaunchGuard::check`
interpolates it into INFO lines (`appId {} …`). The ensure and play-here paths do require digits.
**Fix:** Apply `is_valid_app_id` in both ops, answering `bad-args` or `{ kind: 'unknown', reason: 'bad-app-id' }`.

### IN-05: `ShellNoticeSeq::next` holds its mutex across the `steampoll_next_notice_seq` dispatch

**File:** `src-tauri/src/steambridge_dispatch.rs:540-560`
**Issue:** `last` is locked before `(self.read)()` runs. Concurrent notices (two launches waiting) wait on each other
while a counter read is in progress.
**Fix:** Call `read()` first, then lock only to update `last` and compute the fallback.

### IN-06: `LineRelay` carries an unterminated line without bound

**File:** `src-tauri/crates/gamelib-steambridge/src/helper/lines.rs:177-184`
**Issue:** The helper's stderr also carries Steam client output. If it never writes `\n`, `carry` grows without limit
for the life of a game session. The 64 KiB capture cap in `prod.rs` does not apply to the streamed sink.
**Fix:** Cap `carry` (for example at 64 KiB). On overflow, emit it as a line and reset it.

### IN-07: A shutdown during the pin wait can make an ensure answer `unreachable` with a setup frame, instead of `shutting-down`

**File:** `src-tauri/crates/gamelib-steambridge/src/helper/ready.rs:403-416`, `src-tauri/crates/gamelib-steambridge/src/helper/spawn.rs:208-307`
**Issue:**

1. The pin resolve returns `None` when shutdown begins.
2. `ensure_spawned` and `ProcHelperSpawner` spawn anyway; `run_spec` returns at once because shutdown has begun.
3. If `on_exit` marks the entry exited before `wait_until` sleeps, `wait_for_port` answers `None`, which becomes
   `Unreachable`.
4. That emits `steamBridgeSetupRequired` while the app is quitting, and through WR-01 it poisons the session.

**Fix:** In `Spawns::spawn`, check `ctx.shutdown.token().is_cancelled()` before `ensure_spawned` and return
`ReadyError::ShuttingDown`.

### IN-08: A missing helper binary surfaces as `unreachable`, not `helper:helper-missing`

**File:** `src-tauri/src/steaminstall_dispatch.rs:241-256`, `src-tauri/src/steambridge_dispatch.rs` (`helper_ctx_over`, `helper_path`)
**Issue:** The helper context takes the lexically guarded path only (no existence check, by the boot no-I/O rule). In a
build without the binary, `ensure_spawned` gets `Ok`, the spawn fails inside `gamelib-proc`, and `on_exit` reports
`code=null`. The readiness machine then answers `unreachable`, marks the bridge failed and offers the fallback. The
documented `helper:helper-missing` word is never produced in production.
**Fix:** Check existence lazily on first use in `ensure_spawned` (for example `helper_path.is_file()`, answering
`SpawnError::HelperMissing`). That keeps boot free of I/O.

---

_Reviewed: 2026-12-10T06:43:21Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
