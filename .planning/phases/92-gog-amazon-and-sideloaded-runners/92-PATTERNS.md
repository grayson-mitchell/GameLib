# Phase 92: GOG runner (and 92.1) - Pattern Map

**Mapped:** 2026-12-11
**Files analyzed:** 27 new/modified file groups (Phase 92 GOG; 92.1 pointers at the end)
**Analogs found:** 25 / 27

**Headline (supersedes RESEARCH Headline 1 and Open Question 1).** 92-RESEARCH.md (2026-12-03) says Phase 91 is unplanned and `gamelib-legendary` does not exist. That is stale. Phases 91, 91.1 and 91.2 have executed: `src-tauri/crates/gamelib-legendary`, `gamelib-legendary-cli`, `src-tauri/src/legendary_{dispatch,hooks,native}.rs`, `src/backend/legendaryrust/`, `src/backend/storeManagers/legendary/{router,mirror}`, `legendaryOracle`, `meta/captureLegendaryTranscripts.ts` and the `legendary*` gate tests are all in HEAD. Every analog below is a tracked file (`git ls-files --error-unmatch` checked; none is a gitignored mirror). Consequences for the planner:

- RESEARCH's "Wave 0 builds the shared pieces if 91 has not landed" is moot. Already shared and present: `gamelib_launch::builders::wine_flags` (`getWineFlags`, replayed against `golden/wine_flags`, 91.1-06), the composite hooks router (`RoutedHooks`, `legendary_hooks.rs`), the save-path and sync-saves flows (`gamelib-legendary/src/game/{save_path,sync_saves}.rs`), the oracle harness and redaction tooling, and the delete-gate shape.
- Still missing and owned by 92: `powershell_literal` is still private (`gamelib-launch/src/runner/call_runner.rs:330`, `fn powershell_literal`); make it `pub` (RESEARCH Headline 11 stands).
- `src/backend/save_sync.ts` still exists, but its legendary arm already calls `legendaryDefaultSavePath` from `./legendaryrust/saveShims` (line 12, 36-39). 92 ports the gog arm and deletes the file (or its remaining gog arm), and the `getDefaultSavePath` channel can go native only when 92.1 removes the nile/sideload `''` arms.
- RESEARCH Headlines 2-6 (surviving TS callers, cross-runner channels, 51 `deletedBy: 92` rows, store mirrors, sign-in probe) are still valid; legendary resolved them the same way (a thin TS router plus Rust shims). Copy 91.2's resolution, not 90's.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `src-tauri/crates/gamelib-gog/Cargo.toml` | config | n/a | `crates/gamelib-legendary/Cargo.toml` | exact |
| `gamelib-gog/src/lib.rs` (OPS, CLI_ONLY_OPS, RUNNER_HOST_OPS, `dispatch`, `route`, `guarded`, `dispatch_sync`) | service/router | request-response | `gamelib-legendary/src/lib.rs` | exact |
| `gamelib-gog/src/ctx.rs` (`GogCtx`, `GogPaths::derive`, `Platform`, library state, ports) | config/ctx | n/a | `gamelib-legendary/src/ctx.rs` | exact |
| `gamelib-gog/src/runner.rs` (`run_gogdl`, `GogRunner` seam, `CallRunnerSeam`) | service | streaming (process) | `gamelib-legendary/src/runner.rs` | exact |
| `gamelib-gog/src/command.rs` (argv builders per gogdl subcommand) | utility | transform | `gamelib-legendary/src/command.rs` | exact |
| `gamelib-gog/src/parse/*.rs` (progress, auth, import, info, save-sync, launch line) | utility | transform | `gamelib-legendary/src/parse/{progress,js,classify,output}.rs` | exact |
| `gamelib-gog/src/auth/{login,logout,probe,user_info,wipe}.rs` (credentials TTL cache, single-flight, cookie wipe via login window) | service | request-response | `gamelib-legendary/src/auth/*` | exact (plus single-flight, no analog) |
| `gamelib-gog/src/library.rs` (refresh single-flight, overlay, D-09 reconcile) | service | CRUD over store | `gamelib-legendary/src/library.rs` + `mirror.rs` | role-match |
| `gamelib-gog/src/stores.rs` (`gog_library`, `gog_api_info`, `gog_install_info`, `gog_achievements`, `gog_playtime_sync_queue`, `gog_store/*` over `CacheView`) | model/store | CRUD | `gamelib-legendary/src/stores.rs` | exact |
| `gamelib-gog/src/mirror.rs` (frame feed to TS read-only mirrors) | service | event-driven | `gamelib-legendary/src/mirror.rs` | exact |
| `gamelib-gog/src/game/{install,update,repair,move_install,import,uninstall,save_path,sync_saves}.rs` | service | request-response + streaming | `gamelib-legendary/src/game/*.rs` | exact |
| `gamelib-gog/src/progress_sink.rs` | utility | streaming | `gamelib-legendary/src/progress_sink.rs` | exact |
| `gamelib-gog/src/launch/{mod,hooks,steps,setup,failure}.rs` (`GogHooks`, comet Helper, REDmod, known-fix) | hook impl | request-response / streaming | `gamelib-legendary/src/launch/*` | role-match |
| `gamelib-gog/src/{setup,redist,elevation}.rs` (Windows setup, redist, UAC) | service | batch/process | `gamelib-launch/src/runner/call_runner.rs:270-337` + TS `windowsElevation.ts` | partial |
| `gamelib-gog/src/{presence,playtime,achievements}.rs` (keep-alive, queue drain) | service | event-driven (timer) | `gamelib-legendary/src/watch.rs` (bounded boot task, shutdown token) | partial |
| `src-tauri/crates/gamelib-gog-cli/` | utility | batch | `crates/gamelib-legendary-cli/src/main.rs` | exact |
| `gamelib-gog/src/bin/gogdl_stub.rs` + `testing.rs` (transcript-replaying stub, `harness` feature) | test util | replay | `gamelib-legendary/src/bin/legendary_stub.rs`, `src/testing.rs` | exact |
| `src-tauri/src/gog_dispatch.rs` (ctx install, boot task, `rpc_*`) | route | request-response | `src-tauri/src/legendary_dispatch.rs` | exact |
| `src-tauri/src/gog_native.rs` (GOG-only native channels) | route | request-response | `src-tauri/src/legendary_native.rs` | exact |
| `src-tauri/src/{rust_dispatch,native_router,launch_dispatch}.rs` (modified: `RustInvokeChannel::Gog*` arms, native router inserts, hooks composition) | route | request-response | the `Legendary*` arms in the same files; `legendary_hooks.rs` `RoutedHooks` | exact |
| `src/backend/storeManagers/gog/router/` + `src/backend/gogrust/{flows,auth,libraryShims,saveShims,cacheShims,progressFrames}.ts` (scheduled TS shims and thin router) | service (TS) | request-response | `src/backend/legendaryrust/*.ts`, `storeManagers/legendary/router/*` | exact |
| `src/backend/storeManagers/gog/mirror/` (read-only mirror of `gog_library` + installed) | store (TS) | event-driven | `storeManagers/legendary/mirror/{LegendaryLibraryMirror,oneWayFrames}.ts` | exact |
| `src/backend/testUtils/gogOracle/{harness,scriptedRunner}.ts` + `meta/captureGogTranscripts.ts`, `meta/gogRedact.ts` | test util | record | `testUtils/legendaryOracle/*`, `meta/captureLegendaryTranscripts.ts`, `meta/legendaryRedact.ts` | exact |
| `gamelib-gog/tests/golden_*.rs`, `fixtures/golden/<family>/`, `fixtures/transcripts/` | test | replay | `gamelib-legendary/tests/golden_*.rs` + fixtures | exact |
| `src/backend/__tests__/gog{ShimSchedule,PortComplete,FixtureRedaction,ChannelParity}.test.ts`; amend 5 schedule tests | test (gate) | scan | `legendary{ShimSchedule,PortComplete,FixtureRedaction,ChannelParity}.test.ts` | exact |
| `src/backend/__tests__/discordPresenceAbsent.test.ts` | test (gate) | scan | `legendaryPortComplete.test.ts` flag describe + self-tests | role-match |
| `.github/workflows/rust-test.yml` + `meta/__tests__/rustTestWorkflow.test.ts` | config/test | n/a | the `gamelib-legendary` additions (rust-test.yml:140,143; rustTestWorkflow.test.ts:228-229) | exact |
| `.planning/phases/92.1-.../92.1-HUMAN-UAT.md` | doc | n/a | earlier `*-HUMAN-UAT.md` + `Skill("gamelib-conventions")` UAT item shape | role-match |

