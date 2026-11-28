# Phase 91: Epic (legendary) runner - Pattern Map

**Mapped:** 2026-11-28
**Files analyzed:** 41 new/modified (grouped where one analog serves a family)
**Analogs found:** 38 / 41 (3 partial or none, see "No Analog Found")
**Sub-phase tags (D-21):** `[91]` gate authoring, captures, TS oracles, crate, parsers, disk readers, command flows, EOS, extra info, download-manager shims. `[91.1]` sign-in/out, settings merge, launch hooks, native channels, mirror and stub cut-over, deletions, ownership and schedule amendments, signed build and live gate.

All analog paths below were checked as git-tracked source (`git ls-files`). Line numbers are from this worktree at HEAD `00f7322a7`.

## File Classification

| New/Modified File | Sub | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|---|
| `.planning/phases/91-.../91-HUMAN-UAT.md` | 91 | config (UAT) | n/a | prior `*-HUMAN-UAT.md` (88.3, 90) + CLAUDE.md UAT row | role-match |
| `src/backend/testUtils/legendaryOracle/harness.ts` (+ `literalScan.ts`, chunk recorder) | 91 | test util | file-I/O, transform | `src/backend/testUtils/humbleOracle/harness.ts`, `literalScan.ts`, `wireRecorder.ts` | exact |
| `src/backend/storeManagers/legendary/__tests__/*.oracle.test.ts` (TS goldens: argv, library, flows, user, eos, launch, extra) | 91 | test | batch/record | `src/backend/__tests__/oracle/*.cases.ts` + `oracleCommon.ts`; humble oracle tests | role-match |
| `src/backend/__tests__/legendaryFixtureRedaction.test.ts` | 91 | test | file-I/O scan | `src/backend/__tests__/humbleFixtureRedaction.test.ts` | exact |
| `src-tauri/crates/gamelib-legendary/Cargo.toml` | 91 | config | n/a | `gamelib-humble/Cargo.toml`, `gamelib-launch/Cargo.toml` (harness bin) | exact |
| `gamelib-legendary/src/lib.rs` (OPS, dispatch, guarded) | 91 | service entry | request-response | `gamelib-humble/src/lib.rs`, `gamelib-launch/src/lib.rs:56-125` | exact |
| `gamelib-legendary/src/ctx.rs` | 91 | config/ctx | n/a | `gamelib-humble/src/ctx.rs`, `gamelib-launch/src/ctx.rs` | exact |
| `gamelib-legendary/src/command.rs` (argv builder) | 91 | utility | transform | TS `legendary/commands/*.ts`; Rust `gamelib-launch/src/builders/wrappers.rs` | role-match |
| `gamelib-legendary/src/parse/{progress,info,status,eos,markers,import_err}.rs` | 91 | utility | streaming/transform | `gamelib-launch/src/runner/error_handler.rs`, `runner/stream.rs`, `prepare/epic.rs` | role-match |
| `gamelib-legendary/src/disk/{metadata,installed,assets,third_party,user}.rs` | 91 | service | file-I/O | `gamelib-steamfiles` readers; `gamelib-launch/src/prepare/installed_games.rs` | role-match |
| `gamelib-legendary/src/library.rs` | 91 | service | CRUD | TS `library.ts`; Rust `gamelib-humble/src/stores.rs` (StoreHost writes) | role-match |
| `gamelib-legendary/src/game/{install,update,repair,uninstall,move_install,import,sync_saves}.rs` | 91 | service | streaming | `gamelib-launch/src/runner/call_runner.rs:749` (callers) + TS `games.ts` | role-match |
| `gamelib-legendary/src/eos.rs` | 91 | service | request-response + streaming | TS `eos_overlay/eos_overlay.ts` + `call_runner` observe mode | role-match |
| `gamelib-legendary/src/extra.rs` | 91 | service | request-response (HTTP) | `gamelib-engine/src/fetch.rs` users, `gamelib-launch/src/prepare/epic.rs` | exact |
| `gamelib-legendary/src/watcher.rs` (installed.json poll) | 91 | service | event-driven | `gamelib-steampoll` | role-match |
| `gamelib-legendary/src/bin/legendary_stub.rs` (harness feature) | 91 | test util | streaming | `gamelib-launch/src/bin/stub_game.rs` | exact |
| `gamelib-legendary/tests/golden_*.rs` + `tests/fixtures/{golden,transcripts}/` | 91 | test | batch replay | `gamelib-launch/tests/golden_runner.rs`, `fixtures/golden/{runner,epic_status}` | exact |
| `gamelib-legendary-cli/{Cargo.toml,src/main.rs}` | 91 | cli | request-response | `gamelib-launch-cli/src/main.rs` | exact |
| `src-tauri/Cargo.toml`, `src/backend/__tests__/cargoFeatures.test.ts` (`EXPECTED_LOCKFILE_CRATE_NAMES`), `.github/workflows/rust-test.yml` | 91 | config | n/a | commit that added `gamelib-humble` (grep the three files) | exact |
| `src-tauri/src/legendary_dispatch.rs` (shell ctx, rpc handlers, `LoginWindowOps` impl) | 91 (ctx, shims) / 91.1 (native channels, login ops) | controller | request-response | `src-tauri/src/humble_dispatch.rs`, `launch_dispatch.rs` | exact |
| `src-tauri/src/native_router.rs` (register Epic-only channels) | 91.1 | route | request-response | `native_router.rs:379-382, 576-581` (`HUMBLE_SLICE`) | exact |
| TS shims for install/update (`src/backend/legendaryrust/*.ts` or similar) | 91 | shim | request-response | `src/backend/launchrust/runner.ts`, `launchrust/builders.ts` | exact |
| Schedule test `src/backend/__tests__/legendaryShimSchedule.test.ts` | 91 / 91.1 | test | static scan | `humbleShortcutsShimSchedule.test.ts`, `engineWineShimSchedule.test.ts`, `storeMirrorSchedule.test.ts` | exact |
| Per-shim `*.shims.test.ts` | 91 | test | request-response | `src/backend/launchrust/__tests__/runner.shims.test.ts` | exact |
| `gamelib-legendary/src/auth.rs` (login, logout, wipe over `LoginWindowOps`) | 91.1 | service | request-response + side-effect sequence | TS `user.ts`; shell `rpc_humble_login_*` ops | role-match |
| `gamelib-legendary/src/hooks.rs` (`impl ManagerHooks`) | 91.1 | service | request-response | `gamelib-launch/src/hooks.rs:134-` (trait + `RecordingHooks`), TS `launchrust/funnelHooks.ts:74-100` | exact |
| `gamelib-engine::config` `get_settings` / `get_factory_defaults` port (D-24) | 91.1 | service | transform | `gamelib-engine/src/config` (`global_settings`, `read_stored_game_config`) + TS `game_config.ts:137-260` | role-match |
| TS legendary stub (thin, scheduled) + Rust-fed read-only mirror (D-22, D-23) | 91.1 | shim/view | request-response, pub-sub | humble `view`/`twin` rows in `humbleShortcutsShimSchedule.test.ts`; 89 D-01 mirror | role-match |
| Epic status `major_outage` rule + `deltas.json` entry (D-27) | 91 or 91.1 | service | transform | `gamelib-launch/src/prepare/epic.rs`, `golden/epic_status/deltas.json` | exact |
| Move-install delete via `gamelib-safety` + `deltas.json` + todo (D-30) | 91 | service | file-I/O | `gamelib-safety` (`safety_check_removal`, `safety_remove_tree`) | exact |
| `legendary*PortComplete.test.ts` per sub-slice | 91.1 | test | static scan | `humblePortComplete.test.ts`, `launchPortComplete.test.ts` | exact |
| Deletions: `src/backend/storeManagers/legendary/**`, sidecar registrations, zod entries, IPC snapshot regen | 91.1 | cleanup | n/a | the delete commits of 94-29/94-30 (humble) and `launchPortComplete` | exact |
| `82-STATE-OWNERSHIP.md` amendments, ROADMAP, `deltas.json`, todos | 91.1 | docs | n/a | 94 ownership amendments; `golden/epic_status/deltas.json` | exact |

