# Phase 95: Steam bridge install - Pattern Map

**Mapped:** 2026-12-08
**Files analyzed:** 22 new/modified file groups
**Analogs found:** 21 / 22 (all analogs verified git-tracked)

Locked: D-01 (all four flows in 95), D-02 (Rust per-game bottle removal modelled on `remove_per_game.rs`, provisioning stays TS `deletedBy: 96`), D-03 (two-step `install` / `install_finish`, Rust never calls TS), D-04 (one live gate, census first). Paths below are relative to the worktree root. `CR` = `src-tauri/crates`.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `CR/gamelib-steambridge/Cargo.toml` | config | n/a | `CR/gamelib-steaminstall/Cargo.toml` | exact |
| `CR/gamelib-steambridge/src/lib.rs`, `ops.rs` (registry + strict dispatch) | service | request-response | `CR/gamelib-steaminstall/src/ops.rs` | exact |
| `.../src/ports.rs` (BridgeCtx ports) | model/ports | request-response | `CR/gamelib-steaminstall/src/ports.rs`, `CR/gamelib-steamlaunch/src/ports.rs` | exact |
| `.../src/install.rs` (`install`, `install_finish`, two-step) | service | event-driven | `CR/gamelib-steaminstall/src/bridge_ops.rs` | role-match |
| `.../src/place.rs`, `originals.rs`, `coverage.rs`, `walk.rs`, `verdict.rs` | utility | file-I/O, transform | `CR/gamelib-scan` + `CR/gamelib-steamlaunch/src/route.rs` (verdict) | role-match |
| `.../src/redist/{run,ledger,lock}.rs` | service | batch, spawn | `CR/gamelib-steaminstall/src/redist.rs` + `bridge_ops.rs` in_flight | role-match |
| `.../src/bottle_remove.rs` (D-02) | service | CRUD (delete) | `CR/gamelib-engine/src/bottles/remove_per_game.rs` | exact |
| `.../src/update.rs`, `verify.rs`, `uninstall.rs` | service | request-response | `CR/gamelib-steaminstall/src/bridge_ops.rs`, `uninstall.rs` | role-match |
| `.../tests/golden_*.rs` + `tests/common/mod.rs` | test | replay | `CR/gamelib-steaminstall/tests/{common/mod.rs,golden_redist.rs}` | exact |
| `.../tests/gate_tags.rs`, `fixtures/golden/<family>/MANIFEST.json` | test | batch | `CR/gamelib-steaminstall/tests/gate_tags.rs` | exact |
| `.../tests/shutdown.rs` (orphan-style) | test | spawn | `gamelib-proc` orphan harness (see No Analog) | partial |
| `CR/gamelib-steambridge-cli/{Cargo.toml,src/main.rs}` | utility | request-response | `CR/gamelib-scan-cli` | exact |
| `CR/gamelib-scan/src/{interface_versions,managed}.rs` | utility | transform | existing `gamelib-scan` readers | exact |
| `src-tauri/src/steambridge_dispatch.rs` + rustInvoke arms | controller | request-response | `src-tauri/src/steaminstall_dispatch.rs` | exact |
| `src/common/types/sidecarTransport.ts` (channels) | config | n/a | `RUST_STEAMINSTALL_*` entries | exact |
| `src/backend/storeManagers/steam/session/bridgeShims.ts` (+ replies narrowers) | service (shim) | request-response | `session/installShims.ts`, `session/installReplies.ts` | exact |
| Relocated TS provisioning prelude (bottle-named file, `deletedBy: 96`) | service | request-response | relocation rows in `steamLaunchShimSchedule.test.ts` | exact |
| TS DRM tail between the two steps (`deletedBy: 97`) | service | event-driven | `bottleInstallRoute.ts:91,189` (`nativeOrphan` two-step) | role-match |
| Schedule edits (retire 29 `deletedBy: 95` rows, add new shim rows) | test | n/a | `src/backend/__tests__/steam{Services,Launch,Lib}ShimSchedule.test.ts` | exact |
| `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` | test | source-text gate | `src/backend/__tests__/steamInstallPortComplete.test.ts` | exact |
| TS golden recorders (`src/backend/testUtils/steamBridgeOracle/`, `__tests__/oracle/steamBridge*.oracle.test.ts`) | test | record | `src/backend/testUtils/steamInstallOracle/` + `__tests__/oracle/steamInstall*.oracle.test.ts` | exact |
| `meta/bridgeCensus.ts` re-point | utility | transform | `gamelib-scan-cli` callers in `meta/` | role-match |
| `.github/workflows/rust-test.yml` | config | n/a | line 143 `-p` list | exact |