## Pattern Assignments

### `gamelib-gog/Cargo.toml` (config)

**Analog:** `src-tauri/crates/gamelib-legendary/Cargo.toml` (whole file).

Copy the shape: `edition = "2021"`, `rust-version = "1.77.2"`, `publish = false`, `[lib] path = "src/lib.rs"`, the header comment (Tauri-free, no `keyring`, no `shlex` crate, no environment reads, one-way dependency rule proved with `cargo tree -i`), then:
```toml
gamelib-launch = { path = "../gamelib-launch" }
gamelib-proc = { path = "../gamelib-proc" }
gamelib-store = { path = "../gamelib-store" }
gamelib-core = { path = "../gamelib-core" }
gamelib-engine = { path = "../gamelib-engine" }
gamelib-info = { path = "../gamelib-info" }
gamelib-wine = { path = "../gamelib-wine" }
gamelib-knownfix = { path = "../gamelib-knownfix" }
gamelib-log = { path = "../gamelib-log" }
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "sync"] }
tokio-util = "0.7"
indexmap = "2"
regex = { version = "1", default-features = false, features = ["std", "perf"] }
[features]
testing = ["gamelib-launch/testing"]
harness = ["testing"]
[[bin]]
name = "gamelib-gog-stub"
path = "src/bin/gogdl_stub.rs"
required-features = ["harness"]
[dev-dependencies]
gamelib-gog = { path = ".", features = ["testing", "harness"] }
gamelib-testutil = { path = "../gamelib-testutil" }
tempfile = "3"
tokio = { version = "1", features = ["test-util"] }
[lints.clippy]
dbg_macro = "deny"
todo = "deny"
```
Do NOT add the `shlex` crate even though RESEARCH lists it: legendary's Cargo.toml (Pitfall 12) and `gamelib-launch`'s say it disagrees with the npm lexer; use the npm-faithful lexer the launch crate already exposes (`launch_arguments` / `gamelib_launch::builders::wrappers::join`). Add `gamelib-safety` (guarded removal), `flate2` with `zlib-rs` (gen-2 manifest inflate), `reqwest` per `gamelib-humble/Cargo.toml` (`default-features = false, features = ["rustls-no-provider"]`, `query` off) only if GOG HTTP lives in this crate through an `Http` port (see ports below). Add the matching `[target.'cfg(target_os = "macos")'.dependencies] libc` only if a `kern.osrelease` read is needed (legendary does for `validWine`).

---

### `gamelib-gog/src/lib.rs` (router, request-response)

**Analog:** `gamelib-legendary/src/lib.rs` lines 1-215 and 850-915.

**Op tables** (lib.rs:38-120): three sorted const arrays, with a scaffold test that scans `route` and fails if drift:
```rust
pub const OPS: &[&str] = &[ "legendary_apply_mac_arch", /* ... sorted, ops with an app channel */ ];
pub const CLI_ONLY_OPS: &[&str] = &[ /* reachable only from CLI and tests until their channel lands */ ];
pub const RUNNER_HOST_OPS: &[&str] = &[ /* ops whose args end in `RunnerHost`; the shell/CLI appends it */ ];
```
Name ops `gog_*`. Copy `tests/scaffold.rs` (it scans `route` against `RUNNER_HOST_OPS`).

**Dispatch contract** (lib.rs:147-160):
```rust
pub async fn dispatch(op: &str, args: &[Value], ctx: &LegendaryCtx) -> Result<Value, String> {
    let Some(name) = OPS.iter().copied().chain(CLI_ONLY_OPS.iter().copied()).chain(test_ops().iter().copied())
        .find(|o| *o == op) else { return Err(format!("unknown op: {op}")); };
    guarded(name, ctx, route(name, args, ctx)).await
}
```
**Strict decode, fixed errors** (route, lib.rs:170-): `decode::<(LoginWire, RunnerHost)>(op, args)?`; bad args answer the fixed `<op>:bad-args`, never echo input; failures `<op>:failed`.