## Pattern Assignments

### Oracle harness and recorder `[91]` (test util, file-I/O)

**Analog:** `src/backend/testUtils/humbleOracle/harness.ts` (header lines 1-37), `literalScan.ts`, `wireRecorder.ts`.

Copy the contract, not the Humble specifics:
- The TS runs on a fresh `createFakeHomeProfile()`; the harness spawns nothing of its own except where legendary itself is the recorded subject (D-18 names the real-profile arm).
- No expected value is typed by hand. A write env var (`GAMELIB_WRITE_LEGENDARY_GOLDEN=1`) writes goldens from the TS; default mode compares, so a hand edit fails. `deltas.json` is the only hand-written file.
- Layout per slice: `golden/<slice>/<case>.json`, `MANIFEST.json` (`{ "count": N, "floor": N }`), optional `deltas.json`. The Rust replay holds a count floor next to the replay so editing the JSON alone cannot lower the bar (`golden_runner.rs` header, lines 10-12).
- Imports pattern (`harness.ts:38-52`): `fs` sync functions, `assertAtOrAboveFloor` from `backend/testUtils/censusFloor`, `createFakeClock`, `createFakeHomeProfile`.
- `oracleCommon.ts` helpers to reuse: `dropRealpathPrefix`, `json()`, `spyLogs` (spies on `backend/logger` rather than mocking, lines 20-40).
- No module mocks (the jestMock ratchet in `meta/backendDiCeilings.cjs`); use `jest.replaceProperty`/an axios interceptor as `pointHumbleAt` does.