## Pattern Assignments

### Crate scaffold: `gamelib-steambridge/Cargo.toml`
**Analog:** `CR/gamelib-steaminstall/Cargo.toml` (lines 1-30). Copy: `rust-version = "1.89"` with its explanatory comment (steamcm/steam-vent needs it), `[lib] path = "src/lib.rs"`, path deps `gamelib-{steamsvc,steamcm,depot,steamlib,steampoll,steamfiles,safety,i18n,core,store}` plus `gamelib-steaminstall`, `gamelib-scan`, `gamelib-engine`, `gamelib-wine`, `gamelib-proc`. The header comment style says "No shell framework ... ports the shell implements; nothing depends on this crate except the shell", and 96's `steamlaunch` is the one allowed reverse dep (research G4). Register in workspace `members`/`[dependencies]` of `src-tauri/Cargo.toml` and in `.github/workflows/rust-test.yml` (line 143 `cargo test -p ...` list, plus the line 70 comment list).

### `ops.rs` dispatch (strict decode, bounded, panic caught)
**Analog:** `CR/gamelib-steaminstall/src/ops.rs` (header lines 1-14, imports 16-30).
- Shell decodes generated Args first, crate decodes again strictly (`deny_unknown_fields`, UTF-16-bounded strings, bounded lists).
- Error words: `<op>:bad-args`, `<op>:unknown-op`, `steambridge:not-ready`, `<op>:panic` (use `catch_unwind` with `AssertUnwindSafe`).
- Ops are synchronous on the rustInvoke worker thread; never log an arg, path or key (T-28-04).
- Compose other crates in process, never via rustInvoke (D-17): `CR/gamelib-steamlaunch/src/prod.rs:216-230`:
```rust
impl InstallOps for SteaminstallOps {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let ctx = gamelib_steaminstall::ctx::current();
        gamelib_steaminstall::ops::dispatch(op, ctx.as_deref(), &(self.settings)(), &wire_args(args))
    }
}
```

### `install.rs`: lease, registrant, shutdown watch, finish owed (D-03)
**Analog:** `CR/gamelib-steaminstall/src/bridge_ops.rs`.
```rust
const SHUTDOWN_NAME: &str = "steam-bridge-depot";                       // line 53
struct InFlight { _watch: ShutdownWatch, _registrant: Registrant }       // 106-110, drop order: watch first
fn in_flight(ctx: &InstallCtx, what: &'static str, app_id: &str, cancel: &CancelToken) -> InFlight {
    let registrant = ctx.shutdown.register(SHUTDOWN_NAME);
    let quit = cancel.clone();
    InFlight { _watch: ShutdownWatch::start_with(ctx, what, app_id, move || quit.cancel()), _registrant: registrant }
}
```
Imports to reuse: `crate::install::{LeaseGuard, ShutdownWatch, USER_INSTALL}`, `crate::job::{...}`, `crate::plan::{assert_numeric_app_id, check_aborted, ...}`. Lease is held for the whole run and released on every exit (T-90.1-52). `BridgeDepotOpts` (lines 56-90, `os: "windows"`, `target_steamapps_dir`, `installdir`, `session_reason`, `old_gid_by_depot`) is the exact depot-leg input; call `download_steam_depots` in process.
**Two-step specifics (no code analog for the owed finish):** `install` returns `{ result, drmPrefetch }` without `done`; hold a `ctx.shutdown.register("steam-bridge-finish-owed")` Registrant in a per-app map until `install_finish` runs (idempotent: second call is a no-op, so exactly one `done` and one toast, research Pitfall 3). Cancel-before-register fix: check abort state before the call and let the op honour a cancel id set pre-registration (Pitfall 4).
**TS side of the two-step:** `src/backend/storeManagers/steam/bottleInstallRoute.ts:91,189` (`if (answer.nativeOrphan) await removeDemotedNativeOrphan(steamGame)`) with the reply field declared at `session/launchReplies.ts:205`. Same idiom: Rust answers, TS finishes the part Rust cannot, narrower in a `*Replies.ts` file fails closed.