**`guarded`** (lib.rs:855-873): registrant held for exactly the op's lifetime and raced against the shutdown token:
```rust
let shutdown = &ctx.launch.engine.shutdown;
let _registrant = shutdown.register("legendary");
let token = shutdown.token();
let mut work = CatchUnwind(work);
tokio::select! { biased;
    _ = token.cancelled() => Err(format!("{op}:shutdown")),
    done = &mut work => match done { Ok(r) => r, Err(()) => Err(format!("{op}:panic")) } }
```
Also copy `CatchUnwind`, `runtime()` (two workers, thread name), `dispatch_sync` (answers `<op>:wrong-thread` inside a runtime), and `TEST_OPS` (`*_test_echo`, `*_test_panic`) behind `testing`. Convention 4 (Rust shutdown contract) is satisfied by this wrapper; every gog op must go through `guarded`.

---

### `gamelib-gog/src/ctx.rs` (config/ctx)

**Analog:** `gamelib-legendary/src/ctx.rs` lines 1-120.

Copy: header ("reads no environment variable and no profile path; building a context spawns nothing and waits on nothing (D-17)"), `Platform { Mac, Windows, Linux }` handed in by the caller, `LegendaryPaths::derive(app_folder, tools_path, snap_config_home)` -> `GogPaths::derive(app_folder, user_data, tools_path)` with the TS `deriveGogPaths` layout (RESEARCH "GOG paths": `gogdlConfigPath = <appFolder>/gogdlConfig/heroic_gogdl`, `gogSupportPath = <gogdlConfigPath>/gog-support`, `gogRedistPath = <toolsPath>/redist/gog`, `gogdlAuthConfig = <userData>/gog_store/auth.json`). The state struct (`LibraryState` with `IndexMap`/`IndexSet`, a `rev: u64` bumped by the one commit point) copies directly for the GOG library and installed map. Trait seams the ctx holds as `Arc<dyn ...>`: `GogRunner` (runner.rs), the login window (`gamelib_core::login_window::{LoginWindow, NoLoginWindow}`, already used by legendary for the cookie wipe, ctx.rs:9), `ThirdPartyInstaller`-style seams for anything that fetches or runs a child, and an `Http` seam (below).

**Ports** (RESEARCH Pattern 4: `Http`, `CookiePort`, `SignInSink`, `Emitter`, `Dialogs`, `KnownInstalls`). Where legendary already has a seam, reuse its shape rather than inventing one: cookies/storage use `gamelib_core::login_window` + `auth/wipe.rs`; the emitter and UI use `gamelib_engine::sinks::EngineUi` (mirror.rs imports it); logs use `gamelib_log::{Level, Prefix}` with a `Prefix::Gog` (check it exists; legendary logs under `Prefix::Legendary`). For `Http` there is no legendary analog (Epic HTTP is legendary-side); copy `gamelib-humble/src/http.rs` (`Http` trait + `ReqwestHttp` + `Replay` behind `testing`; no URL, header or body in any error string, GOG URLs carry tokens).

---

### `gamelib-gog/src/runner.rs`, `command.rs` (runner seam, argv builders)

**Analogs:** `gamelib-legendary/src/runner.rs` (lines 1-130 read) and `src/command.rs` (404 lines).

`run_legendary` -> `run_gogdl`: build argv with a typed `GogdlCommand::to_argv()` (copy `ArgvRefusal` for refused input), resolve the binary through `gamelib_info::sysinfo::versions::resolve_runner_bin` (`altGogdlBin`, then bundled; comet: `altCometBin`), then hand to a `GogRunner` trait object. Production seam is `CallRunnerSeam` over the shell's one `Arc<LaunchCtx>` (a run is a `SpawnClass::Helper` child; it shares the abort table and in-flight table):
```rust
pub trait LegendaryRunner: Send + Sync {
    fn run<'a>(&'a self, args: RunnerCallArgs, host: &'a RunnerHost, sink: Arc<dyn OutputSink>) -> SeamFuture<'a, ExecResult>;
    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool { run_abort(launch, abort_id) }
}
impl LegendaryRunner for CallRunnerSeam { fn run(..) { Box::pin(call_runner(&self.launch, args, host, sink)) } }
```
`RunOptions { abort_id, log_message_prefix, log_targets, observe, skip_error_handler, env, wrappers }` copies as-is. GOG specifics (RESEARCH Pattern 3): prepend `--auth-config-path <gogdlAuthConfig>`, set `GOGDL_CONFIG_PATH=<appFolder>/gogdlConfig` (the parent of `heroic_gogdl`), `log_sanitizer: LogSanitizer::GogAuth`. Spawn classes: gogdl `auth`/`info`/`download`/`save-sync`/`redist` = `Helper`; gogdl `launch` = `SpawnClassArg::Game` (RESEARCH Headline 13). The runner host (env, `PATH`) is never read in the crate; the shell/CLI appends it as the trailing arg (`launch_dispatch::runner_host`).

---

### `gamelib-gog/src/parse/*.rs` (parsers)

**Analog:** `gamelib-legendary/src/parse/progress.rs` (lines 1-60 read), `parse/js.rs`, `parse/classify.rs`.