**Transcript capture caveat (RESEARCH anti-pattern):** a shell redirect loses chunk boundaries. Record through a Node `data`-event harness or the runner observer, writing each chunk with its stream (stdout/stderr) so the Rust replay can deliver recorded chunks (`CaseRunner` approach, `golden_runner.rs` header lines 5-8).

### Redaction leak test `[91]` (test, file-I/O scan)

**Analog:** `src/backend/__tests__/humbleFixtureRedaction.test.ts` (header lines 1-39; walk root built from `__dirname` up to `src-tauri/crates/gamelib-humble/tests/fixtures`).

Copy: walk the new crate's `tests/fixtures` tree; rule-per-failure that names file and rule, never the value; literals handed through env at capture time only (`literalsFrom`, `scanForLiterals` from `humbleOracle/literalScan`); a floor on files scanned; imports no slice module so it outlives the TS deletion. Rules for legendary: account ID, display name, `access_token`/`refresh_token`, emails, macOS/Linux/Windows home paths, and each fixture's `meta.json` must carry the legendary version (D-03) and a `synthetic: true|false` flag (D-04).

### `gamelib-legendary/Cargo.toml` `[91]`

**Analog:** `src-tauri/crates/gamelib-humble/Cargo.toml` (whole file), plus the `harness` feature and `[[bin]]` of `gamelib-launch/Cargo.toml:58-68`.

```toml
[package]
name = "gamelib-humble"
version = "0.1.0"
edition = "2021"
rust-version = "1.77.2"
publish = false

[lib]
path = "src/lib.rs"
...
[features]
# Replay seams for the golden tests and any CLI
testing = []

[dev-dependencies]
gamelib-humble = { path = ".", features = ["testing"] }
gamelib-testutil = { path = "../gamelib-testutil" }
tempfile = "3"

[lints.clippy]
dbg_macro = "deny"
todo = "deny"
```
```toml
# gamelib-launch/Cargo.toml:58-63
harness = ["testing", "dep:windows-sys"]
[[bin]]
name = "gamelib-launch-stub-game"
path = "src/bin/stub_game.rs"
required-features = ["harness"]
```
Dependencies: `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`, `gamelib-engine`, `gamelib-info`, `gamelib-safety`, `gamelib-i18n`; never the reverse (CONTEXT discretion). Use the locked `regex`; do not use the `shlex` crate (use `gamelib_launch::builders::wrappers::{split, join}`). No `tauri`, no `keyring`, no environment reads (humble Cargo.toml lines 12-16 comment). Add `-p gamelib-legendary -p gamelib-legendary-cli` to `.github/workflows/rust-test.yml:143` and both names to `EXPECTED_LOCKFILE_CRATE_NAMES` (`cargoFeatures.test.ts:239`) and the workspace members list (`src-tauri/Cargo.toml:516` region) in the same commit.

### `gamelib-legendary/src/lib.rs` `[91]` (dispatch entry, request-response)

**Analog:** `gamelib-launch/src/lib.rs:56-125` and `gamelib-humble/src/lib.rs:41-140`.

