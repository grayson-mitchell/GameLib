# Phase 93: Download manager - Pattern Map

**Mapped:** 2026-12-17
**Files analyzed:** 27 new/modified file groups (deletions listed separately)
**Analogs found:** 26 / 27

All paths are repo-relative and git-tracked. Line numbers are at HEAD `eb66370526`. New symbol and file names are RESEARCH.md recommendations. `ND` below = `src-tauri/crates/gamelib-downloads`.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `ND/Cargo.toml` | config | - | `src-tauri/crates/gamelib-nile/Cargo.toml` | exact |
| `ND/src/lib.rs` | provider | request-response | `src-tauri/crates/gamelib-nile/src/lib.rs` (`dispatch` / `dispatch_sync`) | role-match |
| `ND/src/actor.rs` | store / state machine | event-driven | `src-tauri/crates/gamelib-steamcm/src/anon.rs:152-290` | exact (actor + generation) |
| `ND/src/element.rs` | model | transform | `gamelib_store::json::Json` use in `gamelib-nile/src/library/stores.rs:103-134` | role-match |
| `ND/src/store.rs` | store | CRUD, file-I/O | `src-tauri/crates/gamelib-nile/src/library/stores.rs:92-134` | exact |
| `ND/src/finished.rs` | utility | transform | `src/backend/downloadmanager/finishedList.ts` (port source) | exact |
| `ND/src/run.rs` | service | event-driven | `src/backend/downloadmanager/utils.ts` (port source) + `src-tauri/src/nile_dispatch.rs:235-262` | exact |
| `ND/src/watchdog.rs` | service | event-driven (timer) | `src/backend/downloadmanager/installStallWatchdog.ts` (port source) + select shape in `src-tauri/src/gog_dispatch.rs` `boot_with` | exact |
| `ND/src/notify.rs` | utility | pub-sub | `processNotification` in `src/backend/downloadmanager/downloadqueue.ts` | exact |
| `ND/src/ports.rs` | provider (traits) | - | `src-tauri/crates/gamelib-core/src/clock.rs`, `gamelib-core/src/emitter.rs`, `NativeHost` at `src-tauri/src/native_router.rs:281-290` | role-match |
| `ND/tests/golden_queue.rs` + `fixtures/golden/**/deltas.json` | test | batch | `src-tauri/crates/gamelib-launch/tests/golden_runs_for_me.rs`, `.../fixtures/golden/single_flight/deltas.json` | exact |
| `ND/tests/regressions.rs` | test | event-driven | `src-tauri/crates/gamelib-nile/tests/shutdown_install_stub.rs`, `idle_bound.rs` | role-match |
| `src/backend/testUtils/downloadQueueOracle/harness.ts` (+ oracle test) | test | batch | `src/backend/testUtils/steamLaunchOracle/harness.ts` | exact |
| `src-tauri/src/downloads_dispatch.rs` | provider (shell wiring) | request-response | `src-tauri/src/nile_dispatch.rs`, `src-tauri/src/steamlaunch_dispatch.rs:407-443` | exact |
| `src-tauri/src/downloads_native.rs` (invoke + send handlers) | controller | request-response | `src-tauri/src/nile_native.rs:82-129` (invoke); `SendPayload::AddNewApp` at `native_router.rs:233` (send) | exact |
| `src-tauri/src/native_router.rs` + `src/common/types/ipc/nativeChannels.json` | route / config | request-response | same files, `gog` slice (both kinds) | exact |
| `src-tauri/src/rust_dispatch.rs` + `src/common/types/ipc/rustInvoke.ts` (enqueue, is-running, mark-quitting, run-settled, knownfix use) | route | request-response | `SideloadStop` arm, `rust_dispatch.rs:481-483` | exact |
| `src-tauri/src/relay_commands.rs` (observe `frontendReady`) | middleware | event-driven | shell peek at `abort` send, `relay_commands.rs:159-164` | role-match |
| `src-tauri/src/engine_dispatch.rs` (online edge) | hook | event-driven | `engine_dispatch.rs:706-725` | exact |
| `src-tauri/src/main.rs` (`handle_exit` mark quitting) | config | event-driven | `main.rs:988-997` | exact |
| `gamelib-gog/src/progress_sink.rs`, `gamelib-legendary/src/progress_sink.rs`, `gamelib-nile/src/game/progress_sink.rs`, `src-tauri/src/steaminstall_dispatch.rs` (progress tap) | service | streaming | `gamelib-nile/src/game/progress_sink.rs:103-139` (the send point) | exact |
| `gamelib-gog/src/setup.rs`, `gamelib-nile/src/setup.rs` (awaiting tap) | service | event-driven | `gamelib-nile/src/setup.rs:366-400` (`AwaitingUser` drop guard) | exact |
| D-17 bridge hand-off + post-run frame: Rust sender | service | pub-sub (one-way) | `HandOffs` + `hand_off_redist` in `src-tauri/src/gog_dispatch.rs:195-240` | role-match |
| D-17 bridge hand-off + post-run frame: TS listener (`deletedBy: 98`) | hook | pub-sub | `src/backend/storeManagers/gog/mirror/oneWayFrames.ts:101-122` | exact |
| Bridge launch update gate in Rust, ahead of `steamlaunch_play` | middleware | request-response | TS source `src/backend/storeManagers/steam/bridge/bridgeLaunchUpdateGate.ts`; Rust host `gamelib-steamlaunch/src/ops.rs` | partial |
| `src/backend/__tests__/downloadPortComplete.test.ts` + schedule-row closures | test | batch | `src/backend/__tests__/sideloadPortComplete.test.ts`, `nileShimSchedule.test.ts:128-145` | exact |
| `.github/workflows/rust-test.yml:149`, `src/backend/__tests__/cargoFeatures.test.ts:226`, `src-tauri/Cargo.toml` | config | - | existing `gamelib-nile` entries in each | exact |