### `bottle_remove.rs` (D-02) exact analog `CR/gamelib-engine/src/bottles/remove_per_game.rs`
Order to copy (guard before any spawn, then stop, then capped cxbottle, then guarded delete):
```rust
let request = guard_request(ctx, req, &name, dir.clone());               // 237-239
let check = check_removal(&request, CaseMode::Auto);
if !check.overall.allows() { /* Refused { reason: reason_word(i.reason), other_key } */ }
if item.is_some_and(|i| i.absent) { return Removed }
if !item.is_some_and(|i| i.is_link) {                                    // link: only unlink, never spawn
    let _held = ctx.shutdown.register("engine-bottle-remove");           // line 278
    kill_bottle_wineserver(ctx, &name, &wineserver, &extra_env, Duration::from_millis(KILL_TIMEOUT_MS)).await;
    cxbottle_delete(ctx, &name, bin_dir).await;
}
// then gamelib_safety::remove::remove_tree over a Bottle target, trust root = Bottles root
```
`cxbottle_delete` (lines 200-217): `ProcSpec::new("...-cxbottle-delete", path_join(&[bin_dir,"cxbottle"]))`, `argv = ["--bottle", name, "--delete", "--force"]`, `spec.timeout = Some(CXBOTTLE_DELETE_CAP)`, `ctx.proc.run(spec, None).await`, non-zero is warn-only. Guard request builder lines 163-183: `Target { kind: TargetKind::Bottle, trust_root: Some(bottles_root), .. }`, `known_installs: Option` (absent means refuse), `protected_roots` plus user home. Request struct pattern (lines 49-62): `#[serde(deny_unknown_fields, rename_all = "camelCase")]`, bottle name never an argument. Reuse `engine_bottle_*` helpers (`direct_child_dir`, `kill_bottle_wineserver`, `wineserver_for`) via the engine crate rather than duplicating. A7: the Steam bridge request needs its own request builder (known installs differ) and goldens for a sibling-name prefix and a link.

### Redist runner (`redist/run.rs`, `lock.rs`, `ledger.rs`)
**Analog:** `CR/gamelib-steaminstall/src/redist.rs` (download side, `download_shared_redist_with`, `read_installscript`, `classify_shared_redist`, `SHARED_REDIST_INDEX_FILE`; its header says the cross-call lock stays TS until 95: flip it to a `key -> FIFO mutex`, depot lock before index lock). Spawn through `gamelib-proc` `SpawnClass::Helper` (same seam as `ctx.proc` above), registrant for the installer's whole 300 s run, watch `gamelib_core::shutdown::global().token()`, on cancel `gamelib_proc::kill_tree::terminate_group`; rely on the `displayDriver` ledger marker for the null-display-window repair (Pitfall 7). Wine invocation through `gamelib_wine::wine_cmd::run_wine_command` + `engine_resolve_tool_settings`. Ledger/backup through store host `store_version_gate` / `store_backup_file`. Fix the four shared-redist todos while here (component label via direct `Frontend` call).

### `place.rs` / scans / verdict
- PE import scan, DRM scan: call `gamelib_scan::{scan_steam_api_imports, scan_steam_drm}`; new byte readers (`interface_versions.rs`, `managed.rs`) go in `gamelib-scan` with hostile-byte goldens (bounded readers, results not panics).
- `.bridge` record: `CR/gamelib-steamlaunch/src/ports.rs:438-460` `LaunchStore::bridge_record` / `replace_bridge_record(app_id, Option<Value>) -> Result<bool,String>` (`Ok(false)` = no entry). Write only the `.bridge` sub-record. Schema/parse currently in `CR/gamelib-steamlaunch/src/route.rs`; generated `shim_tables.rs` also moves (steamlaunch then imports from steambridge). Keep every declared key on parse (strict, fail closed) per Pitfall 2.
- `LaunchPaths` lacks the x86 shim path (`builtBridgeShimPath`); the new `BridgeCtx` paths must add it.
- Limits to keep (Pitfall 9): walk depth 4, 512-file cap, symlinks skipped, `.exe`/`.dll` only, resolve-and-relative containment, numeric appId.