```rust
// gamelib-launch/src/lib.rs:96-108
pub async fn dispatch(op: &str, args: &[Value], ctx: &LaunchCtx) -> Result<Value, String> {
    let Some(name) = OPS.iter().copied().find(|o| *o == op) else {
        return Err(format!("unknown op: {op}"));
    };
    if KILL_OPS.contains(&name) {
        return unguarded(name, route(name, args, ctx)).await;
    }
    guarded(name, ctx, route(name, args, ctx)).await
}
// :120-124 route(): `let bad = || format!("{op}:bad-args");` fixed text, never echoes arguments
```
Rules to copy: `OPS` sorted and unique (unit test at `lib.rs:816-819`, `:904-908`); all ops prefixed (`legendary_*`); bad args answer the fixed `<op>:bad-args`; a panic is `<op>:panic` (`CatchUnwind`); `guarded` races work against the shutdown token with a Registrant (CLAUDE.md Rust shutdown row); `dispatch_sync` for the plain worker threads (`humble/lib.rs:222`). Channel args are serde structs with `deny_unknown_fields` (`RunnerCallArgs`, `call_runner.rs:120-123`). CLI-only ops list per `src-tauri/crates/README.md` section 2.

### `gamelib-legendary/src/ctx.rs` `[91]`

**Analog:** `gamelib-humble/src/ctx.rs:1-40` (`HumbleCtx`: `Clock`, `FrontendEmitter`, `Shutdown`, `StoreHost`, `Catalog`, platform enum defined in-crate, traits for host seams such as `HostZone`, `UnavailableSecretSource` default). For legendary, `LegendaryCtx` holds an `Arc<LaunchCtx>` handle, `Arc<dyn Fetch>`, the paths from `deriveLegendaryPaths` (TS `constants.ts:13-26`), and `Arc<dyn LoginWindowOps>` (default `UnavailableLoginWindowOps`, as humble defaults its secret source). The crate reads no env and no profile path of its own; the shell builds the one ctx in `run_setup` and an op before `install` answers `<op>:not-ready` (`humble_dispatch.rs:1-20`).

### Runner commands: install, update, repair, uninstall, move, import, auth, eos `[91]` (service, streaming)

**Analog:** `gamelib-launch::runner::call_runner` (`runner/call_runner.rs:749-760`) with `RunnerCallArgs` (`:120-152`).

```rust
pub async fn call_runner(ctx: &LaunchCtx, args: RunnerCallArgs, host: &RunnerHost, sink: Arc<dyn OutputSink>) -> ExecResult
```
Key fields to set per command: `command_parts` (the argv from `command.rs`), `runner` (props with `log_prefix`), `env` (`LEGENDARY_CONFIG_PATH` unless snap), `abort_id` (keep the TS ids verbatim, including the `legandary-cleanup` spelling), `log_targets`, `log_sanitizer`, `observe: true` for any caller that watches the stream (install/update progress, EOS size probe, EOS enabled probe), `skip_error_handler`. `call_runner` never fails: spawn failure, signal and nonzero exit are the result's `error`, cancel is `abort`. Runner commands are `SpawnClass::Helper`; only `legendary launch` is `SpawnClass::Game` (D-17). Do not re-port the traceback rule (`legendary.*\.py`), it is already `runner/error_handler.rs`.

**TS to port, with the regexes to copy verbatim** (`src/backend/storeManagers/legendary/games.ts:399-440`, `onInstallOrUpdateOutput`; progress is chunk-stateful via `tmpProgress` and resets only when all five fields are non-empty):
```ts
data.match(/Download size: ([\d.]+) MiB/)
data.match(/ETA: (\d\d:\d\d:\d\d)/m)
data.match(/Downloaded: (\S+.) MiB/m)
data.match(/Download\t- (\S+.) MiB/m)
data.match(/Disk\t- (\S+.) MiB/m)
```
Rust must keep chunk semantics (RESEARCH Pattern 1); replay transcripts at recorded chunk boundaries. Memory retry (`MemoryError:` then `--max-shared-memory 5000`, `games.ts:648`), import error join (`/^.*ERROR:.*$/gm`, no separator), egl-sync `ERROR`/`error` check, `Logging in ` trailing-space auth check (`user.ts:161`), and markers (`EPIC_AUTH_FAILURE_MARKER`, `EPIC_NETWORK_FAILURE_MARKER`, `LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER`, `LEGENDARY_LAUNCH_OUTPUT_CAP = 16_000`) are copied as they are. Quirks (robocopy exit-code inversion, `splice(-1)`) are copied and filed as todos with the three triage keys (D-15).

