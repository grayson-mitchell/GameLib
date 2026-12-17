# Phase 98: Shell cutover (sub-phase 98 only) - Pattern Map

**Mapped:** 2026-12-17
**Scope:** ROADMAP "Phase 98": pass-throughs, store embed, files, connectivity, dialogs service, game info,
game-ops channels, presence-hook retirement, dead-channel deletion, schedule-row re-dating.
Settings (98.1), Play (98.2), bridge (98.3), links/quit/boot (98.4) are excluded.
**Analogs found:** all file groups; 2 partial (see "No exact analog").

## File Classification

New file names are suggestions (layout is Claude's discretion; RESEARCH suggests `*_native.rs` + crate `gamelib-app`).

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src/common/types/ipc/nativeChannels.json` (modify) | config | request-response | its own `getHeroicVersion` / `openExternalUrl` entries | exact |
| `src-tauri/src/native_router.rs` (modify: register, extend `NativeHost`) | route | request-response | itself, lines 282-322, 600-699 | exact |
| `src-tauri/src/ipc_contract.rs` | generated | - | never hand-edit; `pnpm gen:ipc-contract` | exact |
| new `store_embed_native.rs` (10 channels) | controller | request-response | `nile_native.rs` + existing `rpc_store_embed_*` bodies | role-match |
| new clipboard / open-URL / app-services handlers | controller | request-response | `native_handlers.rs`; bodies in `clipboard.rs`, `dialogs.rs`, `wake_lock.rs`, `app_lifecycle.rs` | exact |
| new files handlers + path guard (5 channels) | controller + utility | file-I/O | `shell_open.rs:63-101` | role-match |
| new `connectivity_native.rs` + monitor state machine | service | event-driven | TS `src/backend/online_monitor.ts` (behaviour); `signin_dispatch.rs:662-751,845-860` (owner shape) | partial |
| dialogs service (Rust `showDialog` emitter, callable message box) | service | event-driven | `shortcuts_dispatch.rs:151-201`; `dialogs.rs:266-351` | role-match |
| game info / overrides / compat marks handlers | controller | CRUD | `info_dispatch.rs:429-517` | exact |
| game-ops handlers (per runner) | controller | request-response | `native_handlers.rs:112-260` (runner fan-out); `gog_native.rs`, `legendary_native.rs` | exact |
| `src-tauri/crates/gamelib-*/tests/golden_*.rs` + fixtures | test | batch | `crates/gamelib-engine/tests/golden_game_settings.rs` | exact |
| `src/backend/testUtils/<x>Oracle/` recording tests | test | file-I/O | `src/backend/testUtils/steamLibOracle/harness.ts` | exact |
| `src/backend/__tests__/*ShimSchedule.test.ts` (re-date rows) | test/config | transform | `infoShimSchedule.test.ts:165-191` | exact |
| `src/backend/sidecar/*FlowRegistration.ts` (delete handlers) + tests | route | request-response | prior deletions, e.g. `enrichmentFlows.test.ts:425-441` | exact |
| `src-tauri/src/launch_dispatch.rs`, `crates/gamelib-launch/src/hooks.rs`, `src/backend/gogrust/presenceShims.ts` (delete presence hooks) | middleware | event-driven | deletion of both sides; `launch_dispatch.rs:126-129,404-420`, `hooks.rs:181-190` | exact |
| `src-tauri/src/main.rs:247` `LONG_RUNNING_CHANNELS` (drop entries that go native) | config | - | paired with `src/backend/__tests__/longRunningChannels.test.ts` (set equality) | exact |
| `.github/workflows/rust-test.yml:149` (only if a new crate) | config | - | the explicit `-p` list on that line | exact |

## Pattern Assignments

### 1. Channel registration (every ported channel)

**Manifest entry** - `src/common/types/ipc/nativeChannels.json:298-305`:
```json
"getHeroicVersion": {
  "kind": "invoke",
  "slice": "app-shell",
  "args": [],
  "returns": "string",
  "valid": [[]],
  "invalid": [["extra"], [null], [1, 2]]
},
```
Every channel needs at least one `invalid` vector (`native_manifest_every_channel_has_an_invalid_vector`,
`native_router.rs:1461`). Sends add `"kind": "send"` with typed `args` (see `openExternalUrl`, line 336).

**Router insert** - `native_router.rs:606-623`:
```rust
let mut invoke: HashMap<&'static str, InvokeHandler> = HashMap::new();
invoke.insert("getHeroicVersion", native_handlers::get_heroic_version);
let mut send: HashMap<&'static str, SendRoute> = HashMap::new();
send.insert(
    "openExternalUrl",
    SendRoute { slice: APP_SHELL_SLICE, validate: native_handlers::parse_open_external_url },
);
```
A send in a new slice also needs the slice added to the queue-spawn list (`native_router.rs:~1135-1157`) and an arm in
`run_send_job` (`:535`). `storeEmbedSetBounds` is the one send in the pass-through set.

**Per-slice manifest test** - copy `native_router.rs:1939-1987` (nile: slice membership equals a const list, every
invalid vector rejected, valid vectors reach `:not-ready`).

Then: `pnpm gen:ipc-contract`, `pnpm check:ipc-contract`.

### 2. Handler shape: validate first, then context, then op

**Analog:** `src-tauri/src/info_dispatch.rs:433-447,463-471`
```rust
pub(crate) async fn run_info_op(
    info: Arc<InfoCtx>, op: &'static str, args: Vec<Value>, failed: &'static str,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(gamelib_info::dispatch(op, &args, &info))
    })
    .await
    .map_err(|_| failed.to_string())?
}

pub(crate) fn remove_recent(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let app_name = parse_remove_recent(&args)
            .map_err(remove_recent_rejected)?
            .to_string();
        let info = info_ctx().ok_or_else(|| "removeRecent: not ready".to_string())?;
        run_remove_recent(Arc::clone(info), app_name).await
    })
}
```
- `spawn_blocking` for ordinary blocking work; `native_router::on_plain_thread` (`:137`) for crate ports that build
  their own runtime (steamlaunch, steampoll, steamlib ops). See doc at `native_router.rs:120-136`.
- Errors are fixed literals or `invalid_args(channel, &[path], &[code])`; renderer values are never echoed.
- Unit tests to copy: `info_dispatch.rs:1395-1427` (bounds table, never-echo), `:1489-1505` (validate before not-ready).

### 3. Per-runner game-ops channels (`getExtraInfo`, `getInstallInfo`, `isNative`, `repair`, ...)

**Analog:** `src-tauri/src/native_handlers.rs:101-149` (runner enum validation) and `:219-251` (crate dispatch per runner)
```rust
let Some(runner) = SAVE_PATH_RUNNERS.iter().copied().find(|known| known == runner) else {
    return Err(invalid_args(channel, &["1"], &["invalid_value"]));
};
...
let ctx = gog_dispatch::gog_ctx()
    .cloned()
    .ok_or_else(|| [op, ":not-ready"].concat())?;
gamelib_gog::dispatch(op, &[call, runner_host()], &ctx).await
```
Legendary ops that change the library wait for mirror frames before replying (`:228-237`); keep that while TS mirrors
still live (they do until 98.5). Body is generic over injected stubs for testing (`default_save_path_over`, `:258`).

### 4. Pass-throughs that need the `AppHandle` (store embed, clipboard, dialogs, notify, relaunch)

`NativeCtx` has no `AppHandle`. It reaches the app only through the `NativeHost` trait (`native_router.rs:284-293`,
real impl `AppNativeHost(AppHandle)` at `:296-322`, currently just `open_url` / `reveal_path`). New app-touching
handlers extend this trait (or add a sibling seam) so router tests keep running with a recording fake.

The work already exists as `rpc_*(args, app)` functions; call them, do not re-implement:
- `store_embed/open.rs:339` and siblings (`controls.rs:312`, `layout.rs:192`); dispatch list at `rust_dispatch.rs:236-245`
- `clipboard.rs:31,49` (`read_text` must not run on the main thread: comment at `:44-48`)
- `dialogs.rs:266` `rpc_dialog_message`, `:169` open, `:357` save
- `wake_lock.rs:202,248` `wake_lock_start` / `wake_lock_stop` (already `AppHandle`-free)
- `app_lifecycle.rs:44` `rpc_app_relaunch`

**Renderer-facing reply shape to preserve** - the TS wrapper adds it, so it moves to Rust.
`src/backend/sidecar/storeEmbedFlowRegistration.ts:392-427`:
- open/hide/show/close: `{ status: 'ok' }` or `{ status: 'error', error }`, never a rejection
- back/forward/reload/navigate: `{ status: 'ok', navState }` or `{ status: 'error', error }`
- takeNavEvents: a bare array; on failure log, then `[]` (`:476-486`)
- setBounds: all four of x/y/w/h finite or refuse; never substitute a value (`:248-257`)

Note the wire shape into Rust also changes: TS packs `{url, x, y, w, h, storeKey, homeUrl}` from the renderer's
positional `[url, bounds, storeKey, homeUrl]` (`:273-283`).

### 5. File channels and path guard

**Analog:** `src-tauri/src/shell_open.rs:63-101`
```rust
pub(crate) fn open_path_policy_check(raw: &str) -> Result<std::path::PathBuf, String> {
    let p = shape_check(raw)?;
    let canonical = std::fs::canonicalize(p).map_err(|_| { ...; "open_path: not found".to_string() })?;
    if !canonical.is_dir() { return Err("open_path: not a directory".to_string()); }
    if is_launchable_bundle(&canonical) { return Err("open_path: launchable bundle not allowed".to_string()); }
    Ok(p.to_path_buf())
}
```
`reveal_path_policy_check` (`:81`) and `reveal_item` (`:93`) serve `showItemInFolder`. Behaviour source for the
renderer-side guard: `rendererPathGuard.ts`, `openPolicy.ts`, `knownFolders.ts` (record goldens first).
Known-folder resolution in Rust already has a model at `native_handlers.rs:154-217`. The OS opener may block: run it on
a short-lived thread as `native_router.rs:306-320` does.

### 6. Dialogs service (Rust-side `showDialog`)

**Analog:** `src-tauri/src/shortcuts_dispatch.rs:156-163,180-194`
```rust
pub(crate) fn dialog_frame(title: &str, body: &str, kind: &str) -> Vec<Value> {
    vec![
        Value::String(title.to_string()),
        Value::String(body.to_string()),
        Value::String(kind.to_string()),
        Value::Null,
    ]
}
// ...
dialog: Box::new(move |title, body, kind| {
    emitter.emit("showDialog", dialog_frame(title, body, kind));
}),
```
Sinks are boxed functions with a `#[cfg(test)] with_sinks` constructor (`:198`). Other existing emitters to consolidate
against: `engine_dispatch.rs:166`, `downloads_host.rs:804`, `steamsvc_dispatch.rs:125`. Strings come from
`gamelib-i18n` `Catalog::t`. `dialogDisplayed` itself is listed under Lifecycle in RESEARCH; check which sub-phase owns it.

### 7. Game info, overrides, compatibility marks

- Read/write over `gamelib-info`: handler pattern 2 (`info_dispatch.rs:503-517` is the sibling read,
  `getGameMetadataOverride`, already native).
- A write that pushes to the renderer uses a sink and asserts bytes + emit:
  `info_dispatch.rs:1430-1453` (golden bytes, one `recentGamesChanged` push, tray updated). Copy for
  `setGameMetadataOverride` (`metadataChanged`) and `setRunsForMe` (`runsForMeChanged`).
- `getCrossoverIndex` is a TS resolver only because TS gathers the games (`infoShimSchedule.test.ts:165-179`); the port
  gathers them from Rust library state and calls the existing `RUST_INFO_CROSSOVER_RATING_MAP` op in-process. It is in
  `LONG_RUNNING_CHANNELS`.

### 8. Connectivity monitor

**Behaviour source:** `src/backend/online_monitor.ts:94-130` and on (`ConnectivityPush {status, retryIn, epoch, seq}`,
one probe round in flight, skipped ticks while a watch check runs, unknown = `check-online`).
```ts
const publish = () => {
  seq += 1
  deps.push('connectivity-changed', { status, retryIn, epoch, seq })
}
```
**Rust shape:** pure state machine with injected clock/probe; an owner holding a
`gamelib_core::shutdown::global()` Registrant (`Shutdown::register`, `gamelib-core/src/shutdown.rs:75`), modelled on the
sign-in owner (`signin_dispatch.rs:662-751`).

**Consumer that must be re-pointed in the same plan:** the sign-in owner is fed by sniffing the sidecar frame at
`src-tauri/src/sidecar.rs:537-545`:
```rust
if channel == "connectivity-changed" {
    if let Some(status) = args.first()...as_str() {
        crate::signin_dispatch::observe_connectivity(status);
    }
}
```
Once TS stops pushing, the Rust monitor calls `observe_connectivity` directly. TS readers of `isOnline` /
`runOnceWhenOnline` still exist while the sidecar runs; "Rust never calls TS", so the plan must census them first.

### 9. Golden recording (TS) and replay (Rust)

**Recorder:** `src/backend/testUtils/steamLibOracle/harness.ts:1-28` header is the contract: real TS on
`createFakeHomeProfile()`, `TZ=UTC`, pinned `Date`, write mode behind a `GAMELIB_WRITE_*_GOLDEN=1` env var, compare mode
by default, `golden/<slice>/{<case>.json, MANIFEST.json, deltas.json}`.

**Replay:** `src-tauri/crates/gamelib-engine/tests/golden_game_settings.rs:19-99`
```rust
#![cfg(unix)]
mod common;
const CASE_FLOOR: usize = 28;   // floor lives in code, so editing the JSON cannot lower it

#[test]
fn the_manifest_holds_the_floor_and_one_file_per_case() {
    let manifest = read_json(&golden_dir().join("MANIFEST.json"));
    check_manifest(cases().len(), &manifest, CASE_FLOOR).unwrap();
}
#[test]
fn an_empty_case_list_fails_the_manifest_guard() { ... }
```
A deliberate Rust difference is named in `deltas.json`; a delta that no longer differs fails, as does a difference with
no delta (header, `:10-15`).

### 10. Deleting the TS side

- Delete the handler and its zod entry. `src/backend/sidecar/__tests__/nativeChannelOwnership.test.ts:6-18` enforces one
  owner: a manifest channel that is still registered or still in `channelSchemas` / `collidingPushSchemas` fails, so
  manifest add and TS delete land in the same plan.
- Replace the behaviour test with a one-line absence test plus a comment naming where parity is now pinned,
  `enrichmentFlows.test.ts:425-432`:
```ts
it('Phase 88 (D-19) getKnownFixes is a native `knownfix` channel: the sidecar no longer registers it', () => {
  boot()
  expect(handlerRegistry.has('getKnownFixes')).toBe(false)
})
```
- **Dead channels** (`getWebviewPreloadPath`, `setTitleBarOverlay`, `devSweepEpicCookieDomain`, `getCometVersion`,
  `getShellPath`): no manifest entry. Delete handler, schema, preload export, renderer call, IPC type, then regenerate.
  Re-grep callers first (97 D-03).
- **Presence hooks:** delete `HOOK_OP_SET_PRESENCE` / `HOOK_OP_CLEAR_PRESENCE` (`launch_dispatch.rs:127,129`), the two
  trait methods (`hooks.rs:181,190`) with their recording-fake arms and tests (`launch_dispatch.rs:3224-3263`), and the
  TS arms plus `src/backend/gogrust/presenceShims.ts` with its test. `discordPresenceAbsent.test.ts` and
  `gogPortComplete.test.ts` mention presence; check both.

### 11. Schedule rows

**Row shape** - `infoShimSchedule.test.ts:184-191`:
```ts
{
  name: 'clearWikiGameInfoCache',
  file: 'src/backend/info/wiki.ts',
  shape: 'shim',
  channel: 'RUST_INFO_WIKI_CACHE_CLEAR',
  callers: WIKI_CALLERS,
  deletedBy: 98
}
```
`clearCache` moves in 98.2, so this row re-dates to `98.2`; `getCrossoverIndex` (`:171-179`) is deleted in 98.
Sub-phase values are legal because `withDeclaredSubphases` reads `### Phase N.M:` headings from ROADMAP
(`src/backend/testUtils/roadmapPhases.ts:28-37`; 98.1-98.5 are declared). `engineWine` and `steamLib` schedule tests
keep their own local copies of that reader (`roadmapPhases.ts:6-7`).

Files containing `deletedBy: 98` rows or checks to census: in `src/backend/__tests__/`:
`engineWineShimSchedule`, `gogShimSchedule`, `humbleShortcutsShimSchedule`, `infoShimSchedule`, `legendaryShimSchedule`,
`nileShimSchedule`, `sideloadShimSchedule`, `steamLaunchShimSchedule`, `steamLibShimSchedule`,
`steamServicesShimSchedule`, `launchPortComplete`, `steamLibPortComplete` (all `.test.ts`). Source comments in
`storeManagers/*/router/*.ts`, `login/loginWindowSeam.ts`, `storeManagers/bestEffortKill.ts` also name 98.

## Shared Patterns

### Once-per-boot native-path log line (D-53)
**Source:** `src-tauri/src/nile_native.rs:35,42,62-80`. Each newly native channel logs
`"<channel> answered on the native path"` once, on the first successful answer, via an `AtomicBool`. Channel name only.

### Error handling
**Source:** `native_router.rs:1260` `invalid_args`; `nile_native.rs:168-180` `failure_word`.
Bad args: the invalid-args marker (the renderer classifies it). Not installed: `<op>:not-ready`. Failures: fixed word;
no paths, URLs, titles or renderer strings in logs or errors.

### Argument validation
**Source:** `gog_native::check_text` (used at `native_handlers.rs:131`, `nile_native.rs:155`). Length bounds are in
UTF-16 units to match the zod schema being retired.

### Count floors
**Source:** `infoShimSchedule.test.ts:40-50`, `nativeChannelOwnership.test.ts:44-90`. File-walk floors are lowered only
by (at most) the number of files a plan deletes, with a dated comment naming the plan and the measured count.

### Exit and spawn discipline
`Skill("gamelib-conventions")`; `gamelib_core::shutdown::global()` Registrant for in-flight work, `gamelib-proc` for
child processes. A native send slice gets this from `spawn_slice_worker_with` (`native_router.rs:383`); a timer
(connectivity) must take it explicitly.

## No exact analog

| File / concern | Role | Data Flow | Note |
|---|---|---|---|
| Connectivity monitor | service | event-driven | No existing Rust timer + HTTP-probe state machine found in the shell. Use the TS as spec (goldens with a fake clock) and the sign-in owner for lifecycle shape. |
| Native invoke handlers needing `AppHandle` with renderer reply coercion | controller | request-response | Existing native handlers reach the app only via `NativeHost`'s two methods. The `rpc_*` bodies exist, the seam must be extended (section 4). |

## Metadata

**Search scope:** `src-tauri/src/`, `src-tauri/crates/`, `src/backend/{__tests__,testUtils,sidecar}/`,
`src/common/types/ipc/`, `.github/workflows/rust-test.yml`
**Primary analogs:** `native_router.rs`, `info_dispatch.rs`, `native_handlers.rs`, `nile_native.rs`,
`golden_game_settings.rs`