### Golden tests (`tests/common/mod.rs`, `golden_*.rs`)
**Analog:** `CR/gamelib-steaminstall/tests/common/mod.rs` (loader and `Scripted`, header 1-27) and `golden_redist.rs` (1-50). Case shape:
```text
{ family, case, tag, platform, seed: { config, library, stores, files },
  steps: [ { op, input, result, rust:[{channel,args,reply|reject}], emits, bus, opens,
             spawns:[{argv,timeoutMs,reply}], files:{created,removed}, atMs } ] }
```
Rules to copy: strict serde model (unknown member fails the load), `<HOME>` token, `BASE_MS = 1_795_521_600_000`, `Scripted::finish` fails on a missing/extra/mismatched call, per-family helpers live in the family's own test file, never `common`. For wine/spawns use the `spawns[].class` (`helper`/`game`) shape from `CR/gamelib-steamlaunch/tests/common/mod.rs` (header lines 1-30), which adds `kills` and `class`. `MANIFEST.json` is `{ "count": N, "floor": N }` (e.g. `gamelib-steaminstall/tests/fixtures/golden/redist/MANIFEST.json` = 25/25); never lower the floor.
**`gate_tags.rs`:** `CR/gamelib-steaminstall/tests/gate_tags.rs` (and the steamlaunch copy, floor logic at lines 103-149, planted guards at 232): a `FAMILIES` const that must name every family directory, `VOCABULARY` read against the TS oracle's `GATE_TAGS`, fail when a family dir lacks `MANIFEST.json`. New crate must include its own families (`place, originals, coverage, walk, launch_exe, verdict, redist_run, install_flow, update_followups, verify, uninstall, bottle_remove`) and carry the 82 D-05 "each check can fail" guards.
**TS recorders:** `src/backend/testUtils/steamInstallOracle/harness.ts` and `src/backend/testUtils/steamLaunchOracle/harness.ts` plus `src/backend/__tests__/oracle/steamInstall*.oracle.test.ts`. Revive the bridge install cases from `ec3deff1f^` `games.test.ts`. Record before porting; run under `createFakeHomeProfile()`.

### `steambridge_dispatch.rs` (shell handlers)
**Analog:** `src-tauri/src/steaminstall_dispatch.rs` (header 1-15, imports 17-39): `install_*` builds one ctx at boot with no I/O, channel before boot answers `<crate>:not-ready`, each handler runs on the rustInvoke worker thread (plain thread, blocking allowed), decodes generated Args then crate decodes strictly, logs channel + outcome word only (T-28-04), and the sidecar-EOF/exit hooks register here. Sibling dispatch files for the same shape: `steamlaunch_dispatch.rs`, `steamlib_dispatch.rs`. Add channel constants beside `RUST_STEAMINSTALL_*` in `src/common/types/sidecarTransport.ts` (and the generated contract).

### TS shim layer `session/bridgeShims.ts` + replies
**Analog:** `src/backend/storeManagers/steam/session/installShims.ts` (header 1-40 states the rule) and `session/installReplies.ts`:
- Each shim is exactly one returned typed `requestRustInvoke(RUST_STEAMBRIDGE_*)` call, no second call, no statement before it, args built only from parameters; answers `Promise<unknown>`; the narrower in `*Replies.ts` fails closed; no timer/handle/work at load.
- Imports: `import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'`, channel constants + `RustInvokeChannel` from `common/types/sidecarTransport`.
- One schedule row each. Row shape (`steamServicesShimSchedule.test.ts:316-324`):
```ts
{ shape: 'shim', name: 'steaminstallSharedRedist', file: `${SESSION_DIR}/installShims.ts`,
  channel: 'RUST_STEAMINSTALL_SHARED_REDIST', why: '...', usedBy: [`${STEAM_DIR}/bridge/sharedRedistInstall.ts`], deletedBy: 95 }
```
New shims: `steambridgePlaceShim`, `steambridgeRedistInstall`, `steambridgeResolveLaunchExe`, `steambridgeRemoveBottle` etc., `usedBy` exactly the 96/97 callers, `deletedBy` 96/97. `shape: 'rust-shim'` rows are in `steamLaunchShimSchedule.test.ts:280-285` (`usedBy: []`, `deletedBy: 98`); reply rows in `REPLY_ROWS` (line ~291). Relocated-file rows (provisioning prelude, `bridgeInstallState` shrink, `ensureBuiltInEngineForInstall` move) use the relocated-row shape documented in `steamLaunchShimSchedule.test.ts` header (lines 1-18: `from`, `why`, `usedBy` exactly, `deletedBy` integer or declared decimal phase). The 29 `deletedBy: 95` rows listed in research are retired in the same plan that deletes their file. Run the raw importer pass first (A4: `parseSharedRedistReply`, `invokeSteamPoll`).