Copy the JS-semantics rules verbatim:
```rust
/// JS `.` (no `s` flag): anything but a line terminator.
const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";
/// JS `\S`
const NON_SPACE: &str = r"[^\t\n\x{B}\x{C}\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";
fn compile(pattern: &str) -> Regex { Regex::new(pattern).unwrap_or_else(|e| panic!("progress pattern {pattern:?} does not compile: {e}")) }
```
Digits are `[0-9]` (never `\d`: `gamelib-humble`/`gamelib-shortcuts` turn on `unicode-gencat` and cargo unifies features, so `\d` compiles in CI only); keep the source-scan test in `progress.rs` that forbids class shorthands. Use `parse::js` (`parseFloat`, `Number`, `Math.round`, JS number text). The stateful chunk accumulator (`ProgressState::on_chunk`, `on_pipe_chunk` holding each pipe's unterminated tail) is the template for gogdl's `tmpProgress` (all five fields set, then reset) plus `createGogResumeBaselines`. The gogdl regexes to port are in RESEARCH "Code Examples" (`Progress: (\d+\.\d+) `, `ETA`, `Downloaded: (\S+) MiB`, `Download\t- `, `Disk\t- `, `PROGRESS_RE`). Per CONTEXT D-13 (amended 2026-12-06), quirks found while porting are copied for parity first, then fixed in their own commit with a `deltas.json` entry; legendary's `progress.rs` header lists eight such quirks each tied to a delta name: follow that documentation style.

---

### `gamelib-gog/src/auth/*` (sign-in, sign-out, probe, user info)

**Analog:** `gamelib-legendary/src/auth/{login,logout,probe,user_info,wipe}.rs` and the `lib.rs` route arms (`legendary_login`, `legendary_probe`, `legendary_is_logged_in`, `legendary_user_info`).

Copy `logout.rs` order discipline (lines 1-30): `auth --delete` equivalent (GOG deletes `auth.json`), storage step, cookie step (the only fatal one; macOS only per RESEARCH Pattern 4, label `gog-cookie-clear-no-window`), credential cleanup on every path, shutdown registrant (`gog-logout`) with a token check at each step boundary, `LogoutError::Cancelled`. `noteSignedOut` stays with the TS handler (D-25). `login`: the code never appears in a log, event or answer; an empty code answers `failed` without a runner call. `probe` answers `"healthy" | "expired" | "unknown"` and never an error; the caller bounds it by abort id (`signin-probe-gogdl` / `gogdl-get-credentials`). No analog for the **credentials TTL cache + single-flight** (`user.ts:114-200`: joiners of an identical in-flight `call_runner` get no output, so single-flight is a GOG-specific concern; never log gogdl `auth` stdout on a parse failure, length only). Build it on `tokio::sync` and hold a Registrant while in flight.

---

### `gamelib-gog/src/library.rs`, `stores.rs`, `mirror.rs` (library, store, TS mirror feed)

**Analogs:** `gamelib-legendary/src/library.rs` (1465 lines), `stores.rs`, `mirror.rs`.

**Stores** (stores.rs:1-60): declare each persisted cache as a `CacheParams` const over `gamelib_info::cache_view::CacheView`, with the TS lifespan and invalidate check; writes are per key with `Origin::Rust` (which makes the shell send the sidecar mirror a `changed` event); mirror writes are per key too so neither rewrites the other's key:
```rust
pub const LIBRARY: CacheParams = CacheParams { store: "legendary_library", lifespan_min: None, invalidate: InvalidateCheck::Always };
```
Port `gog_library`, `gog_api_info`, `gog_achievements`, `gog_install_info`, `gog_playtime_sync_queue` the same way (read the TS `CacheStore` ctor for each lifespan; a plan note said "no lifespan" for legendary and the default was 360 min: verify, do not assume). `gog_store/{config,installed,saveTimestamps,privateBranches}.json` go through `StoreHost` (`gamelib-store`), `auth.json` is gogdl's, deleted only on sign-out.

**Mirror** (mirror.rs:1-60): one writer, `commit()` bumps `rev` and queues one `gogLibraryChanged` frame `{ rev, full, games, installed, removedGames, removedInstalled, allGames? }`; queue cap with one resend-full flag; single writer thread holding no library lock while writing and holding a `gog-mirror` registrant only while frames are queued; a CLI run (no UI) bumps `rev` and queues nothing; one Info line per full frame (counts only). D-09's overlay requirement (RESEARCH Headline 9): Rust overlays `installed.json` onto library entries on every read and push, keeps `appName` a string, golden a numeric-looking id.

**Single-flight refresh, no `StoreHost` batch mode** (RESEARCH Pitfall 4): no analog; legendary's `library_init` bound is the nearest: `tests/idle_bound.rs` and `library::init_and_sweep_bounded(ctx, LIBRARY_INIT_TIMEOUT)` (lib.rs route arm `legendary_library_init`) show the boot-bound pattern (init and sweep under a timeout and the shutdown token; a cut sweep answers `null` and logs). Build the refresh's batch in memory, write once, keep a clear-generation counter, at most 3 passes, one in flight (the TS `refreshInFlight` / `MAX_REFRESH_PASSES = 3`, `library.ts:91,555-595`).

---

### `gamelib-gog/src/game/*.rs` (install, update, repair, move, import, uninstall, saves)

**Analog:** `gamelib-legendary/src/game/{install,update,repair,move_install,import,uninstall,save_path,sync_saves}.rs`.

**sync_saves.rs** (lines 1-50) is the direct template for gog `save-sync`: observed run (everything printed on either pipe in arrival order is the answer), abort id = the app name, message prefix `Syncing saves for <title>`, no path answers `No path provided.` without running, a failed run is logged and still answers its output, `arg` must be one of a closed const set (`SYNC_FLAGS`; gog's are `--skip-upload` / `--skip-download` from `SyncDirection::flag()` in `gamelib-launch/src/hooks.rs`). Timestamps: dot-path key `${id}.${name}` through `gamelib-store`'s `dotpath.rs`; store `res.stdout.trim()` whenever non-empty even on error (RESEARCH Pitfall 6, copy for parity, file or fix per D-13).
```rust
pub const SYNC_FLAGS: [&str; 5] = ["--skip-upload", "--skip-download", "--force-upload", "--force-download", "--accept-path"];
struct Collect { out: Mutex<String> }
impl OutputSink for Collect { fn chunk(&self, _pipe: Pipe, text: &str) { /* append in arrival order */ } }
```
**save_path.rs** (lines 1-50): the structure to copy for `getDefaultGogSavePaths` (`save_sync.ts` 131-278): a numbered step list in the module doc, each pinned by a golden case recorded from the TS first; a non-native title's Wine prefix is verified through `gamelib_launch::builders::env::{setup_wine_env_vars, verify_wine_prefix}`; unresolved known variables leave the location out, unknown ones are inserted literally with a warning (RESEARCH Pitfall 7); log lines carry no path (Prohibition 1). Use `gamelib_launch` `wine_path` for Wine-translated paths.

**install/update/repair/move/import/uninstall:** copy the file-per-flow layout and the `FAILED`-const style (`"legendary_default_save_path:failed"`). Destructive removal goes through `gamelib-safety` guarded removal with the cross-store known-install census (legendary 91.2-23 "an Epic move's old-folder delete sees every store's installs": reuse that wiring so gog's census covers all stores); the facade passes `collectKnownInstalls` TS-side until 92.1 (RESEARCH Pattern 4 note). `progress_sink.rs` (122 lines) copies for gog's progress frames and `legendaryrust/progressFrames.ts` for the TS end.

---

### `gamelib-gog/src/launch/*` (`GogHooks`, comet, REDmod, known fix)

**Analog:** `gamelib-legendary/src/launch/{mod,hooks,steps,setup,failure,writer}.rs`, `hooks.rs` lines 1-60.

```rust
pub trait LaunchSource: Send + Sync {   // the shell supplies what the crate may not read
    fn ctx(&self) -> Option<Arc<LegendaryCtx>>;   // looked up late: hooks are installed before the store ctx exists
    fn hosts(&self) -> LaunchHosts;                // env and PATH, read per launch
    fn cli_no_gui(&self) -> bool;
    fn steps(&self, ctx: &Arc<LegendaryCtx>, hosts: LaunchHosts) -> Arc<dyn LaunchSteps> { Arc::new(GamelibLaunchSteps::new((**ctx).clone(), hosts)) }
}
pub struct LegendaryHooks { source: Arc<dyn LaunchSource> }   // impl ManagerHooks
```
A hook failure answers the fixed category `failed` (T-88.2-14); a launch that goes wrong is the `{ launched: false }` answer, not a hook failure. Wine flags: call `gamelib_launch::builders::wine_flags::get_wine_flags(&ctx.launch.wine, &view, wine_host, wrapper)` exactly as `launch/steps.rs:392-396` does (already ported, gog uses the same `--wine/--no-wine/--wrapper` shape). Implement for `RunnerName::Gog` the hook methods legendary does not take as well: `set_presence`, `clear_presence`, `update_gog_playtime` (no runner arg, routes to gog unconditionally), and `wine_settings_write` (legendary left it with the sidecar until Phase 98 by operator amendment 2026-12-08, 91.1-16: do the same, so the TS config objects stay the one writer). The gogdl launch argv (RESEARCH "Code Examples" `games.ts:829-844`) goes in a golden-pinned builder: known-fix `launchArgs` starting with `--` dropped, exe precedence altExe > `targetExe` > known-fix `exeOverride`.

**Comet:** no exact analog. A `SpawnClass::Helper` child via `gamelib-proc`, held by the launch session and killed when the gogdl Game process ends (RESEARCH Headline 14); closest process-lifecycle code is the runner seam above plus `gamelib-launch/src/runner/spawn_async.rs` (`spawn_async`/`SpawnAsyncArgs`, imported in legendary ctx.rs for the third-party installer). Redact both tokens as literal substrings in comet output (RESEARCH Pitfall 5) in addition to `SENSITIVE_FLAGS`.

---

### `gamelib-gog/src/{setup,redist,elevation}.rs` (Windows)

**Analog (partial):** `gamelib-launch/src/runner/call_runner.rs` lines 270-337 (`windows_argument`, `powershell_literal`), TS `src/backend/storeManagers/gog/windowsElevation.ts:33-63`.

Do **not** reuse `windows_argument` (always wraps in double quotes). Make `fn powershell_literal` (call_runner.rs:330) `pub` and reuse it (one five-quote-doubling implementation), then port `toWindowsArgument` (conditional wrap), `toPowerShellPathLiteral` (also backtick-escapes `` ` ``, `[`, `]`), `startProcessStatement`, `batchStatement` (`MAX_BATCH_STATEMENT_CHARS = 30_000`), the `-EncodedCommand` form and the retry loop, with the vectors from `windowsElevation.test.ts` and `setupElevation.win32.test.ts` as Rust tests. The GalaxyCommunication dummy step stops with a logged error when `winepath` answers empty (already fixed in Rust, quick 261128-a20): reuse `gamelib_launch` `wine_path`, do not re-implement.

---

### `gamelib-gog/src/{presence,playtime,achievements}.rs`

**Analog (partial):** `gamelib-legendary/src/watch.rs` (205 lines, a bounded watcher task) and the boot task in `src-tauri/src/legendary_dispatch.rs:231-250`.
```rust
async fn boot(ctx: Arc<LegendaryCtx>, shutdown: gamelib_core::shutdown::Shutdown) {
    let _registrant = shutdown.register(BOOT_REGISTRANT);
    /* ... bounded by BOOT_INIT_TIMEOUT ... */
}
// install(): tauri::async_runtime::spawn(boot(ctx, shutdown)) and returns at once
```
The 5-minute presence keep-alive is a `tokio::time::interval` that stops on the shutdown token; the quit-time presence DELETE is an exit-drain within `ExitBudget::DEFAULT` that is abandoned, not joined, on overrun (RESEARCH Pitfall 9). The persisted playtime queue goes through the same `CacheView` pattern as stores.rs.

---

### `gamelib-gog-cli/` and `bin/gogdl_stub.rs`, `testing.rs`

**Analogs:** `crates/gamelib-legendary-cli/src/main.rs` (390 lines; header lines 1-30 are the contract), `gamelib-legendary/src/bin/legendary_stub.rs`, `gamelib-legendary/src/testing.rs` (1614 lines: `golden_cases`, `golden_dir`, `manifest_of`, `golden_case_input_in_order`, scripted runner).

CLI contract to copy: `ops` lists names; `op <name> <json-args> --user-data <dir> [--home <dir>] [--public <dir>] [--offline]` runs one op via `dispatch_sync` over a ctx rooted in the scratch dir; never reads the real profile; the crate has no `keyring`; ops in `RUNNER_HOST_OPS` get a host built from the process env pointed at the fake profile; stdout carries only the JSON result, logs go to stderr; exit 2 on op error, 64 on usage. `altGogdlBin` in `<dir>/config.json` points at the stand-in binary. This CLI is also the D-05 capture driver arm.

---

### `src-tauri/src/gog_dispatch.rs`, `gog_native.rs`, router and hooks wiring

**Analogs:** `src-tauri/src/legendary_dispatch.rs` (2190 lines; header 1-90), `legendary_native.rs` (1618 lines; header 1-50), `legendary_hooks.rs` (420), arms at `rust_dispatch.rs:397-466`, `native_router.rs:478,739-755`.

- `static GOG_CTX: OnceLock<Arc<GogCtx>>`, `gog_ctx() -> Option<&'static Arc<GogCtx>>`, `platform()` via `cfg!(target_os)`; one ctx built in `run_setup` over the same `Arc<LaunchCtx>` right after the launch ctx is installed (shares the abort table and shutdown token); `install(app: &AppHandle)` starts one bounded boot task and returns at once; ops before install answer `<op>:not-ready`. The shell implements the login-window port via `humble_login::ShellLoginWindow` (legendary_dispatch header), so GOG sign-out wipes the same cookies as TS.
- `rpc_gog_op("gog_x", args)` generic arm plus dedicated `rpc_gog_install`/`rpc_gog_update`/login/logout/probe arms, exactly as `rust_dispatch.rs:397-466` does for `Legendary*`; every arg type lives in `ipc_contract` (`LegendaryInstallArgs` ...) with strict decode. T-28-04 / T-91-43: nothing formats an argument into a log or error; a rejected call is the fixed `<op>:bad-args`.
- Native channels: GOG-only channels only (RESEARCH Headline 3: `authGOG`, `logoutGOG` (send), `syncGOGSaves`, `getGOGLinuxInstallersLangs`, `getGogdlVersion`, get/setPrivateBranchPassword, `getGogDiscounts`). Copy `legendary_native.rs`: each handler validates args first (so a bad call is rejected the same way before and after install), answers `<op>:not-ready` until installed, `noting_first_answer` emits the D-53 once-per-boot "answered on the native path" Info line with a fixed text; register with `invoke.insert("<channel>", gog_native::handler)` in `native_router.rs` (see lines 739-755) and add the slice name constant next to `LEGENDARY_SLICE` (line 478); update `nativeChannels.json` and regenerate `ipcSchemaSnapshot.json`.
- **Hooks composition.** `legendary_hooks.rs` `RoutedHooks { legendary, sidecar }` has `side(runner)` that routes five methods to legendary and **every other method deliberately to the sidecar** with a static test that calls each method for each runner and pins the answering side ("a method added to the trait without a row in that table fails it"). For 92: extend it to hold a `gog` arm (rename if desired): `side()` also routes `RunnerName::Gog`; `set_presence` / `clear_presence` / `update_gog_playtime` (currently `self.sidecar...`, legendary_hooks.rs lines 100-120) now go to gog; `wine_settings_write` stays on the sidecar (until 98). Update the static table test in the same commit. 92.1 adds nile and sideload arms and deletes `SidecarManagerHooks` (`launch_dispatch.rs:221,318`) and the TS channel.

---

### TS facade: `src/backend/gogrust/*.ts`, `storeManagers/gog/router/`, `mirror/`

**Analogs:** `src/backend/legendaryrust/{flows,auth,libraryShims,saveShims,cacheShims,progressFrames}.ts`; `src/backend/storeManagers/legendary/router/{legendaryRouterGame,legendaryRouterLibrary}.ts`; `storeManagers/legendary/mirror/{LegendaryLibraryMirror,oneWayFrames}.ts`; `src/common/types/ipc/gog.ts` already exists (channel types).

This is the 91.2 resolution of RESEARCH Headlines 2-3 (replaces RESEARCH's `gogRust/` naming; use the legendary naming and layout so the schedule scans find it). Shim shape (flows.ts:1-45): one returned typed call per member, nothing else (the 86 shape rule, `checkShimShape`):
```ts
export type LegendaryInstallRequest = RustInvokeArgsOf<typeof RUST_LEGENDARY_INSTALL>[0]
export async function legendaryInstall(deps: RustInvokeDeps, args: LegendaryInstallRequest): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_INSTALL, [args])
}
```
Add `RUST_GOG_*` constants to `common/types/sidecarTransport` and decide per channel whether it is unbounded (`UNBOUNDED_RUST_CHANNELS`: install, update, logout, anything waiting on a window or network; `legendaryChannelParity.test.ts` compares both ways). Router (legendaryRouterGame.ts:1-40): "A thin router with no state and no orchestration": each member is one Rust shim, one read of the Rust-fed mirror (`deps.legendaryRuntime.mirror`), one cross-store util or a fixed no-op; what stays TS is only what acts on TS-owned state (desktop shortcuts, Steam non-Steam entry, mac arch offer). No timers, handles or work at import (sidecar exit contract). The synchronous readers (download manager `getGameInfo`, `knownInstalls.getListOfGames`, `isLoggedIn`) read the mirror. One-way frame listener (`oneWayFrames.ts`): ack-less, shell-only channel, re-validated with a strict zod schema, a bad frame dropped with one fixed line, no timer or handle; use it for `gogLibraryChanged` and the `gogSignInChanged` frame (RESEARCH Headline 6; the 90 `steam/session/signInFrames.ts` is the other precedent). Legendary's `stores.ts` shows the shrunk-store shape that survives (only `legendaryConfigStore`, "Deleted in Phase 92", which 92 should now delete or move with its last reader).

---

### Goldens, transcripts, oracle (tests)

**Analogs:** `gamelib-legendary/tests/golden_{argv,progress,launch,flows_install,flows_other,library,library_runner,login,logout,move,classify,eos,extra}.rs`, `tests/transcripts.rs`, `tests/common/mod.rs`, `tests/fixtures/{golden,transcripts,recorded,js_reference,leak-hashes.json}`; TS: `src/backend/testUtils/legendaryOracle/{harness,scriptedRunner}.ts`, `meta/captureLegendaryTranscripts.ts`, `meta/legendaryRedact.ts`, `src/backend/__tests__/legendaryFixtureRedaction.test.ts`.

- Golden layout: `fixtures/golden/<family>/{<case>.json..., MANIFEST.json {"count": N, "floor": N}, deltas.json}` (argv family: 93 cases; transcripts MANIFEST: 44). Count floor lives in the Rust replay next to the comparison "so editing the JSON alone cannot lower the bar" and each comparison is "proved able to fail by editing a copy of a case" (82 D-05). Every deliberate difference is a named `deltas.json` key plus a `FIXES` row recording the TS answer (checked, so the premise cannot drift) and the Rust answer (golden_argv.rs:37-85). D-09 and D-10 follow this exactly; D-10's delta goes in `gamelib-launch`'s `golden/redaction/deltas.json` and flips the test named `a_nested_token_is_left_...` (`sanitize.rs:~530`).
- Transcripts: `fixtures/transcripts/<case>/{chunks.json, meta.json}`. `chunks.json` is `[{pipe, text, delayMs}]`; `meta.json` records `legendaryVersion` (-> `gogdlVersion`), `capturedOn`, `capturedDate`, `source: "real" | "synthetic"`, `owedLive`, `argv`, `env`, `redaction {version, replaced}`, `parserMatchCounts`. Synthetic cases are labelled (D-05).
- Redaction test: copy `legendaryFixtureRedaction.test.ts`: walks the crate's fixtures tree, fails on tokens, JWT-shaped runs, emails, home paths, an account/user-name field that is not a placeholder, a `sha256` hash match from `leak-hashes.json` (the account id is committed only as a hash), a `meta.json` with no tool version or a bad `source`; failure names the file and rule, never the value; held to a floor; imports no gog module so it outlives the TS deletion. Capture tooling writes redacted-in-memory (`captureLegendaryTranscripts.ts`) against scratch copies under the fake-HOME profile (`createFakeHomeProfile()`; the D-05 capture is the named real-profile arm, D-18).
- Shutdown and orphan tests: copy `tests/shutdown_stub.rs` (the only test of its binary: the global token cannot be reset; holds a real stub run, begins the exit drain like `run_exit`, proves the op answered within the bound, registrants released, stub process gone) and `tests/idle_bound.rs` (a silent child is ended with `:idle-timeout`; a printing child is never cut off). Add presence/comet equivalents.

---

### Gate and schedule tests (TS)

**Analogs:** `src/backend/__tests__/legendaryPortComplete.test.ts` (lines 1-70), `legendaryShimSchedule.test.ts` (lines 1-80), `legendaryChannelParity.test.ts`, `humblePortComplete.test.ts`.

`gogPortComplete.test.ts`: `runSlice(SPEC)` from `backend/testUtils/portSliceGate` with `SliceSpec { deleted: [...file paths], forbiddenIdentifiers, identifierRoot: 'src/backend', flag: FORBIDDEN_FLAG, manifestSlice: 'gog', channelsFloor }`; fails if a deleted file returns, a deleted identifier is named in non-test code, a TS `ipc.handle`/`ipc.on` registers one of the slice's native channels, or the rollback flag string (`GAMELIB_GOG_TS`) appears under `src/` or `src-tauri/src`; scans run on comment-stripped text, every walk has a floor (`assertAtOrAboveFloor`), planted-violation self-tests; goldens, `MANIFEST.json`, `deltas.json` and the Rust replays are never deleted ("a golden is never re-recorded from a deleted file"). `gogShimSchedule.test.ts`: rows typed `shim | relocated`, `callers`, `deletedBy` from `ALLOWED_DELETED_BY` (add 92.1 if absent), two-way discovery (every exported value under `src/backend/gogrust/` and every function holding a `requestRustInvoke(RUST_GOG_*` call), `wiring` for `register*` helpers.

**Five tests to amend in one commit** (RESEARCH Headline 4; verify line numbers at HEAD first, `legendaryShimSchedule` already carries 91.1 in its list so the legendary commit is the model): `engineWineShimSchedule`, `humbleShortcutsShimSchedule` (`ALLOWED_DELETED_BY`, line ~78), `infoShimSchedule` (integer-only check, ~303-308), `launchPortComplete` (`KNOWN_FIX_DELETED_BY` 189, `INTERIM_GLUE_DELETED_BY` ~501, `LAUNCH_GLUE_DELETED_BY` ~1275), `storeMirrorSchedule` (~107-147; move nile/sideload cells to 92.1; amend `82-STATE-OWNERSHIP.md` together).

**`discordPresenceAbsent.test.ts`:** the toggle half of SC2 is already done (quick 261128-tpe) and the key stays declared as retired (RESEARCH Headline 7: `appSettingsSchema` is `z.strictObject` and the Rust migration strips undeclared keys); copy the flag-describe and self-test shape of `legendaryPortComplete.test.ts`, scan `package.json` and every `Cargo.toml` for a `discord` dependency, `DiscordRPC`/`discordPresence` under `src/frontend`, the `gamelib.json` key, a `discord-rpc` import under `src/` or `src-tauri/`; allow-list exactly the retired declarations. Needs the user's confirmation that "keep declared" supersedes D-08's schema-deletion clause.

---

### `.github/workflows/rust-test.yml` + `meta/__tests__/rustTestWorkflow.test.ts`

**Analog:** the `gamelib-legendary` additions. rust-test.yml:140 (step name) and :143 (`cargo test -p ... -p gamelib-legendary -p gamelib-legendary-cli --no-fail-fast`); `rustTestWorkflow.test.ts:228-229` pins the step name literally in two places (the plain and the `if: runner.os == 'macOS'` variant) plus a per-crate regex test and a "rejects a workflow that omits" test. Append `gamelib-gog` and `gamelib-gog-cli` to the name ("... gamelib-legendary and gamelib-gog crates") and to the `-p` list, and update every pinned literal in the same commit (90 and 91 both hit this, `c7c323087`).

## Shared Patterns

### Strict, fixed-text errors; no secrets in any string
**Source:** `gamelib-legendary/src/lib.rs` (`<op>:bad-args`, `:failed`, `:panic`, `:shutdown`, `:not-ready`, `:wrong-thread`), `legendary_dispatch.rs` header (T-28-04, T-91-43), `legendary_native.rs` header (T-91.1-44), `launch/hooks.rs` (T-88.2-14).
**Apply to:** every op, port, dispatch handler and hook in the GOG crate and shell. No URL, token, header, cookie, app name, runner or path in an error string, `Debug` or log line; fixed category words only.

### Spawn and shutdown (CLAUDE.md Convention 4)
**Source:** `lib.rs::guarded` (above), `runner.rs::CallRunnerSeam`, `legendary_dispatch.rs::boot`, `tests/shutdown_stub.rs`.
**Apply to:** all spawns (gogdl Helper/Game, comet Helper, presence task, startup refresh). `SpawnClass::Helper` through `gamelib-proc`, never a hand-rolled kill, never `PR_SET_PDEATHSIG`; Registrant for in-flight work; exit work inside `ExitBudget::DEFAULT`; bounded boot work. Native handlers expose `async` entry points and never `block_on`.

### Persisted state through the store owner only
**Source:** `gamelib-legendary/src/stores.rs` (`CacheView`, `Origin::Rust`), `mirror.rs` (sole writer + TS read-only mirror with `rev` and frames).
**Apply to:** `gog_store/*`, `store_cache/gog_*`. Rust is the sole writer; the `storeTable.json` rows stay while the Rust host opens the files (as legendary's four caches did, `legendary/stores.ts` comment).

### Recorded-from-TS-first golden discipline
**Source:** `golden_argv.rs` header, `golden_launch.rs` header, `deltas.json` files.
**Apply to:** every family. Record from the TS, replay in Rust, print `compared N floor N`; each deliberate change a named `deltas.json` entry in its own commit (D-13 amended; D-09, D-10 only: D-11 and D-12a GOG todos are already closed at HEAD, RESEARCH Headline 8).

### Game-launch hooks routing
**Source:** `src-tauri/src/legendary_hooks.rs` (`RoutedHooks::side`, overrides every trait method on purpose, static test pins the answering side).
**Apply to:** the gog arm; no trait method may be left to the `unavailable` default.

### TS survivors are scheduled, thin and exit-safe
**Source:** `legendaryShimSchedule.test.ts` header, `legendaryRouterGame.ts` header, `oneWayFrames.ts`.
**Apply to:** every TS file left after 92. One typed call per shim, `deletedBy` in `ALLOWED_DELETED_BY`, no timers/handles/work at import, one-way frames re-validated and dropped with one fixed line on a bad shape.

### Convention checks for the plans themselves
**Source:** `CLAUDE.md` Conventions, `Skill("gamelib-conventions")`.
**Apply to:** child spawns from `src/` or `meta/` (`createFakeHomeProfile()`), todos filed (`severity:`, `platform:`, `ready:` in order), `92.1-HUMAN-UAT.md` item shape (`### N.` at column 0, inline `expected:`, `result:` opening with a status word), every task `<verify>` (`npx prettier --check` over exact non-ignored paths; check `--file-info` first; `.planning/` and `public/locales/` are ignored, say so and omit).

## 92.1 pointers (Amazon, sideload, `storeManagerCommon`, `ManagerHooks` deletion)

Same analog set. Crates: `gamelib-nile` + `gamelib-nile-cli` copy `gamelib-legendary` exactly (nile argv builders in `command.rs`, `LogSanitizer::NileAuth`, abort/in-flight derivation of the nile app name AFTER empty arguments are dropped, D-12a). Sideload (about 0.5k lines) has no runner: put it in its own small crate or `gamelib-launch`; closest analog is the non-runner half of legendary (`game/import.rs`, `launch/`). The 92.1 final plan deletes `SidecarManagerHooks` (`launch_dispatch.rs:221`), the TS `ManagerHooks` channel, `storeManagerCommon/`, the `rust-test.yml` pinning again, and turns the cross-runner channels native (`install`, `uninstall`, `getInstallInfo`, `getGameInfo`, `getDefaultSavePath`, `syncSaves`, `refreshLibrary`...) the way 91.2 made Epic's native; the sign-in probe pass (`signInProbe/pass.ts`, `verdict.ts`) ports last here (RESEARCH Headline 6).

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| Credentials TTL cache and single-flight (`gamelib-gog/src/auth`) | service | request-response | Epic has no equivalent shared in-flight credential run; build on `tokio::sync` with a Registrant; the TS (`user.ts:114-200`) is the spec |
| Comet beside-the-game Helper lifecycle | service | streaming | Nothing spawns a long-lived sidekick tied to a Game process; use `spawn_async` + Helper class, kill on the gogdl Game child's end |
| gogdl `Http` port for GOG endpoints (galaxy-library, gamesdb, api.gog.com, content-system, presence, gameplay) | port | request-response | Legendary's HTTP is inside the runner; use `gamelib-humble/src/http.rs` (`Http` + `ReqwestHttp` + `Replay`) |
| Presence 5-minute keep-alive and quit-time DELETE | service | event-driven | No periodic task analog; follow `legendary_dispatch.rs::boot` registrant/bound pattern and the Shutdown token |
| Windows elevation (`elevation.rs`) | service | batch | TS-only; `powershell_literal` (private) is the sole Rust piece |
| GOG store-mirror cell split (`gog_library`/installed stay mirrors, others deletable) | store | CRUD | Policy, not code: RESEARCH Headline 5 plus the 82-STATE-OWNERSHIP amendment |

## Metadata

**Analog search scope:** `src-tauri/crates/gamelib-legendary*`, `gamelib-launch` (runner, builders, hooks), `gamelib-humble` (via stale map), `src-tauri/src/{legendary_*,rust_dispatch,native_router,launch_dispatch}.rs`, `src/backend/{legendaryrust,storeManagers/legendary,testUtils/legendaryOracle,__tests__}`, `meta/`, `.github/workflows`.
**Files scanned/read:** about 30 read in part or whole (large files via targeted ranges); graphify not required, direct file reads with `git ls-files` tracked-source check.
**Pattern extraction date:** 2026-12-11