**Move-install deletion (D-30):** old-folder removal goes through `gamelib-safety` (`safety_check_removal` then `safety_remove_tree`; only `Yes` deletes, symlinks unlinked, other stores' installs refuse; README 2b). Record the delta in `deltas.json` using the shape of `golden/epic_status/deltas.json` (one key per delta, prose explanation: what the TS did, what Rust does, what stays equal).

### Parsers `[91]` (utility, transform)

**Analogs:** `gamelib-launch/src/runner/error_handler.rs` (pure functions pinned by goldens), `runner/stream.rs`, `prepare/epic.rs` (pure decision plus replayed fetch). Pattern: pure `fn parse_*(&str) -> ...` with no I/O; tests replay `tests/fixtures/transcripts/<case>/{chunks.json,meta.json}` where chunks keep stream and boundary; `meta.json` has legendary version, source (`real`/`synthetic`), platform rewritten-from. Patterns written with explicit `[0-9]`/`\d`-style semantics spelled out and the `regex` crate configured without Unicode features as in `gamelib-humble/Cargo.toml` (a stray `\s` or `\d` fails to compile rather than silently matching the Rust set).

### Disk readers `[91]` (service, file-I/O)

**Analogs:** `gamelib-steamfiles` (VDF/ACF readers, `-cli` for headless proofs), `gamelib-launch/src/prepare/installed_games.rs`. Reads `user.json`, `installed.json`, `third-party-installed.json`, `assets.json`, `metadata/*.json`, `overlay_version.json`, `overlay_install.json` under the config dir (TS `constants.ts:13-26`). Reads are pure over a path; writes go only through StoreHost (`legendary_library`, `legendary_install_info`, `legendary_games_override`, `legendary_gameinfo`). Copy quirks: corrupted `installed.json` logs `Corrupted installed.json file, cannot load installed games` and continues with an empty map; third-party entries appended after, last wins.

**StoreHost write analog:** `gamelib-humble/src/stores.rs` (ordered `Json`, byte-compatible JS number text, `Origin`). `legendary-installed-json` stays owned by the legendary binary (read-only for Rust).

### `watcher.rs` `[91]` (event-driven)

**Analog:** `gamelib-steampoll` (bounded poll loops). Per RESEARCH, poll mtime/size, no `notify`. Hold a `gamelib_core::shutdown::global()` Registrant, bound boot work, spawn nothing outside `gamelib-proc` (CLAUDE.md Rust row).

### `legendary_stub.rs` harness binary `[91]`

**Analog:** `gamelib-launch/src/bin/stub_game.rs` (header lines 1-25: modes documented in a module comment; `exit --code`, `term`, `idle`; `required-features = ["harness"]`). The legendary stub replays a recorded transcript chunk by chunk to stdout/stderr with a recorded exit code or signal, and is how three-OS CI proves spawn/stream/abort without the real binary (D-28: CI never runs real `eos-overlay enable/remove`).

### Golden replay tests `[91]` (test, batch replay)

**Analog:** `gamelib-launch/tests/golden_runner.rs` and `fixtures/golden/{runner,epic_status}/{cases.json,MANIFEST.json,deltas.json,expected/}`.

Copy: header comment describing what is recorded and every `delta` by name; a scripted spawn seam (`CaseRunner`) delivering recorded chunks; a count floor in the Rust file equal to the cases compared; the vacuous-pass guard (Phase 82 D-05: a self-test that plants a mismatch and watches the comparison fail); `tests/log_oracle/mod.rs` and `window_oracle/mod.rs` style independent oracles that do not call production code. `MANIFEST.json` example: `{ "count": 70, "floor": 70 }`. Argv goldens record argv, full env, redacted log line and streamed line sequence (88 D-14).

### `gamelib-legendary-cli/src/main.rs` `[91]`

**Analog:** `gamelib-launch-cli/src/main.rs` (158 lines; usage at line 18; `flag`/`opt_flag` helpers at 29-50; `ops` and `op <name> <json-args> --user-data <dir>` subcommands; exit 64 for usage, exit 2 for bad input/op error; lossy `args_os` per WR-04, `main` at ~138). It builds its context from `--user-data`, uses `StoreHost::new()`, `SystemClock`, `Shutdown::new()`, and never reads the real profile. Use it as the headless path for README section 4 and for the D-01/D-02 capture runs (scratch config copy passed via `--user-data`).

### `src-tauri/src/legendary_dispatch.rs` `[91 ctx + shims, 91.1 channels]`

**Analog:** `src-tauri/src/humble_dispatch.rs` (module header 1-20 and ctx install; imports at 22-37: `use super::*;`, `OnceLock<Arc<Ctx>>`, `SystemClock`, `FrontendEmitter`, `StoreHost`, `Catalog`). Copy: one `OnceLock` ctx set by `install()` in `run_setup` right after the store host opens; building spawns nothing and waits on nothing; `<op>:not-ready` before install; shell supplies the platform (`cfg!(target_os)` fn at lines ~44-52) and a log sink that writes fixed text only (T-28-04: nothing formats an argument into a log line or error). The `LoginWindowOps` impl wraps the existing `rpc_humble_login_*` functions in `main.rs` (`humble_login_clear_cookies`, `clear_default_data_store_cookies_for_domain`) and `login_window/*`.

**Registration analog:** `src-tauri/src/native_router.rs:379-382` (`pub(crate) const HUMBLE_SLICE`) and `:576-581`:
```rust
invoke.insert("humbleGetGiftedAt", humble_dispatch::get_gifted_at);
```
plus the test at `:1068` (`native_manifest_humble_channels_are_registered_in_the_humble_slice`). Native handlers run the crate op on the blocking pool. Each flipped channel: delete the sidecar `ipc.handle`, delete the zod entry, regenerate `src/common/types/ipc/ipcSchemaSnapshot.json` (83 D-04/D-06/D-07). Epic-only channels (D-22): 9 auth/misc plus 8 EOS; the generic runner-keyed channels stay behind the TS stub (one owner, no per-channel fallback).

### TS shims (install/update to Rust, D-12) `[91]`

**Analog:** `src/backend/launchrust/runner.ts` and `builders.ts`, with `launchrust/__tests__/runner.shims.test.ts` (header: shape and deleting phase pinned by the schedule test; this file pins channel, arguments, and that arguments pass the same zod schema `rustInvokeArgs` the sidecar checks). A shim is one returned typed `requestRustInvoke(RUST_LEGENDARY_*, ...)` call whose arguments are built from the shim's parameters (86 shape rule, `checkShimShape`). Channel constants live in `common/types/sidecarTransport` (`RUST_LAUNCH_RUNNER_CALL` etc.); add `RUST_LEGENDARY_*` there. Deps type `RustInvokeDeps` from `backend/host/rustInvokeDeps`.

### Schedule test `[91 rows, 91.1 rows]`

**Analog:** `src/backend/__tests__/humbleShortcutsShimSchedule.test.ts` (header lines 1-52 define the five shapes: shim, resolver, view, twin, relocated; `deletedBy` from `ALLOWED_DELETED_BY`; discovery in both directions; planted fixtures prove each detector, 82 D-05). Imports (lines 53-75): `assertAtOrAboveFloor`, `checkShimShape`, `findExportedValues`, `findImporters`, `findRustCalls`, `REPO_ROOT`, `walkStripped` from `backend/testUtils/infoPortGate`; `ts` from `typescript`. Rows for 91: install and update shims `deletedBy: 93`; the thin legendary TS stub, the read-only library mirror (a `view` row pinned to Rust by a `vectors` test, D-23), and the sign-in thin handlers (D-25) `deletedBy: 92` or `98` per D-22/D-25; the `umu` shim row deleted by 91/92 (82-STATE-OWNERSHIP). Never lower the floor. Also see `engineWineShimSchedule.test.ts`, `storeMirrorSchedule.test.ts` (mirror rows; `legendaryConfigStore` moves to 92 per D-26).

### `legendary*PortComplete.test.ts` `[91.1]`

**Analog:** `src/backend/__tests__/humblePortComplete.test.ts` (header 1-30; `runSlice(SPEC)` from `backend/testUtils/portSliceGate`; one `describe('<name>PortComplete')` per sub-slice added RED first, then the TS is deleted and it goes green; `noRollbackFlag` describe with a forbidden flag name; walks `tsWalk`, `rustWalk`, `flagWalk` with floors `SCANNED_FILES_FLOOR`, `RUST_FILES_FLOOR`, `BACKEND_FILES_FLOOR`). A slice fails if a deleted TS file comes back, a deleted identifier is named in non-test code, a TS `ipc.handle`/`ipc.on` registers a native channel, or a rollback flag appears. Also `launchPortComplete.test.ts` for the `ManagerHooks`-adjacent case. Forbidden flag: `GAMELIB_LEGENDARY` (no flag, D-13).

### `hooks.rs` `impl ManagerHooks` `[91.1]`

**Analog:** `gamelib-launch/src/hooks.rs:134-` trait (`game_title`, `force_uninstall`, `launch_facts`, `launch`, `sync_saves`, `set_presence`, ...). Futures own their arguments (copy what you need before building the future). Default arms return `Err(HookError("unavailable"))`. The test double `RecordingHooks` (`hooks.rs:321-460`, builder-style `with_*`) is the model for the Rust test fakes. Behavior source: TS `launchrust/funnelHooks.ts:74-100` (`launch_facts` = `getGameInfo()`, `getSettings()` merge, `isNative`, per-game `verboseLogs`, `global` booleans, `cliNoGui`) and TS `games.ts:963-1180` (`LegendaryGame.launch()` order: `launchSettingsFor`, `prepareLaunch` (Rust `prepare::launch`), language, env = process env + `setupWrapperEnvVars` + `setupEnvVars` + known-fix env, `USE_FAKE_EPIC_EXE` branch, ...). Reuse `gamelib-launch` builders for wrappers/env/gamescope. Missing in Rust today per RESEARCH: `getWineFlags`, `isUmuSupported`; port them with goldens.

### `auth.rs` sign-in/out `[91.1]`

**Analog (behavior):** `src/backend/storeManagers/legendary/user.ts` (read in full by research). Sequence to pin with a golden of call order plus log lines (D-10): `legendary auth --delete` (abort id `legendary-logout`, a failure logged `Failed to logout:` but the wipe continues), `clearEpicStorage` (load `EPIC_LOGIN_ORIGIN`, log counts only), `clearEpicCookies` (macOS no-window label else hidden window at `COOKIE_HANDLE_ORIGIN`, closed in `finally`; per-host census before/after; the only fatal step), then unconditionally `userInfo` delete, `clearCache('legendary')`, `legendary cleanup`, delete `expired`, `noteSignedOut`; rethrow fatal unless abort. Constants verbatim (user.ts:43, 61, 76, 100-111): `EPIC_LOGIN_ORIGIN = 'https://www.epicgames.com/id/login?responseType=code'`, `EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL = 'epic-cookie-clear-no-window'`, `COOKIE_HANDLE_ORIGIN = 'https://gamelib.invalid/'`, hosts `epicgames.com fortnite.com unrealengine.com twinmotion.com metahuman.com`. Keep one host list shared with `main.rs` `EPIC_COOKIE_DOMAINS` (paired list, never a third copy).

**Analog (Rust shape):** trait-over-shell seam as in `gamelib-humble`'s `HumbleUi`/`HumbleSecretSource` (a Tauri-free trait in the crate, impl in the shell). Tests port from `legendary/__tests__/{epicCookieCensus,epicLogoutDomains,expiryProbe,user}.test.ts`. Thin TS handlers for `login`/`logoutLegendary` call a Rust shim then `noteSignInSucceeded`/`noteSignedOut` (D-25).

### Epic status `major_outage` rule `[91]`

**Analog:** `gamelib-launch/src/prepare/epic.rs` and `tests/golden_*` replay for `golden/epic_status/` (`cases.json`, `expected/`, `MANIFEST.json`, `deltas.json`). Add a case for `major_outage` and a `deltas.json` key (e.g. `epic-status-major-outage-is-offline`) with the same prose shape as `epic-status-unlisted-service-is-unknown`. Folded todo 2 already landed (quick 261128-twz); do not replan it. Close folded todo 1 in `.planning/todos/` (move to completed).

### Per-game settings merge (D-24) `[91.1]`

**Analog:** `gamelib-engine/src/config` (`global_settings`, `read_stored_game_config`) and TS `game_config.ts:137-260` (`getSettings`, `getFactoryDefaults`). Golden-pin against the TS first; port as the first 91.1 plan.

## Shared Patterns

### Spawn and shutdown contract
**Source:** CLAUDE.md Conventions (Rust row), `gamelib-proc` (`spawn_helper_tokio`, `spawn_game_tracked`, `kill_tree::kill_game_tree`), `gamelib-launch::dispatch` `guarded` wrapper.
**Apply to:** every runner command, `watcher.rs`, the stub-binary tests. `SpawnClass::Helper` for runner commands, `Game` only for `legendary launch`; hold a `gamelib_core::shutdown::global()` Registrant for in-flight work; exit work fits `ExitBudget::DEFAULT`; bound boot work; never `PR_SET_PDEATHSIG`, never a hand-rolled kill. Load `Skill("gamelib-conventions")` before planning.

### Fixed-text errors and logs
**Source:** `gamelib-launch/src/lib.rs:120-124` (`format!("{op}:bad-args")`), `golden/epic_status/deltas.json` (`epic-status-log-fixed-text`).
**Apply to:** every op and log line. A gamelib.log line is fixed text; never a URL, query, token, transport message, or JS-style error text. Reduce paths to file names (`general-log-paths-and-env-reduced` delta).

### Golden plus deltas discipline
**Source:** `gamelib-launch/tests/fixtures/golden/*/deltas.json`, `golden_runner.rs` header.
**Apply to:** every Rust replay. Record from the TS first; a golden diff never mixes a port with a fix (D-15); each deliberate delta (status `major_outage`, move-delete via safety) is a named `deltas.json` entry and the replay says it is under that delta; counts are floored in both `MANIFEST.json` and the Rust test.

### Fake-HOME isolation
**Source:** `createFakeHomeProfile()` (`backend/testUtils/fakeHomeProfile`), used by the Humble oracle.
**Apply to:** every TS oracle and any TS test that spawns. D-01/D-02 captures are the one named real-profile arm (scratch copy of `legendaryConfig` in the scratchpad, passed through legendary's config-path env; the real one is never written).

### Todo files
**Source:** CLAUDE.md Conventions row 1.
**Apply to:** every quirk filed under D-15 and D-30: carry `severity:`, `platform:`, `ready:` bare, lowercase, in that order, in `.planning/todos/pending/` (the `/gsd-add-todo` template omits them). Never widen the gate vocabulary.

### UAT file shape
**Source:** CLAUDE.md Conventions row 5.
**Apply to:** `91-HUMAN-UAT.md`: `### N.` heading at column 0, `expected:` inline, `result:` opening with a bare or bracketed status word, prose after never before. Owed items (D-32) get `result: [owed] ...`. Offline steps: network off only for the action (off, act, on, report).

### `<verify>` blocks
**Source:** CLAUDE.md Conventions row 6.
**Apply to:** every plan task: `npx prettier --check <exact paths>` after `--file-info`; fixture dirs, `.planning/`, `public/locales/` are prettier-ignored, so say so and omit rather than carry a vacuous green.

### Port-complete deletion gates
**Source:** `humblePortComplete.test.ts`, `portSliceGate` helpers.
**Apply to:** the last 91.1 plans. The phase's last plan leaves no TS or registration for ported modules except the D-12 shims, the D-22 stub, and the `ManagerHooks` channel (D-20).

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| Transcript capture tool (records legendary stdout/stderr chunks with stream and boundary from a real run against a scratch config) | test util | streaming | `humbleOracle/wireRecorder.ts` records HTTP, not child-process chunks; closest is the `call_runner` observer (`observe: true`) plus `golden_runner.rs`'s chunk fixtures. Plan it as a small new tool. |
| Rust-fed read-only mirror of the Epic library for sync readers (D-23) | view | pub-sub | The 89 D-01 precedent is decided but Phase 89 push plumbing is not built (D-23 says do not depend on it). Closest is the `view` row shape in `humbleShortcutsShimSchedule.test.ts` and the library events (`refreshLibrary`, `pushGameToLibrary`) already emitted. |
| Windows-registry per-game EOS toggle and Linux Wine-prefix lookup goldens | service | file-I/O | No existing registry or prefix-golden analog; D-28 settles it as command sequence and log-line goldens through the stub binary, not a real registry. Reference TS `eos_overlay.ts` and `setup.ts` (Linux pre-launch branch). |

## Metadata

**Analog search scope:** `src-tauri/crates/{gamelib-launch,gamelib-launch-cli,gamelib-humble,gamelib-engine,gamelib-safety,gamelib-steamfiles,gamelib-steampoll}`, `src-tauri/src/{humble_dispatch,native_router,launch_dispatch}.rs`, `src/backend/{testUtils,__tests__,launchrust,storeManagers/legendary}`.
**Files scanned:** about 45 directly read or grepped (heavily excerpted, not exhaustive).
**Pattern extraction date:** 2026-11-28
**Caveats for the planner:** (1) line numbers of `humble_dispatch.rs` and `golden_runner.rs` are approximate where marked `~`; re-grep before quoting. (2) `graphify query` was not run (CLI hook-guard only prompts), so structure was found with `ls`/`grep` over tracked paths. (3) Humble's oracle harness is the closest recorder analog, but the TS-golden recorder for `golden/runner` lives in the 88.2 test tree; grep `golden/runner` in `src/backend/__tests__/tauriShellSource.test.ts` and `launchPortComplete.test.ts` for the consumer side.