The D-09 todo in `.planning/todos/pending/` has no code analog; follow the CLAUDE.md frontmatter rule (`severity:`, `platform:`, `ready:`).

**Deletion only (no analog needed):** `src/backend/downloadmanager/**`, `sidecar/downloadQueueFlowRegistration.ts`, queue arms of `installFlowRegistration.ts` / `appShellFlowRegistration.ts` / `stdinEofRelease.ts` / `bootstrap.ts` / `handlers.ts`, `downloadFile` in `src/backend/utils.ts`, `easydl`, the 93-dated shims and frame listeners. Deletion-plan shape: the `deleted` / `kept` lists in `sideloadPortComplete.test.ts:44-78`.

## Pattern Assignments

### `ND/Cargo.toml`
**Analog:** `src-tauri/crates/gamelib-nile/Cargo.toml`. Copy: `edition = "2021"`, `rust-version = "1.77.2"`, `publish = false`, `[lib] path`, the one-way-dependency comment, `tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "sync"] }`, `tokio-util = "0.7"`, `testing` feature with self dev-dependency, `tokio` `test-util` in dev-deps (paused clock), and:
```toml
[lints.clippy]
dbg_macro = "deny"
todo = "deny"
```
Read `src-tauri/crates/README.md` sections 1, 2, 2b, 2c, 7, 8.

### `ND/src/actor.rs`
**Analog:** `src-tauri/crates/gamelib-steamcm/src/anon.rs`. One owner, command channel plus internal completion channel, generation counter for stale results.

State and loop (lines 152-188):
```rust
struct Actor<B: CmBackend> {
    backend: Arc<B>,
    itx: mpsc::UnboundedSender<Internal<B::Conn>>,
    /// Bumped on every close; results and read completions from an older generation are stale.
    generation: u64,
    shutting_down: bool,
    // ...
}

async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Cmd<B::Conn>>,
             mut irx: mpsc::UnboundedReceiver<Internal<B::Conn>>) {
    loop {
        let idle = self.idle_deadline;
        tokio::select! {
            cmd = rx.recv() => match cmd {
                Some(c) => self.on_cmd(c),
                None => break,
            },
            Some(msg) = irx.recv() => self.on_internal(msg),
            _ = async {
                match idle {
                    Some(d) => tokio::time::sleep_until(d).await,
                    None => std::future::pending::<()>().await,
                }
            } => self.on_idle(),
        }
    }
}
```
Stale-completion guard (lines 193-196):
```rust
Cmd::Done { generation, failed } => {
    if generation != self.generation || self.conn.is_none() {
        return;
    }
```
Spawn work off the actor and report back on `itx` (lines 236-247); never await a run inside the loop:
```rust
tokio::spawn(async move {
    let result = match tokio::time::timeout(ANON_CONNECT_TIMEOUT, backend.connect_anon()).await { ... };
    let _ = itx.send(Internal::Connected { generation, result });
});
```
The run task additionally holds `shutdown.register(<name>)` for its whole life (D-15; see Shared Patterns).