### `steamBridgeInstallPortComplete.test.ts`
**Analog:** `src/backend/__tests__/steamInstallPortComplete.test.ts`. Copy: header paragraph (1-14), `assertAtOrAboveFloor` import from `backend/testUtils/censusFloor`, constants `ROOT/STEAM/CRATE/GOLDEN`, then lists `DELETED_DIRS`, `DELETED_MODULES`, `DELETED_ORACLE_HELPERS`, `DELETED`, `RETIRED_CHANNELS`, `FORBIDDEN` (`{name, re}` with a `quoted()` helper), `KEPT` (crate `Cargo.toml` + every family `MANIFEST.json` + surviving shims, lines 135-176), `SELF = join(__dirname, ...)`, `SCANNED_FILES_FLOOR` (measured then rounded down, never lowered), and the planted empty-walk guard (82 D-05). Deleted-module imports resolved by specifier against the importing file. Wave 0 scaffold: DELETED list empty until the deletion plan, floor and planted guard live from the start. Note `steamInstallPortComplete` KEPT currently lists `updateBridge.ts`, `uninstallBridge.ts`, `sharedRedistLocks.ts`, `installFlight.ts`: the 95 deletion plan must amend that KEPT list (remove 95's, keep `installFlight.ts`).

### `gamelib-steambridge-cli` and census
**Analog:** `CR/gamelib-scan-cli` (`Cargo.toml`: `[[bin]] name/path src/main.rs`, deps = the lib + `serde_json`, dev-dep `tempfile`, `[lints.clippy] dbg_macro/todo = "deny"`, `rust-version = "1.77.2"` unless it needs the heavy deps; if it depends on the steambridge lib use `1.89`). Fixed-argv CLI that `meta/bridgeCensus.ts` spawns under `createFakeHomeProfile()`; the real-profile census arm must be a named, justified arm in that file (conventions row 2). Keep `drm/drmTrace` (97).

## Shared Patterns

### Spawn + shutdown contract (all Rust spawns: redist, wineserver stop, cxbottle)
**Source:** `remove_per_game.rs:200-217, 276-290` and `bridge_ops.rs:52-117`. Spawn only via the `ctx.proc` (`gamelib-proc`) seam with `ProcSpec::new(name, bin)`, `argv`, `timeout`; hold `ctx.shutdown.register(name)` for the span; never `PR_SET_PDEATHSIG`, never hand-rolled kill (`terminate_group`). Exit work within `ExitBudget::DEFAULT`.

### Guarded deletion
**Source:** `gamelib_safety::remove::{check_removal, remove_tree}` as in `remove_per_game.rs:29-30, 237-262`. Applies to bottle removal and the legacy shared-bottle uninstall (install root + ACF).

### Strict decode and secret hygiene
**Source:** `ops.rs` header (steaminstall) and `bridge_ops.rs` header (last paragraph): log app and depot ids, counts, statuses only; keys, tokens, request codes never leave Rust (T-90-49, T-28-04).

### Schedule/gate discipline (TS)
Every surviving TS shim or relocated file is a schedule row (`steam{Services,Launch,Lib}ShimSchedule.test.ts`) with exact `usedBy` and a `deletedBy`; every deleted file is in `steamBridgeInstallPortComplete.test.ts` DELETED. Per the CLAUDE.md conventions: task `<verify>` blocks run `npx prettier --check` over exact paths (after `--file-info`); `.planning/**` is ignored so omit it there; Rust-side tests under `createFakeHomeProfile()` for any spawn in `src/`/`meta/`; `pnpm planning-gates` for any todo changes (new/closed todos carry `severity:`, `platform:`, `ready:`).

### Three-OS CI
Logic platform-neutral with a `platform` input (goldens `platform: darwin`); real-spawn adapters gated; typed "not supported" off macOS. Add both new crates to `rust-test.yml` `-p` list (line 143) and the line 70 comment.

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| Owed-finish registrant map (`install_finish` pairing in `install.rs`) | service | event-driven | No existing Rust op holds a registrant across two separate rustInvoke calls; compose from `InFlight` (bridge_ops.rs) + the TS `nativeOrphan` idiom. |
| `tests/shutdown.rs` (cancelled redist leaves no child, displayDriver repaired next run) | test | spawn | Mechanism-only orphan harness lives in `gamelib-proc` (`cargo test -p gamelib-proc`); not opened this session. Planner/executor should read it before writing this test (A2 also unverified: that `gamelib-wine` covers reg add/query and wineserver -k). |
| Unreal-layout / runtime-loaded walk, Mono managed scan in Rust | utility | transform | Pure ports of `shimPlacement.ts`, `managedImports.ts`; only the PE scanner API (`gamelib-scan`) is the analog. |

## Metadata

**Analog search scope:** `src-tauri/crates/{gamelib-steaminstall,gamelib-steamlaunch,gamelib-engine,gamelib-scan-cli}`, `src-tauri/src/*_dispatch.rs`, `src/backend/__tests__`, `src/backend/storeManagers/steam/session`, `src/backend/testUtils`
**Files read:** about 14 (several partially); all named analogs confirmed with `git ls-files`
**Not read in detail:** `gamelib-steamlaunch/src/route.rs`, `gamelib-proc` harness, `gamelib-wine` wine_cmd, TS bridge sources (research lists them with line counts)
**Pattern extraction date:** 2026-12-08
