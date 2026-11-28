# Phase 91: Epic (legendary) runner - Pattern Map

**Mapped:** 2026-11-29
**Files analyzed:** 34 new or modified file groups
**Analogs found:** 33 / 34 (all paths verified `git ls-files` tracked; no `.gsd/capabilities` mirror paths used)

Scope note: 91 is orchestration plus parsers plus a seam. Nearly every mechanism already exists (88.x runner, hooks, builders, status check; 94 Humble crate and shell dispatch; 90/94 shim schedules; 94 fixture redaction). Excerpts below are copy targets. Line numbers are as read on 2026-11-29.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src-tauri/crates/gamelib-legendary/Cargo.toml` | config | n/a | `src-tauri/crates/gamelib-launch/Cargo.toml` | exact |
| `.../gamelib-legendary/src/lib.rs` (`dispatch`, `OPS`, `CLI_ONLY_OPS`, `catch_unwind`) | service | request-response | `src-tauri/crates/gamelib-humble/src/lib.rs` | exact |
| `.../src/ctx.rs` (`LegendaryCtx`: paths, StoreHost, Http, emitter, login seam, Log, Ui) | config/ctx | request-response | `src-tauri/crates/gamelib-humble/src/ctx.rs`; `gamelib-launch/src/ctx.rs` | exact |
| `.../src/command.rs` (argv builder, port of `commandToArgsArray`) | utility | transform | `gamelib-launch/src/runner/call_runner.rs` (`RunnerCallArgs`) + TS `library.ts` `commandToArgsArray` (source, not analog) | role-match |
| `.../src/parse/*.rs` (progress, download_size, info, status, markers, eos_info, errors) | utility | transform / streaming | `gamelib-launch/src/runner/stream.rs` (`OutputSink`) + `gamelib-launch/src/prepare/epic.rs` (pure decision + cases) | role-match |
| `.../src/library/*.rs`, `stores.rs` (five store rows, `legendary-runtime`) | service/model | CRUD | `gamelib-humble/src/stores.rs` | exact |
| `.../src/auth.rs` (sign-in, sign-out sequence, `LoginWindowSeam` trait) | service | request-response | TS `user.ts` (source); Rust seam shape: `gamelib-humble/src/ctx.rs` `HumbleUi`/`HumbleLog` traits | role-match |
| `.../src/games.rs` (install/update/repair/move/import/uninstall) | service | streaming + CRUD | `gamelib-launch/src/runner/call_runner.rs` `call_runner` + `OutputSink` | role-match |
| `.../src/eos.rs` | service | request-response | `gamelib-launch/src/runner/call_runner.rs` (output-triggered abort via `run_abort`) | role-match |
| `.../src/launch.rs` (`impl ManagerHooks for Legendary`) | service | request-response | `src-tauri/src/launch_dispatch.rs` `SidecarManagerHooks` + `gamelib-launch/src/hooks.rs` | exact |
| `.../src/watcher.rs` (installed.json poll + Registrant) | service | event-driven | `gamelib-steampoll` (poll precedent) + `gamelib_core::shutdown::global()` | role-match |
| `.../src/save_path.rs` | utility | file-I/O | TS `save_sync.ts` (source); store I/O via `gamelib-humble/src/stores.rs` | partial |
| `gamelib-legendary-cli/` (optional) | config/bin | request-response | `src-tauri/crates/gamelib-launch-cli/` | exact |
| `.../tests/golden_*.rs` (progress, games, library, logout, eos, launch) | test | batch replay | `gamelib-launch/tests/golden_runner.rs`, `golden_redaction.rs` | exact |
| `.../tests/fixtures/transcripts/**` + `MANIFEST.json` + `deltas.json` | test fixture | file-I/O | `gamelib-launch/tests/fixtures/golden/runner/{MANIFEST,cases,deltas}.json` | exact |
| `src-tauri/src/legendary_dispatch.rs` (rpc handlers, `LoginWindowSeam` impl) | controller | request-response | `src-tauri/src/humble_dispatch.rs` | exact |
| `src-tauri/src/launch_dispatch.rs` (modify: per-runner hook wrap) | controller | request-response | itself (`shell_hooks`, line 468) | exact |
| `src-tauri/src/native_router.rs` (modify: register Epic-only channels) | route | request-response | itself (humble registrations, line 576-581 and test at 1068) | exact |
| `.github/workflows/rust-test.yml` (modify `-p` list) | config | n/a | line 143 | exact |
| `src/backend/__tests__/cargoFeatures.test.ts` (modify lock names) | test | n/a | line 239 | exact |
| `src/backend/legendaryRust/*.ts` (facade over typed shims, OQ1 / D-12a) | service (shim) | request-response | `src/backend/launchrust/runner.ts` | exact |
| `src/backend/__tests__/legendaryShimSchedule.test.ts` | test | n/a | `humbleShortcutsShimSchedule.test.ts` (+ `engineWineShimSchedule.test.ts` rows) | exact |
| `src/backend/__tests__/storeMirrorSchedule.test.ts` (modify) | test | n/a | itself (`DELETED_IN_PHASE_88` shape) | exact |
| `src/backend/__tests__/engineWineShimSchedule.test.ts` (modify caller lists) | test | n/a | itself | exact |
| `src/backend/__tests__/legendaryPortComplete.test.ts` | test | n/a | `scannerPortComplete.test.ts`, `humblePortComplete.test.ts` | exact |
| `src/backend/__tests__/legendaryFixtureRedaction.test.ts` | test | file-I/O | `humbleFixtureRedaction.test.ts` | exact |
| `src/backend/testUtils/legendaryOracle/{harness,...}.ts` (TS golden recorder) | test util | batch | `testUtils/humbleOracle/harness.ts`, `engineWineOracle/{harness,spawnTrace}.ts` | exact |
| Capture tooling (scratch-config copier, redaction script) | utility | file-I/O | `testUtils/humbleOracle/literalScan.ts` + `fakeHomeProfile.ts` | role-match |
| `gamelib-launch/tests/windows_quoting.rs` + `golden/runner/cases.json` (add legendary rows) | test | batch | itself | exact |
| `gamelib-launch/src/prepare/epic.rs` + `golden/epic_status/deltas.json` (`major_outage`) | service/test | request-response | itself | exact |
| Shared move/download/wine-flags helpers in `gamelib-launch` | utility | file-I/O | `gamelib-launch/src/runner/wine_command.rs`, `gamelib-safety` | role-match |
| `91-HUMAN-UAT.md` | doc | n/a | prior `*-UAT.md` files in `.planning/phases/` (shape rule in CLAUDE.md Conventions row 5) | role-match |
| TS deletions (storeManagers/legendary, sidecar regs) | deletion | n/a | `scannerPortComplete.test.ts` DELETED list | exact |

## Pattern Assignments

### `gamelib-legendary/Cargo.toml` (config)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-launch/Cargo.toml` (87 lines)

Copy: `[package] edition 2021, rust-version 1.77.2, publish = false`, `[lib] path`, path deps with a comment each, the tokio feature set, `tokio-util = "0.7"`, `serde`, `serde_json`, `[features] testing`, `[dev-dependencies]` self-reference with `features = ["testing"]`, and:

```toml
[lints.clippy]
dbg_macro = "deny"
todo = "deny"
```

Dependencies for the new crate (never the reverse direction): `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-info`, `gamelib-safety`, `gamelib-i18n`, `gamelib-core`, `gamelib-log`. `regex = { version = "1", default-features = false, features = ["std","perf"] }` (already a direct dep of `gamelib-info`, `gamelib-humble`, `gamelib-shortcuts`). Dev: `gamelib-testutil`, `tempfile = "3"`. No `notify` (poll watcher).

CI wiring (same commit): add `-p gamelib-legendary` (and `-p gamelib-legendary-cli`) to the explicit list at `.github/workflows/rust-test.yml:143`, and append names to the lockfile list at `src/backend/__tests__/cargoFeatures.test.ts:239` (currently ends `... "gamelib-launch", "gamelib-launch-cli", "gamelib-log", ...`; the list is alphabetical).

---

### `gamelib-legendary/src/lib.rs` (dispatch, request-response)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-humble/src/lib.rs`

Excerpts to copy (README section 2 contract): `OPS` sorted const (line 34: `pub const OPS: &[&str] = &["humble_get_gifted_at", ...]`, test at line 271 asserts `OPS.windows(2).all(|w| w[0] < w[1])`), `TEST_OPS` kept out of release `OPS` (lines 39-44, test 276), `catch_unwind(AssertUnwindSafe(...))` per-poll wrapper (lines 27, 137-146), `dispatch_sync(op, args, ctx) -> Result<Value, String>` (line 222), and the `unknown op: <op>` answer for a name not in `OPS`. Ops for legendary: library refresh/read, info, status, version, install/update/repair/move/import/uninstall, auth login/logout, sync-saves, eos-overlay x8, cleanup, egl-sync, launch-hook. Serde arg structs use `#[serde(deny_unknown_fields, rename_all = "camelCase")]` (83 D-07).

---

### `gamelib-legendary/src/ctx.rs` (ctx, request-response)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-humble/src/ctx.rs` (lines 1-70 read)

Imports to copy:
```rust
use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_store::host::StoreHost;
```
Seams to copy: `Platform { Mac, Linux, Windows }` (crate never asks the OS), `NullEmitter` (lines 52-58), `HumbleLog { info, warn, error }` with the FIXED-TEXT rule (lines 60-67: no URL, token, path, title; the same rule applies, so rename to `LegendaryLog`), `HumbleUi` with `None` for headless (lines 69+). New for 91: `trait LoginWindowSeam { clear_storage, clear_cookies, cookies_for_domain, open, close }` defined here, implemented by the shell. Also hold `Arc<gamelib_launch::ctx::LaunchCtx>` (analog `gamelib-launch/src/ctx.rs:1-60`: "The crate reads no environment variable and no profile path of its own"; contexts are `Arc`s; hooks `Option<Arc<dyn ManagerHooks>>`). `LEGENDARY_CONFIG_PATH` is passed in by the shell (`join(appFolder, 'legendaryConfig', 'legendary')`, TS `constants.ts`), never read from the env.

---

### `gamelib-legendary/src/games.rs`, `eos.rs`, `auth.rs`, and every op that spawns legendary (streaming, request-response)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-launch/src/runner/call_runner.rs`

**Entry point** (lines 759-766):
```rust
pub async fn call_runner(
    ctx: &LaunchCtx,
    args: RunnerCallArgs,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> ExecResult {
```
"Never fails: a spawn failure, a signal and a non-zero exit are the result's `error`, a cancellation its `abort`."

**Args struct** (lines 122-157): `stream_id`, `command_parts: Vec<String>`, `runner: RunnerProps` (name `RunnerName::Legendary`, `bin`, `dir`, `log_prefix`), `env: EnvList` (order kept; set `LEGENDARY_CONFIG_PATH`), `log_message_prefix`, `log_targets`, `log_sanitizer`, `abort_id` (install: app name; login `'legendary-login'`; logout `'legendary-logout'`; refresh `'legendary-refresh'`; cleanup `'legandary-cleanup'` sic), `track_key`, `cwd`, `skip_error_handler`, `observe` (true for any call with an output handler: neither joins nor dedupes), `spawn_class` (`Helper` default; `Game` only for launch).

**Sink** (`runner/stream.rs:142-147`):
```rust
pub trait OutputSink: Send + Sync {
    fn chunk(&self, pipe: Pipe, text: &str);
    fn spawned(&self, _pid: u32) {}
}
```
`NullSink` (line 150) for callers that do not watch. Progress and size parsers are `OutputSink` impls holding the accumulate state (RESEARCH Pattern 1: first match per chunk, accumulate across chunks, emit when ETA, bytes, down, disk are all set, then reset). Observe BOTH pipes (legendary logs to stderr; Pitfall 1). For output-triggered abort (EOS size probe, EOS info) hold the abort token or call `run_abort(ctx, abort_id)` on first match; `abort_run` and `run_abort` are exported from `runner::call_runner` (see `golden_runner.rs` imports: `abort_run, call_runner, join_path, run_abort, EnvList, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg`).

**Credential redaction:** keep `auth --code` in the `runner/redact.rs` list; do not add a second redactor.

**Windows:** `powershell_command` (exported from `call_runner`) builds the Start-Process wrapper; add legendary rows to the quoting test (below), no special-casing.

**Destructive deletes (move/uninstall source):** `gamelib-safety` `safety_remove_tree`, require exit 0, refuse on Unknown (README 2b). Never `remove_dir_all`.

---

### `gamelib-legendary/src/launch.rs` (`impl ManagerHooks`, request-response)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-launch/src/hooks.rs` (trait, lines 134-194+) and `/Users/graysonmitchell/Projects/GameLib/src-tauri/src/launch_dispatch.rs` `SidecarManagerHooks` (lines 188-330).

Trait methods to implement for `RunnerName::Legendary` (signatures, hooks.rs 137-180):
```rust
fn game_title(&self, runner: RunnerName, app_name: &str) -> BoxFuture<Result<String, HookError>>;
fn force_uninstall(&self, runner: RunnerName, app_name: &str) -> BoxFuture<Result<(), HookError>>;
fn launch_facts(&self, _runner: RunnerName, _app_name: &str) -> BoxFuture<Result<LaunchFacts, HookError>>;
fn launch(&self, _runner: RunnerName, _app_name: &str, _args: LaunchHookArgs) -> BoxFuture<Result<LaunchHookReply, HookError>>;
fn sync_saves(&self, _runner: RunnerName, _app_name: &str, _args: SyncSavesArgs) -> BoxFuture<Result<(), HookError>>;
fn set_presence(...)/clear_presence(...)  // answer HookError("unavailable") for legendary (defaults already do)
```
Error rule: `HookError(&'static str)` is a fixed category word, never a title, path or error text (hooks.rs 29-31, T-88.2-14). Default bodies answer `Err(HookError("unavailable"))` (hooks.rs 157).

**Per-runner wrap** (91 adds, D-16): `launch_dispatch.rs:468-471`:
```rust
fn shell_hooks() -> Arc<dyn gamelib_launch::hooks::ManagerHooks> {
    Arc::new(SidecarManagerHooks::new(Arc::new(sidecar_invoke)))
}
```
becomes a wrapper that routes `RunnerName::Legendary` to the Rust impl and every other runner to `SidecarManagerHooks` unchanged (gog/nile/sideload keep the channel until 92). Keep `SidecarManagerHooks`'s test at `launch_dispatch.rs:2715-2753` style (construct over a fake `HookInvoke`).

**Launch argv/env:** compose existing builders (`builders::{env, wrappers, known_fix_env}`, `prepare::{launch, wine_begin, wine_finish}`); shlex through `builders::wrappers::{split, join}`, NOT the `shlex` crate (Cargo.toml Pitfall 12 comment). `legendarySetup` runs in a step between `prepare_wine_begin` and `prepare_wine_finish` (needs a store-setup callback slot in `gamelib-launch::prepare`).

---

### `gamelib-legendary/src/stores.rs` and `src/library/*.rs` (model, CRUD)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-humble/src/stores.rs`

Imports (lines 32-45):
```rust
use gamelib_store::engine::{OpenOutcome, ReadOnlyReason};
use gamelib_store::host::{Origin, Store};
use gamelib_store::json::{Json, Num, Obj};
use gamelib_store::ops::Op;
use gamelib_store::table::row_for_key;
use serde_json::Value;
```
Pattern: an enum naming each store as `stores.ts` does (`HumbleStore::ALL`, line 74), each row existing in `storeTable.json`; host `Json` is the source of truth, a write patches one field, unknown keys kept byte-for-byte; `StoreRead::Unreadable` is never read as empty or written over (FND-06, 85 D-05). For legendary: `legendary_store/config` (`expired`, `userInfo`), `store_cache/legendary_library`, `legendary_install_info`, `legendary_games_override` (7-day TTL, use `gamelib-info` `CacheView`), `legendary_gameinfo`. Caches follow the host cache rule (bytes copied aside, restart empty).

---

### `gamelib-legendary/src/parse/*.rs` (utility, transform)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-launch/src/prepare/epic.rs` for the shape of a pure decision beside its table-driven tests; transcript chunk shape from `golden/runner/cases.json`:

```json
{ "stream": "stderr", "text": "[cli] INFO: fetching\n" }
```
Parsers are pure `fn(&str)` / chunk functions over `{stream, text}`; fixtures are committed real captures with metadata (legendary version `0.21.0`, OS, `LANG`, `real` or `synthetic`). Verbatim patterns: RESEARCH "Parser surface" table P1-P12 (regexes `/ETA: (\d\d:\d\d:\d\d)/m`, `/Downloaded: (\S+.) MiB/m`, `/Download\t- (\S+.) MiB/m`, `/Disk\t- (\S+.) MiB/m`, `/Download size: ([\d.]+) MiB/`, markers `Stored credentials are no longer valid`, `HTTP request for login failed`, `Login failed, cannot continue`, `ERROR: Logging in `, `Overlay enabled`, `MemoryError:`). Exit 0 with `[cli] ERROR:` is normal; never trust the exit code alone. Ignore the `[Core] WARNING: Getting locale failed` line.

---

### `gamelib-launch/src/prepare/epic.rs` + `golden/epic_status/deltas.json` (folded `major_outage` todo)

**Analog:** itself. The recorded quirk is at `epic.rs:13-14` (doc) and `epic.rs:202`:
```rust
let offline = object.get("status").and_then(Value::as_str) == Some("major");
```
Tests at `epic.rs:317-326` pin "only the literal major" and iterate `["operational", "major_outage", "partial_outage", ""]`. The 91 change updates all three (code, doc paragraph, test) and adds ONE new key to `golden/epic_status/deltas.json` (existing keys: `epic-status-log-fixed-text`, `epic-status-unlisted-service-is-unknown`; prose style: states the TS behaviour, the Rust behaviour, and "The result, the notification and the request are the same as the golden" where true). Decide the rule against a recorded live `components.json`. The second folded todo already landed (RESEARCH C1).

---

### `gamelib-legendary/tests/golden_*.rs` and `tests/fixtures/` (test, batch replay)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-launch/tests/golden_runner.rs` (header lines 1-48) and `golden_redaction.rs` (lines 1-17, `check_floor` at 37).

Layout to copy (`golden/runner/`): `MANIFEST.json` = `{ "count": N, "floor": N }`; `cases.json` (array of `{id, note?, callSite, platform, calls:[{runner:{name,bin,dir}, commandParts, options:{abortId, observe}}], script:[{chunks:[{stream,text}], code}]}`); `deltas.json` (case id or rule name -> prose); `expected/<case-id>/{calls,events,logFrames,requests,result,spawns,stream,tree}.json`. Replay through a scripted spawn seam (`CaseRunner`, a `SpecRunner` impl delivering recorded chunks), imports as in `golden_runner.rs:48-60`:
```rust
use gamelib_core::process::{BoxFuture, ChunkSink, LineSink, Pipe, ProcSpec, SpecOutput, SpecRunner};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{abort_run, call_runner, join_path, run_abort, EnvList, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg};
```
Vacuous-pass guard (Phase 82 D-05): a count floor lives in the replay next to the compare ("editing the JSON alone cannot lower the bar"); manifest checked against the list and the floor. Existing synthetic case `runner-tracer-legendary-list` (cases.json:3) and the install-progress golden mislabel streams as stdout; new legendary rows must use stderr.

**Windows rows:** add legendary cases to `gamelib-launch/tests/windows_quoting.rs` (`#![cfg(windows)]`, `mod common; use common::{runtime, Rig};`, `const ECHO: &str = env!("CARGO_BIN_EXE_gamelib-launch-cmdline-echo");`, imports from `call_runner::{call_runner, powershell_command, RunnerCallArgs, RunnerHost, BATCH_REFUSAL}`) and to `golden/runner/cases.json`. Row ideas: `--base-path "C:\Games\Epic Games"` (space), `--wrapper` with quotes, `--` followed by a `-`-leading arg, a trailing-backslash path. They run only on `windows-latest`.

---

### `gamelib-legendary-cli/` (bin)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-launch-cli/` (`Cargo.toml`, `src/main.rs`, `tests/`). Headless path (README section 4). Optional; add `-p gamelib-legendary-cli` to CI if created. Test-isolated with a fake HOME (`gamelib-testutil` `FakeHome`).

---

### `src-tauri/src/legendary_dispatch.rs` (controller, request-response)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src-tauri/src/humble_dispatch.rs` (lines 1-110 read)

Copy: header (one `Arc<Ctx>` built in `run_setup` right after the store host opens; building spawns nothing; op before `install` answers `<op>:not-ready`; every op runs inside the crate's `guarded` wrapper, a Registrant raced against the token), `static CTX: OnceLock<Arc<Ctx>>` (line 40), `fn platform()` with `cfg!(target_os = ...)` (lines 48-56), `ShellLog` writing fixed text through `shell_log` with the `WARN:`/`FATAL:` prefixes (lines 62-90), `type NotifySink = Box<dyn Fn(&str,&str)+Send+Sync>` closures so tests record without an `AppHandle` (lines 95-96), and "nothing here formats an argument into a log line or an error" (T-28-04).

Registration: `/Users/graysonmitchell/Projects/GameLib/src-tauri/src/native_router.rs:576-581`:
```rust
invoke.insert("humbleGetGiftedAt", humble_dispatch::get_gifted_at);
invoke.insert("humbleGetOwnershipOverrides", humble_dispatch::get_ownership_overrides);
```
and the manifest test at `native_router.rs:1068-1083` (every channel of the slice registered, invoke-only, no send queue). Slice constant like `HUMBLE_SLICE` (line 382). Epic-only channels (D-12a): `login`, `logoutLegendary`, `isLoggedIn`, `getUserInfo`, `getEpicGamesStatus`, `getLegendaryVersion`, `egsSync`, `getGameOverride`, `getGameSdl` and the eight EOS channels. Delete the zod entries, regenerate the snapshot (`pnpm gen:ipc-contract`, `pnpm check:ipc-contract`).

`LoginWindowSeam` impl: in-process calls to `rpc_humble_login_clear_storage`, `rpc_humble_login_clear_cookies`, `rpc_humble_login_cookies_for_domain` (`pub(crate)` in `src-tauri/src/login_window/`); keep `EPIC_COOKIE_DOMAINS` (`macos_cookies.rs`) and the crate's host list in lockstep with a test that equates them.

---

### `src/backend/legendaryRust/*.ts` (facade over typed shims, D-12 / D-12a)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src/backend/launchrust/runner.ts` (lines 1-50 read)

Shape: imports from `common/types/sidecarTransport` (`RUST_LAUNCH_*` channel constants), `RustInvokeArgsOf` from `common/types/ipc/rustInvoke`, `RustInvokeDeps` from `backend/host/rustInvokeDeps`; each exported function body is ONE returned typed `requestRustInvoke(RUST_..., ...)` call whose arguments are built from the function's parameters (the 86 shape rule `checkShimShape`); "There is no TypeScript fallback (D-19): a rejected call fails the caller that asked." Doc block cites the schedule test that pins each shim and its deleting phase. For `legendary_install` / `legendary_update`: return `{status: 'done'|'error'|'abort', error?}`; re-emit each Rust progress frame into `appRuntime.events` as `progressUpdate-<appName>` so `installStallWatchdog` re-arms (Pitfall 4); abort id = app name. Observed streams: `runnerOutput` frames with `streamId` and `registerRunnerOutputListener` (runner.ts docs, lines 36-40).

---

### `src/backend/__tests__/legendaryShimSchedule.test.ts` (test)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src/backend/__tests__/humbleShortcutsShimSchedule.test.ts` (header 1-80 read). Row type `ShimRow` from `backend/testUtils/infoPortGate` (`shape: 'shim'|'resolver'|'twin'|'view'`, `inputs?`, `vectors?`; infoPortGate.ts:395-407). Imports to copy:
```ts
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { checkShimShape, findExportedValues, findImporters, findRustCalls, REPO_ROOT, walkStripped } from 'backend/testUtils/infoPortGate'
```
`ALLOWED_DELETED_BY` array (line ~77: `88, 89, 90, 90.1, 90.2, 91, 92, 93, 94, ...`), `BACKEND_FILES_FLOOR = 400`, planted fixtures keep each detector non-vacuous. Row literal from `engineWineShimSchedule.test.ts:1026-1033`:
```ts
{
  name: 'fetchRemoteKnownFixes',
  file: 'src/backend/launchrust/knownFixes.ts',
  shape: 'shim',
  channel: 'RUST_KNOWNFIX_FETCH_REMOTE',
  callers: KNOWN_FIX_SHIM_IMPORTERS,
  deletedBy: 93
},
```
Facade members and the Rust-pushed mirror (`shape: 'view'`, with `vectors:` test) get `deletedBy` 93 (download manager), 92.1 (generic dispatchers) or 98 (rest).

### `src/backend/__tests__/storeMirrorSchedule.test.ts` (modify) and `engineWineShimSchedule.test.ts` (modify)

**Analog:** themselves. Move the five 91 rows (lines 125-148 area: `legendaryConfigStore: 91`, `legendary_library: 91`, `legendary_install_info: 91`, `legendary_games_override: 91`, `legendary_gameinfo: 91`) into a `DELETED_IN_PHASE_91` set modelled on `DELETED_IN_PHASE_88` (lines 87-90: `new Set(['pci_ids_device','pci_ids_vendor'])` with a doc naming the plan that deleted each and moving its `storeTable.json` row to `EXTRA_ROWS`), in the same commit as each deletion and with the ownership doc row in `82-STATE-OWNERSHIP.md`. In `engineWineShimSchedule.test.ts` amend each caller list that names `storeManagers/legendary/games.ts` or `library.ts` (`COMPATIBILITY_LAYERS_IMPORTERS`, `ENGINE_TWIN_IMPORTERS`, `LAUNCH_UTILS_SHIM_IMPORTERS`, `KNOWN_FIX_SHIM_IMPORTERS`, `RUNNER_SHIM_IMPORTERS`) in the same commit as each file's deletion.

---

### `src/backend/__tests__/legendaryPortComplete.test.ts` (test)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src/backend/__tests__/scannerPortComplete.test.ts` (121 lines, read in full)

Copy structure: `DELETED` path list + `it.each(DELETED)('%s stays deleted', p => expect(existsSync(join(ROOT,p))).toBe(false))`; `FORBIDDEN` needle list searched in comment-stripped source (`stripComments`, or the shared `backend/testUtils/stripSourceComments`); a "keeps the exemption" test (here: `oauthLoginFlowRegistration.ts`, `oauthLoginCapture.ts`, `login/loginWindowSeam.ts`, `runnerLaunchArgv.ts` still exist); "keeps the permanent Rust regression fixtures" check; anti-vacuity `assertAtOrAboveFloor('... files', files.length, FLOOR)` and the empty-directory test that must throw. Extra assertion for D-12a: the facade module is the only TS that names the runner binary; shim rows exist with `deletedBy` set.

### `src/backend/__tests__/legendaryFixtureRedaction.test.ts` (test)

**Analog:** `/Users/graysonmitchell/Projects/GameLib/src/backend/__tests__/humbleFixtureRedaction.test.ts`

Copy: `FIXTURES_ROOT = join(__dirname,'..','..','..','src-tauri','crates','gamelib-legendary','tests','fixtures')`; `FILE_FLOOR` (raise only); `Rule { name, pattern, ok, judge? }`; the home-path rules (macOS `NOT_URL + /Users/ACCOUNT`, Linux `/home/`, Windows `C:\Users\`) with `SYNTHETIC_ACCOUNTS`; the `field(names)` JSON-key regex builder; email rule `ok: () => false`; `Bearer` rule; `findViolations` returns rule names only ("A failure names the file and the rule, never the value"); `walk`/`scanTree` returning `{files, offenders}`. Replace Humble rules with legendary ones: `user.json` fields (`account_id`, `displayName`, `access_token`, `refresh_token`, `device_id`... A1 says cover more than two keys), `LEGENDARY_CONFIG_PATH`-relative paths only. Literal scan at capture time through `/Users/graysonmitchell/Projects/GameLib/src/backend/testUtils/humbleOracle/literalScan.ts` (`LiteralToScan {label, value, match: 'token'|'substring'}`, `literalsFrom`, `scanForLiterals`; account and email handed in through env at capture time, a finding names the label never the value). Reuse it by import rather than copying if its location allows, or move it to `testUtils/` neutral home.

---

### `src/backend/testUtils/legendaryOracle/*` (TS golden recorder, D-13/D-18)

**Analogs:** `/Users/graysonmitchell/Projects/GameLib/src/backend/testUtils/humbleOracle/harness.ts` (header 1-60) and `engineWineOracle/{harness,recorder,spawnTrace}.ts`.

Pattern: oracle test drives the REAL TS legendary code on `createFakeHomeProfile()` and writes goldens only when `GAMELIB_WRITE_LEGENDARY_GOLDEN=1`; the default mode compares ("a hand edit therefore fails the compare run"); `recordDelta` writes `deltas.json`; no module mocks (jestMock ratchet in `meta/backendDiCeilings.cjs`); layout `golden/<slice>/<case>.json` + `MANIFEST.json {count, floor}` + `deltas.json`. `spawnTrace.ts` records each spawn as `{program, argv, envDiff, cwd, stdin, result}` against the fake-HOME base env, scripted output by program+argv match consumed once; an unscripted call fails by name. Fake HOME: `backend/testUtils/fakeHomeProfile.ts` `createFakeHomeProfile()` / `FAKE_HOME_ENV_KEYS` (eight variables); census floor: `backend/testUtils/censusFloor.ts` `assertAtOrAboveFloor(label, scanned, floor)` (throws unless scanned >= floor and floor is a positive integer). Launch oracle helpers for env/census live in `testUtils/launchOracle/{baseEnv,census,pairwise,probes}.ts`.

Real-capture arm (D-01/D-02/D-18): a named real-profile arm, scratch config copy in the scratchpad (0700, as `mkdtempSync` in `fakeHomeProfile.ts`), `LEGENDARY_CONFIG_PATH` pointing at it, `LANG` set and recorded.

---

### `91-HUMAN-UAT.md`

**Analog:** any prior `*-UAT.md` under `/Users/graysonmitchell/Projects/GameLib/.planning/phases/` (planner picks the newest, e.g. a Phase 88.3 or 90 UAT file; read it before writing). Rule from CLAUDE.md Conventions row 5: `### N.` heading at column 0, `expected:` inline, `result:` opening with a bare or bracketed status word, prose may follow, never precede. Written before coding (D-08). Offline step wording follows the offline-UAT memory (network off only for the action).

---

## Shared Patterns

### Spawn and shutdown contract (CLAUDE.md Conventions row 4)
**Source:** `gamelib-proc` (`SpawnClass::Helper` for runner commands, `SpawnClass::Game` for games and what must outlive GameLib), `gamelib_core::shutdown::global()` Registrant, `ExitBudget::DEFAULT` (5 s). Mechanism lives in `gamelib-launch` `call_runner`; 91 must hold a Registrant for installs and the watcher and bound boot work. **Apply to:** `games.rs`, `eos.rs`, `watcher.rs`, `launch.rs`, `legendary_dispatch.rs` `install`. Load `Skill("gamelib-conventions")` before planning. Never `PR_SET_PDEATHSIG`, never a hand-rolled kill.

### Fixed-text logging
**Source:** `gamelib-humble/src/ctx.rs:60-67` (`HumbleLog`), `humble_dispatch.rs:62-90` (`log_text`), and `prepare/epic.rs` header ("Prohibition 1: a log line is fixed text"). **Apply to:** every Rust log line in the crate and the dispatch file. No token, URL, title, path or error object.

### Per-runner trait routing during the 91-92 window
**Source:** `launch_dispatch.rs:468-471` `shell_hooks()`; `hooks.rs` default `unavailable` bodies. **Apply to:** `launch.rs`, `launch_dispatch.rs`.

### Golden shape with vacuous-pass guard
**Source:** `golden/runner/{MANIFEST,cases,deltas}.json` + `golden_runner.rs` floor; TS side `censusFloor.ts`. **Apply to:** every `golden_*.rs`, every TS `*Schedule`/`*PortComplete` test.

### Deletion gates in the same commit as the deletion
**Source:** `scannerPortComplete.test.ts`, `storeMirrorSchedule.test.ts` `DELETED_IN_PHASE_*`, `engineWineShimSchedule.test.ts` caller lists, `82-STATE-OWNERSHIP.md`. **Apply to:** the final deletion plans; every deleted caller file amends the lists that name it.

### Todo triage keys
**Source:** CLAUDE.md Conventions row 1 (`severity:`, `platform:`, `ready:` bare, lowercase, in that order; `pnpm planning-gates`). **Apply to:** each quirk filed under D-15/Pitfall 9 (save_path rewrite, uninstall ERROR not checked, `moveOnWindows` log and result, `getGameInfo` empty object, `removeInstalledGame` splice -1, `heroic.legendary.gl` hosts, the 16 000 char cap, etc).

### Verification command format
**Source:** CLAUDE.md Conventions row 6. Every `<verify>` block runs `npx prettier --check` scoped to the exact paths written; check `--file-info` first and omit with a stated reason if every path is ignored (Rust files and fixtures likely are).

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `gamelib-legendary/src/auth.rs` sign-out sequence (cookie census, post-clear verification, `classifyCookieRead` twin) | service | request-response | Only source is TS `user.ts`, `login/loginWindowSeam.ts` and the TS tests `epicCookieCensus.test.ts` (946 lines), `epicLogoutDomains.test.ts`, `expiryProbe.test.ts`, `user.test.ts`; the Rust side has the webview ops (`rpc_humble_login_*`) but no sequence. The Humble `HumbleUi` trait is only a shape analog. Port tests as Rust vectors; planner should pin the call sequence with a golden (C2: includes `startLegendaryCleanup`, `noteSignedOut`, the rethrow). |
| `.../src/watcher.rs` poll with 500 ms debounce | service | event-driven | `gamelib-steampoll` is the poll precedent but the planner must read it for the exact Registrant and shutdown-token loop; I did not extract an excerpt. TS source `sidecar/installedJsonWatcher.ts`. |
| `legendarySetup` store-setup callback slot in `gamelib-launch::prepare` | hook | request-response | No existing slot between `prepare_wine_begin` and `prepare_wine_finish`; new seam (RESEARCH Pattern 3). |

## Metadata

**Analog search scope:** `src-tauri/crates/{gamelib-launch,gamelib-launch-cli,gamelib-humble}`, `src-tauri/src/{launch_dispatch,humble_dispatch,native_router}.rs`, `src/backend/{launchrust,testUtils,__tests__,storeManagers/legendary,sidecar}`, `.github/workflows/rust-test.yml`
**Files scanned:** about 45 (read in part where large; no range read twice)
**Tracked-source check:** all named paths listed by `git ls-files` or grouped under tracked directories (checked: the four test files, `humbleOracle/*`, `launchOracle/*`, `launchrust/runner.ts`, `legendary/**`, `windows_quoting.rs`, `golden/runner/deltas.json`, `humble_dispatch.rs`). No `.gsd/capabilities` mirror paths are used.
**Pattern extraction date:** 2026-11-29