**Parity source for the loop body:** `src/backend/downloadmanager/downloadqueue.ts:298-389` (`initQueue`): prune on startup, Steam already-installed drop with `removeFromQueue(name, true)`, startup-only Steam defer with emit + `break`, `startTime` persisted before emit, finished + remove only when not paused, `deferredToSetup` skips finished, final `idle` unless `paused`.

### `ND/src/store.rs`
**Analog:** `src-tauri/crates/gamelib-nile/src/library/stores.rs:92-134`. Open the registered row through the host; no file I/O in the crate.
```rust
pub fn config_store(ctx: &NileCtx) -> Result<Arc<Store>, StoreUnavailable> {
    let row = row_for_key(CONFIG_ROW).ok_or(StoreUnavailable)?;
    let path = ctx.paths.user_data.join("nile_store").join("config.json");
    ctx.launch.engine.host.open_row(row, path).map_err(|_| StoreUnavailable)
}

pub fn write_library(ctx: &NileCtx, entries: Vec<Json>) -> Result<(), StoreUnavailable> {
    cache(ctx, NileCache::Library)?
        .set(LIBRARY_KEY, Json::Arr(entries))
        .map_err(|_| StoreUnavailable)
}
```
Row: `store/download-manager` (`dir: store`, `name: download-manager`), `src/common/types/ipc/storeTable.json:160`. Elements stay as `gamelib_store::json::Json` (unknown keys kept, FND-06); no closed struct round-trip.

### `ND/src/finished.rs`
**Port source:** `src/backend/downloadmanager/finishedList.ts`. Note the asymmetry: replace uses `status ?? 'abort'`, append uses `status` as is.
```ts
if (elementIndex >= 0) {
  elements[elementIndex] = { ...element, status: status ?? 'abort' }
} else {
  elements.push({ ...element, status })
}
```

### `ND/src/watchdog.rs`
**Port source:** `src/backend/downloadmanager/installStallWatchdog.ts:57-233`.

