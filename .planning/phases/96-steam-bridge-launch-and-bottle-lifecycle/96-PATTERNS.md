# Phase 96 (sub-phase 96 only): Native Bridge Helper Port - Pattern Map

**Mapped:** 2026-12-10
**Scope:** recorders/tracer + native helper port (spawn, LISTEN/READY, other-session guard + Play-here kick, one-helper-per-appId registry, `bridge helper [<appId>]:` log relay, `isBridgeHosting` to Rust). All analog paths are git-tracked.
**Analogs found:** 11 / 12 (one partial)

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src-tauri/crates/gamelib-steambridge/src/helper/mod.rs` (ops, registry) | service | request-response + registry | `src/ops.rs` dispatch + `src/flight.rs` | role-match |
| `.../helper/spawn.rs` (spawn_helper_tokio, line relay) | service | streaming (stdout/stderr lines) | `gamelib-proc/src/spawn.rs:89-113` + TS `helperSpawn.ts:275-296` (oracle) | role-match |
| `.../helper/lines.rs`, `probe.rs` (LISTEN/READY/INIT, frames) | utility | transform (pure) | TS `helperSpawn.ts`, `protocol.ts` (recorded as pure vectors) + `verdict.rs` | role-match |
| `.../helper/ready.rs` (readiness state machine) | service | event-driven | TS `helperProcess.ts` (oracle) + `install/ports.rs` seam shape | partial |
| `.../helper/other_session.rs` (guard, kick) | service | request-response | TS `otherSessionPlaying.ts` + `install/ports.rs` | role-match |
| `.../helper/ports.rs` (spawner, clock, socket, runner traits) | config/ports | n/a | `src/install/ports.rs` | exact |
| `.../src/ops.rs` (OPS + `route()` additions) | route | request-response | itself, lines 28-100 | exact |
| `src-tauri/src/steambridge_dispatch.rs` (fill ports, `run_op`) | provider | request-response | itself (`bridge_ctx`, `ShellBridgeEngine`, `redist_ctx`) | exact |
| `.../tests/golden_helper_ready.rs`, `golden_other_session.rs` | test | golden replay | `tests/golden_install_flow.rs`, `tests/common` | exact |
| `.../tests/shutdown_helper.rs` | test | shutdown | `tests/shutdown_install.rs` | exact |
| `.../tests/gate_tags.rs` (FAMILIES, TAG_FLOOR) | test/config | census | itself, lines 25-60 | exact |
| `src/backend/testUtils/steamBridgeOracle/helperRig.ts` + `*.oracle.test.ts` | test rig | golden record | `harness.ts` (`withSteamBridgeOracleProfile`, `recordStep`) | exact |
| TS `sidecarTransport.ts` (`RUST_STEAMBRIDGE_*`), zod tuples, `isBridgeHosting` shim | config | request-response | existing `RUST_STEAMBRIDGE_*` entries (`sidecarTransport.ts` ~1014-1031, 2499-2508) | exact |

## Pattern Assignments

### Op registration and shutdown (`ops.rs`, every new helper op)
**Analog:** `src-tauri/crates/gamelib-steambridge/src/ops.rs:28-100`
```rust
pub const OPS: &[&str] = &[ "steambridge_install", ... ];   // sorted; add steambridge_helper_* here
pub fn dispatch(op: &str, ctx: Option<&BridgeCtx>, args: &[Value]) -> Result<Value, String> {
    if !OPS.contains(&op) { return Err(format!("{op}:unknown-op")); }
    let Some(ctx) = ctx else { return Err(NOT_READY.to_string()); };
    if ctx.shutdown.token().is_cancelled() { return Err(SHUTTING_DOWN.to_string()); }
    let _registrant = ctx.shutdown.register("steambridge");
    std::panic::catch_unwind(AssertUnwindSafe(|| route(op, ctx, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}
```
Args: `#[serde(rename_all = "camelCase", deny_unknown_fields)]` struct plus `decode::<T>(op, args)` (lines 63-75), UTF-16 length bounds via `utf16_len`, `ID_MAX`. Ops are sync on the rustInvoke worker. The helper's readiness wait (up to 60 s Steam wait plus 20 s init) belongs on the long/unbounded rustInvoke list as 95.2 did for install. Give the helper its own ctx slot (like `RedistCtx` and `InstallCtx`); do not widen `BridgeCtx`.

### Helper process spawn (`helper/spawn.rs`)
**Analog:** `src-tauri/crates/gamelib-proc/src/spawn.rs:89-113`
```rust
pub fn spawn_helper_tokio(cmd: &mut tokio::process::Command, label: &'static str)
    -> std::io::Result<(tokio::process::Child, HelperGuard)>
```
Move the `HelperGuard` into the same task as the child. Never `Command::spawn`, `libc::kill` or `PR_SET_PDEATHSIG` (crate port-complete rule). Stop with `gamelib_proc::kill_tree::terminate_group`. The helper task holds a `global()` Registrant (name e.g. `steambridge-helper`) and `select!`s on `shutdown.token().cancelled()`.

### Long-lived tokio task with Registrant (helper watcher, relay, kick)
**Analog:** `src-tauri/crates/gamelib-engine/src/launch/deadline.rs:103-146`
```rust
let registrant = ctx.shutdown.register("engine-deadline");
let quit = ctx.shutdown.token();
runtime.spawn(async move {
    let _registrant = registrant;
    tokio::select! {
        biased;
        () = quit.cancelled() => { /* drop the entry */ }
        () = cancelled.cancelled() => {}
        () = tokio::time::sleep(delay) => { /* fire */ }
    }
});
```
Take the Registrant before `spawn`, bind it inside, use `biased;` with quit first, and clean the registry entry on every arm. The tokio runtime is the crate-owned one (`gamelib-engine lib.rs:1461-1485`); capture `Handle::try_current()` and map failure to a `no-runtime` word as `ArmError` does.

### Log relay (contract-critical)
**Oracle (TS to record, then delete):** `src/backend/storeManagers/steam/bridge/helperSpawn.ts:275-296`
```ts
logInfo(`bridge helper [${appId}]: ${trimmed}`, LogPrefix.Steam)   // stdout, INFO
logWarning(`bridge helper [${appId}]: ${trimmed}`, LogPrefix.Steam) // stderr, WARN
```
Rust: one log line per helper line, the prefix `bridge helper [<appId>]: ` verbatim, trimmed, empty lines skipped, a line carry buffer with a final flush on EOF (`createLineRelay`). Census reads `meta/bridgeCensus.ts:857-858`. Add a hygiene test in the `install_log_hygiene.rs` shape that asserts the exact prefix and the HELLO line passing unmodified.

### Ports (`helper/ports.rs`)
**Analog:** `src-tauri/crates/gamelib-steambridge/src/install/ports.rs:1-40`. One trait per effect (`Send + Sync + 'static`), channel-named methods, no `Debug` derive, `Err` is a fixed word, never a path or message (T-28-04). Needed: HelperSpawner, Clock (scripted), loopback socket probe, owner store (`bridge_failed`), SteamApiPin resolver (existing `steam_api_pin_resolve` op, in-process), engine ops (`BridgeEngine`).

### Shell wiring (`steambridge_dispatch.rs`)
**Analog:** same file, lines 60-130. `bridge_ctx` fills ports with no I/O and `shutdown: global().clone()`; `ShellBridgeEngine` calls `gamelib_engine::dispatch_sync(op, &[args], engine)`. Add the helper ctx constructor next to `redist_ctx`; no I/O at boot.

### Registry (one helper per appId, no lock)
No Rust analog. Use `Mutex<HashMap<AppId, Entry>>` with the lock held only for map operations, never across the readiness wait (RESEARCH line 295). The TS oracle is `helperRegistry.ts:103-125` and `helperSpawn.ts:72-113`. Add a two-concurrent-games replay case. An entry whose InitFlat failed is stopped and respawned.

### `isBridgeHosting` re-point
Add a `steambridge_helper_hosting` op (sync, no Registrant needed beyond dispatch). The TS shim stays a one-call `rustInvoke` in a file tagged 98/99 (`quitHandler.ts:195-260` caller, `services/types.ts`, `sidecar/bootstrap.ts`). Follow the existing `RUST_STEAMBRIDGE_*` constant plus zod tuple plus `pnpm gen:ipc-contract` flow.

### Oracle recorder and tracer rigs (`helperRig.ts`)
**Analog:** `src/backend/testUtils/steamBridgeOracle/harness.ts` (`withSteamBridgeOracleProfile` at 334, `recordStep` at 603, `GATE_TAGS` at 105-113, `PINNED_NOW_MS` at 79, `GOLDEN_ROOT` at 89). Case shape: `{family, case, tag, platform, seed, steps:[{op, input, result, rust, emits, bus, opens, spawns, files, atMs}]}`.
- Run on `createFakeHomeProfile()`, `TZ=UTC`, pinned `Date`, with `requestRustInvoke` scripted per case (an unscripted channel rejects by name).
- `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` writes; the default compares. Write mode lives in TS only.
- Extend `GATE_TAGS` with the 96 tags (`helper-steam-wait`, plus the others per RESEARCH 286) and mirror each in Rust `TAG_FLOOR`.
- Each family gets `golden/<family>/MANIFEST.json {count, floor}` and an optional `deltas.json`.
- The install and maintenance rigs were deleted with their flows (95.3), so the new rigs are written fresh. Copy the shape of `harness.ts` and git-history rigs, not an importable file.
- Record before deleting (95.3 Pitfall 1). Pure vectors (line parsing, `classifyInitFlatError`, protocol frames) are recorded from the real TS functions.

### Golden replay tests (Rust)
**Analog:** `tests/gate_tags.rs:25-60` and `tests/golden_install_flow.rs` with `tests/common` (`load_family_in`, `GOLDEN_ROOT`).
```rust
const FAMILIES: [&str; 13] = [ "bottle_remove", ... "walk" ];   // append helper_ready, other_session (count 13 -> 15)
const TAG_FLOOR: [(&str, usize); 5] = [ ("verify-clean-repaired", 2), ... ];
```
Raising a floor is deliberate; include the planted-failure guard (82 D-05).

### Shutdown test (`tests/shutdown_helper.rs`)
**Analog:** `tests/shutdown_install.rs`. `#![cfg(unix)]`, its own test binary, one test only (the global token cannot be reset), `use gamelib_core::shutdown::{global, ExitBudget}`, drive via `ops::dispatch` over a ctx whose shutdown is `global()`, cancel, drain with the budget's drain share, then prove the drain returned in bound, the helper child was reaped and nothing is held.

## Shared Patterns

- **Spawn and exit rules (gamelib-conventions, Rust):** `gamelib-proc` `SpawnClass::Helper` for the helper; a `global()` Registrant for each task; exit work inside `ExitBudget::DEFAULT` (5 s); bounded boot work; no hand-rolled kill. The helper cannot be `Game` class.
- **Fake HOME:** any test that spawns a child uses `createFakeHomeProfile()` (TS) or the temp-home equivalent in `tests/common`; never a literal `env`.
- **Secrets:** the per-spawn `GAMELIB_BRIDGE_SECRET` (env only, 64 hex) comes from the OS RNG, is never logged, and keeps the same env name (`helperSpawn.ts:151-163`).
- **Error words:** fixed words (`<op>:bad-args`, `:panic`, `:not-ready`, `steambridge:shutting-down`), never paths.
- **Byte-exact constants:** LISTEN/READY line formats match `bridge_helper.c:460-466, 3401-3426, 655-672`; port wait 6x250 ms, probe 250 ms, WHOAMI 1,500 ms, READY 20,000 ms, Steam wait 60,000 ms with a 3,000 ms respawn, frame cap 65,536. Record these as vectors from TS `helperProcess.ts:88-153` and `protocol.ts:50-230`.

## No Analog Found

| File | Reason |
|---|---|
| `helper/ready.rs` state machine (Steam wait, 480 fallback, identity reuse) | No Rust readiness machine exists; port from TS `helperProcess.ts` using the scripted-clock plus scripted-socket pattern. A loopback TCP fake works in Rust. |
| helper registry | No Rust per-key live-process registry; closest is the `launch_state` deadline map in `gamelib-engine`. |

## Top analogs for 96.1 to 96.4 (reuse hints, not mapped in depth)

- **96.1 bottle lifecycle:** `golden/bottle_remove` family (`MANIFEST.json {26,26}`), the engine shared removal core, `originals.rs` `write_file_atomically` and `parent_is_within_bottle`, `ShellBridgeEngine` reaching `engine_bottle_kill_wineserver` and `engine_bottle_reap_survivors`.
- **96.2 launch session:** `gamelib-engine` `launch/deadline.rs` (tokio task plus Registrant, cancel reasons, `stand_down_without_monitor`), `launch/watch.rs` plus `process_listing` and `derive_game_process_prefixes` (monitor), `launch_flight_wait` long-poll for `steambridge_session_wait`.
- **96.3 bottled-steam fallback:** `gamelib-steamlaunch` `route.rs` arms (`Route::Bottle`, `LaunchRoute::BottledSteam`), `steamlaunch_dispatch.rs:148` `NoLiveBottleMonitors` placeholder.
- **96.4 cutover and live gate:** 95.3 port-complete lists (`engineWinePortComplete.test.ts`, `*ShimSchedule.test.ts`, `sharedBridgeBottleRetired.test.ts`), the `gate_tags.rs` floors, and `wine_command.rs` (`prepare_wine_command`) for the game wine launch.

## Metadata

**Analog search scope:** `src-tauri/crates/{gamelib-steambridge,gamelib-engine,gamelib-proc}`, `src-tauri/src/steambridge_dispatch.rs`, `src/backend/testUtils/steamBridgeOracle`, `src/backend/storeManagers/steam/bridge`.
**Pattern extraction date:** 2026-12-10