Exact advance rule, including first observation (`lastPercent = -1`, `lastBytes = undefined`, so any first `bytes` counts) and tracking during a wait:
```ts
const advanced =
  (p.percent !== undefined && p.percent > lastPercent) ||
  (p.bytes !== undefined && p.bytes !== lastBytes)
if (!advanced) return
if (p.percent !== undefined) lastPercent = p.percent   // overwritten even if it dropped, when bytes changed
if (p.bytes !== undefined) lastBytes = p.bytes
if (awaitingDepth > 0) return                          // values tracked, no re-arm
rearm()
```
(RESEARCH's Rust sketch differs: it only raises `last_percent`. Copy the TS, not the sketch.)

Also port: armed at call time; abort before reject, only if `aborts.has(appName)` (info line, else warning line); awaiting depth counter where only 0->1 clears the timer, only 1->0 re-arms, an unmatched end is ignored; no timer exists while suspended.

Timer under the shutdown token, shape from `gog_dispatch.rs` `boot_with`:
```rust
tokio::select! {
    biased;
    _ = token.cancelled() => return,
    _ = tokio::time::sleep(sweep_delay) => {}
}
```
The same shape serves the 5 s startup resume (D-04).

### Progress and awaiting taps (modified runner crates)
**Analog / send point:** `src-tauri/crates/gamelib-nile/src/game/progress_sink.rs:117-127`
```rust
self.ctx.emitter().emit(PROGRESS_UPDATE, vec![payload.clone()]);
if let Some(ui) = self.ctx.ui() {
    ui.send_to_sidecar(PROGRESS_FRAME, vec![payload]);
}
```
Replace the `send_to_sidecar` leg with an injected in-process observer; do not sit behind `ctx.ui()` (absent headless). Awaiting: keep the drop guard `AwaitingUser::begin` / `Drop` at `gamelib-nile/src/setup.rs:366-400` (GOG twin `gamelib-gog/src/setup.rs:780-800`) and change only what it notifies. Before deleting each frame, grep its subscribers.

### `src-tauri/src/downloads_native.rs`
**Analog:** `src-tauri/src/nile_native.rs:82-129`. Validate args first, then `not-ready`, then work:
```rust
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() { Ok(()) } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

async fn login_data_over(ctx: Option<Arc<NileCtx>>, host: impl FnOnce() -> Value, args: Vec<Value>)
    -> Result<Value, String> {
    parse_no_args("getAmazonLoginData", &args)?;
    let ctx = ctx.ok_or_else(|| "getAmazonLoginData:not-ready".to_string())?;
    gamelib_nile::dispatch("nile_login_data", &[host()], &ctx).await
}

pub(crate) fn get_amazon_login_data(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(login_data_noting(nile_ctx().cloned(), runner_host, &GET_AMAZON_LOGIN_DATA_NOTED, args))
}
```
Keep the once-per-boot "answered on the native path" log line (`nile_native.rs:35,62-80`).

Send channels: add a `SendPayload` variant per channel (`native_router.rs:203-235`), a pure `SendValidator` (`:277`), and a slice worker (`:380-425`). The worker is FIFO, so pause/cancel handlers only post a command to the actor and return. Persisted-state slices use `durable = true` (`:373-379`). Blocking work that reaches crate ports goes on `on_plain_thread` (`:136`). Each new slice gets a `native_manifest_*_channels_are_registered_in_the_*_slice` test (`:1664` is the gog one, which has both kinds).

`nativeChannels.json` entry shape: `"kind": "send"|"invoke", "slice", "args": [{name,type,strict}], "returns", "valid": [...], "invalid": [...]` (see its first entry, `logError`).

### `src-tauri/src/downloads_dispatch.rs`
**Analog:** `src-tauri/src/nile_dispatch.rs:235-262` for op arms over an installed context (generated decode, arg-count check, `<op>:not-ready`, `dispatch_sync`); `:279-297` for bounded boot work and its registrant name.

Sidecar death for D-17 (map outstanding bridge runs to `error`): hook beside `on_sidecar_eof_steamlaunch` in the EOF sequence at `src-tauri/src/sidecar.rs:670-688`; the function shape is `steamlaunch_dispatch.rs:407-411`:
```rust
pub(crate) fn on_sidecar_eof_steamlaunch() -> usize {
    let n = registry().cancel_all();
    shell_log(&format!("steam launch ops cancelled on sidecar EOF: {n}"));
    n
}
```

### TS-to-Rust ops (enqueue, is-running, mark-quitting, run-settled)
**Analog:** `src-tauri/src/rust_dispatch.rs:481-483` plus its generated `SideloadStopArgs` in `ipc_contract.rs:6995`.
```rust
RustInvokeChannel::SideloadStop => {
    sideload_dispatch::rpc_sideload_op("sideload_stop", args)
}
```
Declare in `rustInvoke.ts` and regenerate. Sidecar-only; never in the renderer allow-list.

### `relay_commands.rs` (startup trigger)
**Analog:** the shell's peek at a send that is otherwise relayed, lines 159-164:
```rust
if channel == "abort" && wine_dispatch::cancel_install_for_abort(&args) {
    return Ok(());
}
```
For `frontendReady` observe and fall through (the sidecar handler still needs the frame); once-per-process latch (`AtomicBool::swap` as in `nile_native.rs:74`).

### `engine_dispatch.rs` (connectivity edge)
**Analog:** lines 713-725. It only exposes the offline-to-online edge today; the queue also needs online-to-offline.
```rust
let was_online = engine.is_online();
let answer = gamelib_engine::dispatch_sync("engine_set_online", args, engine)?;
if went_online(was_online, engine.is_online()) {
    gog_dispatch::on_online_transition();
}
```

### `main.rs` (`handle_exit`)
**Analog:** lines 988-997. The queue's mark-quitting call goes beside this flag, before `drains` is built and before `cancel_install_runs()`:
```rust
use gamelib_core::shutdown::{global, run_exit, Drain, ExitBudget, FinishContext};
// ... A flag and no wait
steamsvc_mark_shutting_down();
let drains: Vec<Drain> = vec![
```

### D-17 bridge hand-off and post-run frame
**Rust side analog:** `gog_dispatch.rs:195-240` (frame name const with a "Keep in lockstep with `sidecarInternal.ts`" comment; frames produced before sidecar READY are held, bounded by `MAX_HELD_HAND_OFFS`, and released by `on_sidecar_ready_*`).

Route answer to branch on: `steamRouter.ts:127-130` (install) and `:222` (update) — `'result' in answer` means Rust ran it, otherwise `installBottleOrBridge(this, args, answer)` / `driveBridgeUpdate(this, answer)`. Pre- and post-steps that must keep an owner: `removeDemotedNativeOrphan` (`:126`, runs BEFORE the Rust install), `settleInstallAnswer` (`:129`), `clearAutoUpdateAttempt` for attended updates (`:215`, before the Rust update).

**TS listener analog:** `src/backend/storeManagers/gog/mirror/oneWayFrames.ts:101-122`: strict schema from `sidecarInternalSendArgs`, fixed drop line with nothing from the frame, deps read per frame, no await, no timer or handle at import:
```ts
ipc.on('gogRedistQueued', (_event: unknown, ...args: unknown[]) => {
  const parsed = sidecarInternalSendArgs.gogRedistQueued.safeParse(args)
  if (!parsed.success) {
    logWarning(GOG_REDIST_QUEUED_FRAME_DROPPED, LogPrefix.Gog)
    return
  }
  const element = parsed.data[0] as unknown as DMQueueElement
  // ...
  queue.addToQueue(element).catch(() => { logWarning(GOG_REDIST_QUEUE_FAILED, LogPrefix.Gog) })
})
```
Every row this adds to a schedule test is `deletedBy: 98`.

### TS golden recorder
**Analog:** `src/backend/testUtils/steamLaunchOracle/harness.ts` (header lines 1-50 is the contract). Copy: env-gated write mode (`GAMELIB_WRITE_<X>_GOLDEN=1`, compare by default, write from TS only), `golden/<family>/<case>.json` + `MANIFEST.json {count, floor}` + `deltas.json`, `createFakeHomeProfile()` per case, `TZ=UTC`, pinned `Date`, time moved only via `createFakeClock` (`src/backend/testUtils/fakeClock.ts`), no module-level mocks. Copied per phase, not imported.

### `ND/tests/golden_queue.rs`
**Analog:** `src-tauri/crates/gamelib-launch/tests/golden_runs_for_me.rs`: module doc names each documented delta and a test proves the delta was applied; floor constant next to the replay (lines 36-37):
```rust
/// A later edit may raise this, never lower it.
const RUNS_FOR_ME_FLOOR: usize = 58;
```
Recording fakes implement the crate's port traits and log events in the golden's vocabulary (lines 67-116). `deltas.json` is a flat object, slug -> prose description (D-01/D-02 go here, in their own commit).

### `downloadPortComplete.test.ts`
**Analog:** `src/backend/__tests__/sideloadPortComplete.test.ts:44-90`: a `SliceSpec` (`deleted`, `kept`, `forbiddenIdentifiers`, `identifierRoot`, `flag`, `manifestSlice`, `channelsFloor`) passed to `runSlice` from `backend/testUtils/portSliceGate`, plus the `noRollbackFlag` describe with anti-vacuity floors and planted self-tests.

## Shared Patterns

### Shutdown registrant and token
**Source:** `gamelib-core/src/shutdown.rs:71,75,124`; use in `gog_dispatch.rs` `boot_with`
**Apply to:** run tasks, startup timer, any spawned task
```rust
let _registrant = shutdown.register(BOOT_REGISTRANT);
let token = shutdown.token();
```
Tests pass a local `Shutdown::new()` so they never cancel the global token (`native_router.rs:354-356`).

### Clock
**Source:** `gamelib-core/src/clock.rs:7-9`. `Clock::now_ms` for wall time (`startTime` / `endTime`); timers use `tokio::time` (paused clock in tests).

### Logging
**Source:** `gamelib-nile/src/game/progress_sink.rs:113-116`
```rust
ctx.launch.log_sink.general(Prefix::Nile, Level::Info, &line);
```
Queue lines use the DownloadManager prefix. Fixed text on failures; never paths, store error text or frame contents.

### Renderer emission
**Source:** `gamelib-core/src/emitter.rs`; `NativeCtx.emitter` at `native_router.rs:81`. Persist first, then `emit("changedDMQueueInformation", vec![queue, state])`.

### Schedule rows
**Source:** `src/backend/__tests__/nileShimSchedule.test.ts:136-151` (`{ name, file, shape, channel, callers, deletedBy }`). Remove 93 rows with their shims; new transitional rows carry `deletedBy: 98`.

## No Analog Found

| Item | Role | Data Flow | Reason |
|---|---|---|---|
| Two-halved hand-off with a run token (D-17: one-way frame out, TS-to-Rust "run settled" op back, cancel frame) | service | request-response over pub-sub | Both halves have analogs (above), but no existing code correlates them by token. Compose per D-17; the actor's generation number is the natural token. |

## Metadata

**Analog search scope:** `src-tauri/src/`, `src-tauri/crates/{gamelib-nile,gamelib-gog,gamelib-launch,gamelib-steamcm,gamelib-steamlaunch,gamelib-store,gamelib-core}`, `src/backend/{downloadmanager,storeManagers,testUtils,__tests__}`, `src/common/types/ipc/`
**Pattern extraction date:** 2026-12-17
