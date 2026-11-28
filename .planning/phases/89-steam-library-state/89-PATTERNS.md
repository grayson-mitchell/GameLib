# Phase 89: Steam library state - Pattern Map

**Mapped:** 2026-11-28
**Files analyzed:** 22 (new or modified groups; deletions listed separately)
**Analogs found:** 20 / 22 (all analog paths verified git-tracked)

Authority: `89-CONTEXT.md` D-26..D-29 supersede D-03/D-04/D-06/D-11 where they differ. Rust owns the in-flight flags (TS keeps the three promise tables), two ack-less one-way frames survive, `steam_metadata` mirror row moves to 97 and `macArchStore` to 92, and only Rust poll statuses use the run ledger. All line numbers are as read on 2026-11-28; re-grep at plan time (the tree moves).

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src-tauri/crates/gamelib-steamlib/Cargo.toml` | config | n/a | `src-tauri/crates/gamelib-steampoll/Cargo.toml` | exact |
| `.../gamelib-steamlib/src/lib.rs` (Owner, OPS table, design record) | service (state owner) | CRUD + event-driven | `gamelib-store/src/host.rs` (`Store::apply_inner`) + `gamelib-steampoll/src/dispatch.rs` | role-match |
| `.../src/entry.rs`, `groups.rs` (ordered-Json field-group ops) | model | CRUD | `gamelib-store/src/json.rs` (`Obj::insert_js`) | exact (API) |
| `.../src/persist.rs` (coalesce, Immediate class, Registrant) | service | batch / file-I/O | `gamelib-info/src/cache_view.rs` `CacheView::set` + `gamelib-proc/src/spec.rs:308` Registrant | role-match |
| `.../src/mirror.rs` (rev frames, bounded writer queue) | service | pub-sub | `src-tauri/src/engine_dispatch.rs:189` `send_frame_to_sidecar` + `host.rs` rev-under-lock | role-match |
| `.../src/runs.rs`, `session.rs`, `updates.rs`, `reconcile.rs`, `mac_arch.rs` | service | event-driven / transform | `gamelib-steampoll/src/{effects,install_loop,mac_arch,update}.rs` | role-match |
| `.../gamelib-steamlib/tests/golden_*.rs` + `fixtures/golden/<slice>/` | test | replay | `gamelib-humble/tests/fixtures/golden/adapter/*` (+ MANIFEST) | exact |
| `gamelib-steampoll/src/host.rs` (`StateSink` replaces `state_event`) | config / trait | request-response | same file `PollHost` (lines 27-35) | exact |
| `gamelib-steampoll/src/{effects,events,dispatch,registry}.rs` (modified) | service | event-driven | themselves | exact |
| `src-tauri/src/steampoll_dispatch.rs` (modified: delete ack plumbing, add shell steamlib host) | controller (shell dispatch) | request-response | same file `ShellPollHost` (lines 393-430) | exact |
| `src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts` | store (read-only view) | pub-sub | `src/backend/enginewine/selectionView.ts` | exact |
| `src/backend/storeManagers/steam/mirror/*Shims.ts` (typed `rustInvoke` write shims) | utility (shim) | request-response | `src/backend/enginewine/bottles.ts` shims (rows in `engineWineShimSchedule.test.ts` 387-489) | exact |
| `src/common/types/ipc/sidecarInternal.ts` (new frame schemas) | config (schema) | pub-sub | same file `engineSelectionChanged` (lines 226-229, 423, 443) | exact |
| `src/backend/storeManagers/steam/gameSessionState.ts` (modified) | service | request-response | itself, `MirroredInFlightMap` lines 112-175, factory 197-213 | exact |
| `src/backend/testUtils/steamLibOracle/harness.ts` + recorder tests | test utility | file-I/O record/compare | `src/backend/testUtils/humbleOracle/harness.ts` | exact |
| `src/backend/__tests__/steamLibPortComplete.test.ts` | test (gate) | batch scan | `src/backend/__tests__/steamPollsPortComplete.test.ts` | exact |
| `src/backend/__tests__/steamLibShimSchedule.test.ts` | test (gate) | batch scan | `src/backend/__tests__/engineWineShimSchedule.test.ts` | exact |
| `src/backend/__tests__/storeMirrorSchedule.test.ts` (modified) | test (gate) | batch | itself, lines 96-110 | exact |
| `.planning/phases/82-.../82-STATE-OWNERSHIP.md` (amend) | doc | n/a | prior amendments cited in `storeMirrorSchedule.test.ts` header 21-29 | exact |
| `.github/workflows/rust-test.yml`, `cargoFeatures.test.ts`, `src-tauri/Cargo.toml` (modified) | config | n/a | `src-tauri/crates/README.md` s1 + s8 recipe | exact |
| `gamelib-steampoll/tests/{running,acf_copies_security}.rs` (add D-07 cases) | test | request-response | same files | exact |
| `src/backend/storeManagers/steam/library/*`, `updateDetection.ts`, `macArch.ts` (modified into shims) | service | request-response | `src/backend/enginewine/*` shim files | role-match |

## Pattern Assignments

### `gamelib-steamlib/Cargo.toml` (config)
**Analog:** `src-tauri/crates/gamelib-steampoll/Cargo.toml` lines 1-12 and 38-50.
```toml
[package]
name = "gamelib-steamlib"
version = "0.1.0"
edition = "2021"
rust-version = "1.77.2"
publish = false
[lib]
path = "src/lib.rs"
[dependencies]
gamelib-core = { path = "../gamelib-core" }
tokio = { version = "1", features = ["rt-multi-thread", "sync", "time", "macros"] }
tokio-util = "0.7"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
[dev-dependencies]
tempfile = "3"
tokio = { version = "1", features = ["test-util"] }
[lints.clippy]
dbg_macro = "deny"
todo = "deny"
```
Add path deps `gamelib-store`, `gamelib-info` (CacheView, one-way), `gamelib-steampoll` (the sink trait lives there; steamlib implements it, never the reverse), `gamelib-steamfiles` if reconcile needs it. No `-cli` (research A9). Tauri-free (README s1). MSRV 1.77.2: no `LazyLock`, no `Option::is_none_or`. Same commit: `EXPECTED_LOCKFILE_CRATE_NAMES` in `cargoFeatures.test.ts`, `-p gamelib-steamlib` in `.github/workflows/rust-test.yml` (README s8 explicit `-p` list), workspace members in `src-tauri/Cargo.toml`.

### `gamelib-steamlib/src/lib.rs` Owner (service, CRUD + event-driven)
**Analog:** `gamelib-store/src/host.rs` lines 375-395 (ordered effect queue under the lock; read with `sed -n 375,395p`).
```rust
if let Err(e) = self.persist(&mut st) {
    st.view = previous;
    return Err(ApplyError::Io(e.kind()));
}
st.rev += 1;
let rev = st.rev;
// Still under the store's lock: the next writer cannot get a rev, or queue, before this.
if self.dispatch.listening() {
    self.dispatch.enqueue(self.id, StoreChange { store: self.key.clone(), rev, op: OpSummary::of(&op), origin, value: written_value(&op) });
}
```
Copy: `Arc<Mutex<State>>`; mutate, bump `rev`, append effects to a queue while holding the lock; drain after unlock. Never write the sidecar pipe or fsync under the lock (research Pattern 1, Pitfall 7). Dispatch table style: `gamelib-steampoll/src/dispatch.rs` (op-name list at line ~49, match arm at ~474 `"steampoll_native_in_flight" => {`). The new ops (`steamlib_snapshot`, `_apply_refresh`, `_apply_enrichment`, `_install_set/_clear`, `_resume`, `_mac_arch`, `_reconcile`, `_uninstall_observe`, `_session_native`, `_update_*`) follow that table. Rewrite the stale R1-R7 design record at `gamelib-steampoll/src/lib.rs` into the steamlib `lib.rs` header.

### `entry.rs` / `groups.rs` (model, ordered Json)
**Analog:** `gamelib-store/src/json.rs` lines 25-36 and 77-90 (`Json` enum, `Obj(IndexMap)`, `insert_js`).
```rust
// An existing key keeps its place and takes the new value; a new key goes last.
pub fn insert_js(&mut self, key: impl Into<String>, value: Json) -> Option<Json> {
    let key = key.into();
    if let Some(slot) = self.0.get_mut(&key) { return Some(std::mem::replace(slot, value)); }
```
Do NOT hold entries as `serde_json::Value` or a serde struct (no `preserve_order`; breadcrumb order `steamResumePending`, `steamResumeTargetSteamappsDir`, `steamResumeInstalldir`, `steamResumeInstalledAtStart` is not alphabetical). Strip on write: `gamelib_store::migrate::strip::strip(node, value, opts)` (`strip.rs:202`), schema in `schemas.json`. Size text: `gamelib_steampoll` `format_file_size`. Group table (D-10) is in `89-RESEARCH.md` "D-10": install / resume / owner_meta / mac_arch; each op writes only its group's keys; test with a "touches nothing else" property per group. Example of an ordered edit is in RESEARCH "Ordered entry edit".

### `persist.rs` (service, batch file-I/O)
**Analog:** `gamelib-info/src/cache_view.rs` lines 179-195.
```rust
pub fn set(&self, key: &str, value: Json) -> io::Result<()> {
    if self.store.read_only().is_some() { return Ok(()); }
    let stamp = Json::Str(js_date_string(self.clock.now_ms() as i64));
    self.store.set(key, value)?;
    self.store.set(&timestamp_key(key), stamp)
}
```
Copy: persist via `CacheView::set("games", ...)` so `__timestamp.games` and the envelope are byte-identical; add a `STEAM_LIBRARY` `CacheParams` const (no lifespan, `InvalidateCheck::Never`). Shutdown: `gamelib_core::shutdown::global().register(label)` held for in-flight flush (pattern at `gamelib-proc/src/spec.rs:308`: `let _registrant = gamelib_core::shutdown::global().register(spec.label);`), flush inside `ExitBudget::DEFAULT`. 300 ms trailing, 2 s cap, `Immediate` class for `markStarted` only (research D-12). Failed write keeps dirty flag, one log line per error kind. Read-only store: serve from memory, never write.

### `mirror.rs` + shell frame sender (pub-sub)
**Analog:** `src-tauri/src/engine_dispatch.rs` lines 189-199.
```rust
pub(crate) fn send_frame_to_sidecar(channel: &str, args: Vec<Value>) {
    let Some(state) = store_dispatch::sidecar_state() else { return; };
    let frame = SidecarRpcRequest { id: state.next_id(), kind: "send", channel: channel.to_string(), args };
    let _ = state.write_frame(&frame);
}
```
Copy for `steamLibraryChanged`, `steamAdoptionState`, `steamMacArchVerdict` (all shell-originated, ack-less). A frame sent before the sidecar exists is silently dropped, so add the boot pull `steamlib_snapshot` (5 s bound) plus a full-snapshot frame on READY (research Headline 9). Writes go through a bounded writer queue off the lock; overflow marks dirty and resends a full snapshot (B/WR-01 lesson). Inject the sender as a closure/trait (the `send_to_sidecar` seam at `engine_dispatch.rs:~180`) so the crate stays Tauri-free.

### `gamelib-steampoll/src/host.rs` StateSink (trait)
**Analog:** same file lines 27-35.
```rust
pub trait PollHost: Send + Sync + 'static {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>);
    fn notify(&self, n: Notification);
    /// Send a state event to the sidecar and wait for its ack (D-05).
    fn state_event(&self, ev: StateEvent) -> BoxFuture<AckReply>;   // <- replaced by StateSink::apply
    fn bridge_helper_path(&self) -> Option<PathBuf>;
    fn shell_pid(&self) -> u32;
}
```
Replace `state_event`/`AckReply` with `StateSink::apply(&self, ev) -> BoxFuture<ApplyOutcome>`; keep `Effect::Transition { event, then }` and `Continuation::resolve(&ApplyOutcome)` so the 29 recorded timelines keep shape (RESEARCH Pattern 2 and "Code Examples"). Keep the D-05 order: state applied and `pushGameToLibrary` emitted before `gameStatusUpdate` and the notification. Delete: `outbox.rs`, `tests/outbox.rs`, `AckReply`, `seq`, `ACK_TIMEOUT_MS`, `RETRY_FLUSH_INTERVAL_MS`, `registry.next_event_seq`, the `steampoll_native_in_flight` op (dispatch.rs:49, 474), fixture `state-events.json` and its `contracts.rs` test, timelines `ack-timeout-emits-anyway` and `sidecar-not-ready-latest-wins` and their DV-80-01 rows in `tests/fixtures/divergences.json`. Test seam: `testing` feature `RecordingHost` (13 Rust test files use `AckMode`/`state_event`).

### `src-tauri/src/steampoll_dispatch.rs` (shell, modified)
**Analog:** itself, `ShellPollHost` lines 393-430 (`emit_frontend` via `TauriFrontendEmitter`, `notify` on a spawned thread). Keep those two methods; delete `SIDECAR_READY` (161), `mark_sidecar_ready`, the bodies of `on_sidecar_ready_steampoll` (211) and `on_sidecar_eof_steampoll` (278), `run_outbox_retry_loop`, `start_outbox_retry`, `RETRY_STOP`, `STEAMPOLL_SIDECAR`, `STATE_EVENT_INVOKE_BOUND`, `STATE_EVENT_MIN_WRITE_LEFT`, `ShellPollHost::state_event` (421) and test `state_event_invoke_settles_before_the_crate_ack_timer` (701); rewrite the source-text gates in `tauriShellSource.test.ts` that pin them. Add the steamlib host construction beside it.

### `SteamLibraryMirror.ts` (read-only view)
**Analog:** `src/backend/enginewine/selectionView.ts` lines 23-60.
```ts
const selections = new Map<string, EngineSelection>()
export const engineSelectionView = {
  get(key) { return selections.get(key) },
  apply(key, selection) { if (selection === null) selections.delete(key); else selections.set(key, selection) },
  reset() { selections.clear() }
}
export function registerEngineSelectionView(ipc: Pick<IpcRegistry, 'on'>): void {
  ipc.on('engineSelectionChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.engineSelectionChanged.safeParse(args)
    if (!parsed.success) return
    const [{ key, selection }] = parsed.data
    engineSelectionView.apply(key, selection)
  })
}
```
Copy: module-level Map, no timer or handle at load (sidecar exit contract), `apply` is "Rust's answer, applied", `reset()` for tests, `register*` installs the one `ipc.on` listener and re-validates the frame (drop on parse failure). Add what selectionView lacks: per-entry `rev` guard with tombstones (`MirrorCell` rule "rev only rises", `src/backend/stores/mirrorCell.ts`; RESEARCH "Mirror guard (TS)" snippet), and a `ReadonlyMap` read surface plus internal `applyFrame`. Vector test shape: `src/backend/enginewine/__tests__/selectionView.test.ts`. The 67 tests that seed `library.set(...)` move to one test helper.

### TS write shims (`steam/mirror/*`) (utility, request-response)
**Analog:** shim rows `prepareBottleForEngine` .. `clearEngineSelection` in `engineWineShimSchedule.test.ts` 387-489 and their files `src/backend/enginewine/bottles.ts` (one returned typed `requestRustInvoke` call whose args are built from the shim's params; `checkShimShape` enforces it). Per D-02 each shim applies the Rust reply `{ rev, entry|null }` to the mirror before resolving; to satisfy `checkShimShape` keep the apply in a thin wrapper around the single typed call, or register the shape as `resolver` (const gathers then one returned call, rows 709-733). Channels are `RUST_STEAMLIB_*` constants; extend `CHANNEL_PREFIXES` (test line 69-75) in the new schedule test. Never `await` a Rust call inside the single-flight guard (Pitfall 1).

### `sidecarInternal.ts` (schema)
**Analog:** same file lines 226-229, 423, 443.
```ts
const engineSelectionChanged = z.strictObject({ key: nonEmptyString(256), selection: engineSelectionWire.nullable() })
...
engineSelectionChanged: z.tuple([engineSelectionChanged]),   // Shell-originated ... Never renderer-reachable.
...
engineSelectionChanged: 'shell',                              // caller map
```
Add `steamLibraryChanged`, `steamAdoptionState`, `steamMacArchVerdict` the same way (strict, bounded arrays, `'shell'` caller). Remove the `steamPollStateEvent` schema, caller entry (line 441) and type (449). D-19: native channels have no zod entry; Rust serde struct is the schema; regenerate with `pnpm gen:ipc-contract`, verify `pnpm check:ipc-contract`.

### `gameSessionState.ts` (modified)
**Analog:** itself. Replace `MirroredInFlightMap` (112-175; serialised `tail` promise chain pushing `RUST_STEAMPOLL_NATIVE_IN_FLIGHT`) with a plain `Map<string, NativeInstallEntry>` (TS join-handle table, kept per D-26) plus a token shim `steamlib_session_native({appId, token, op: begin|end|aborted})` using a per-boot monotonic counter; Rust ignores an older `begin` and a non-current `end`. Factory lines 197-213 keep `bridgeLaunchesInFlight`/`bridgeLaunchBottles` (TS survivors, schedule rows deleted 96) and route `bridgeFailedThisSession` to Rust-owned set + mirror read. Pin with a scripted out-of-order case (C-WR-06 shape).

### `steamLibOracle/harness.ts` (+ recorders) (test utility)
**Analog:** `src/backend/testUtils/humbleOracle/harness.ts` (exports: `writeOrCompareGolden` 279, `syncManifest` 334, `assertManifest` 363, `expectEmptyCasesToFail` 390, `recordDelta` 403, `PINNED_NOW_MS` 61, `withHumbleOracleProfile` 97, `snapshotHumbleState` 215). Copy: env switch `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes, default compares; every case runs on `createFakeHomeProfile()` (`backend/testUtils/fakeHomeProfile`), `createFakeClock` (`backend/testUtils/fakeClock`), `TZ=UTC`, floors via `assertAtOrAboveFloor` (`backend/testUtils/censusFloor`), no module mocks. Output: `src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/<slice>/<case>.json` + `MANIFEST.json {count, floor}` + optional `deltas.json`. Record per step: op/event, entry after, ordered emits, and file bytes after flush. Assert entries and emits, never an `applied` flag (80 IN-05). Ten case families and their 90.2 gate-item tags are in RESEARCH "D-17: golden design". Starting fixtures: `gamelib-steampoll/tests/fixtures/expected-ts/*.json`, `state-events.json`, existing `steamPollStateEventParity.test.ts`. The 88 oracle analogs the research names (`src/backend/__tests__/oracle/oracleCommon.ts`, `testUtils/launchOracle/*`) exist; the Humble harness is the closer shape for a state owner. Rust replay in `tests/golden_*.rs` with a count floor beside it (as `gamelib-humble/tests/fixtures/golden/adapter/MANIFEST.json`).

### `steamLibPortComplete.test.ts` (gate)
**Analog:** `src/backend/__tests__/steamPollsPortComplete.test.ts` lines 1-80: `DELETED` path list, `FORBIDDEN` identifier list, `KEPT` list, `walk`, `stripComments`, `SCANNED_FILES_FLOOR = 500` ("Never lower"), `SELF` excluded. Fill: DELETED = `sidecar/steamPollEventRegistration.ts`, its 2 tests, `steamPollStateEventParity.test.ts`, `library/localLibrary.ts`; FORBIDDEN = `steamPollStateEvent`, `registerSteamPollEventFlows`, `PollAckReply`, `MirroredInFlightMap`, `RUST_STEAMPOLL_NATIVE_IN_FLIGHT`, `AckReply`, `Outbox`, `ACK_TIMEOUT_MS`, later `macArchCheckNeeded`, `applyRustRefreshResult` overlay helpers (RESEARCH "Delete gates by sub-slice"). Add RED first (Wave 0). Keep the existing `GAMELIB_STEAM_POLLS` entry in the Phase 80 gate (line 39). Siblings for shape variety: `launchPortComplete.test.ts`, `humblePortComplete.test.ts`.

### `steamLibShimSchedule.test.ts` (gate)
**Analog:** `src/backend/__tests__/engineWineShimSchedule.test.ts`: `ScheduleRow` interface (77-98: name, file, channel, vectors, wiring, callers, deletedBy), `SHIM_DIRS` (67), `CHANNEL_PREFIXES` (69-75), per-file importer constants (e.g. `BOTTLES_SHIM_IMPORTERS` 219), `SCHEDULE` rows, view row shape (`engineSelectionView`, lines 683-703, `shape: 'view'`, `vectors`, `wiring: ['registerEngineSelectionView']`, `deletedBy: 96`). Imports from `backend/testUtils/infoPortGate` (`checkShimShape`, `findExportedValues`, `findImporters`, `findRustCalls`, `walkStripped`). Rows for 89: the mirror (view, deletedBy 90), each write shim (90), two bridge tables (96), `nativeInstallsInFlight` table (90), the two one-way frame listeners (90), poll-control shims `installPolling`/`uninstallPolling`/`runningPoll`/`rustSteamPoll` (90). Commit each row in the plan that creates the survivor; discovery runs both directions, so a missing row fails. Floor 400 files (never lower).

### `storeMirrorSchedule.test.ts` (modified) and `82-STATE-OWNERSHIP.md`
**Analog:** `storeMirrorSchedule.test.ts` lines 96-110: `macArchStore: 89` -> 92, `steam_metadata: 89` -> 97 (D-28); `steam_library`, `steam_sync` rows deleted in 89 (add to a `DELETED_IN_PHASE_89` set modelled on `DELETED_IN_PHASE_86/87`, lines 53-78, until `CURRENT_PHASE` moves). Header gets an "Amended 2026-11-28 (Phase 89 ..., D-28)" paragraph in the style of lines 21-29. Amend `82-STATE-OWNERSHIP.md` in the same commit (the test cross-reads it, lines 41-43): the four rows, the new D-01 mirror row (deleted 90), update-state cache split from `steam-install-runtime`. Also drop rows from `src/backend/stores/__tests__/fixtures/registeredStores.json` for deleted mirrors.

### D-07 added test cases (`gamelib-steampoll/tests/acf_copies_security.rs`, `tests/running.rs`)
**Analog:** same files. Existing named tests to mirror: `keeps_shared_dir_when_other_installdir_is_nested`, `refuses_nested_installdir_and_keeps_shared_parent`, `..._has_trailing_dot_or_space` (`#[cfg(windows)]`), `removes_dir_when_other_installdir_is_a_different_folder`, and `start_racing_stop_on_other_threads_never_orphans_a_poller` (`running.rs:352-410`, the real A-WR-02 test; CONTEXT's `install_loop.rs` barrier reference is wrong). Add (test-first, no production change): case-differing spelling per OS, `Studio.`/`Studio ` distinct on unix, NUL and ADS `Studio:stream`, `Studio/./GameB`. File todos (three triage keys in order `severity:`, `platform:`, `ready:`): A-IN-01 `remove_file`, A-IN-02, A-IN-04, A-IN-05, IN-03, plus the macOS NFC/NFD IN-04 (`severity: medium`, `platform: macos`, `ready: code`).

## Shared Patterns

### Rust shutdown contract (D-21)
**Source:** `gamelib-proc/src/spec.rs:308` and `README.md` s2c. **Apply to:** `persist.rs`, `reconcile.rs`, any spawn. Hold `gamelib_core::shutdown::global().register(label)` for in-flight flush/reconcile; spawns only via `gamelib-proc` (`SpawnClass::Helper`); exit work fits `ExitBudget::DEFAULT` (5 s); boot bounds: snapshot pull 5 s, reconcile 10 s, add a unit test asserting both. Load `Skill("gamelib-conventions")` before planning.

### Fake-HOME isolation (D-22)
**Source:** `backend/testUtils/fakeHomeProfile` `createFakeHomeProfile()`; Rust side `gamelib-testutil::FakeHome`. **Apply to:** every recorder and any test that spawns. Name and justify any real-profile arm.

### Schedule-row discipline
**Source:** `engineWineShimSchedule.test.ts` header 1-38. **Apply to:** every mirror, shim, join table and surviving listener: one row with `deletedBy` in the same commit as the file. 87 rows are intra-phase; 89 rows use 90, 96, 97 as appropriate; integers 87..99 or declared decimals (read from ROADMAP `### Phase N.M:` headings).

### Logging
Counts, appIds and kinds only; never paths, titles, args (T-28-04). One log line per (appId, kind) for dropped writes (D-08). Strings: truncate to 4096 UTF-16 units, never reject (Pitfall 9).

### Verify blocks (CLAUDE.md convention 6)
Each task's `<verify>` runs `npx prettier --check` over the exact written paths, after `--file-info`; omit for `.planning`/`public/locales` (prettier-ignored). Rust gate list: `cargo test -p gamelib-steamlib -p gamelib-steampoll`, `cargo test --bin gamelib-shell`, `pnpm check:ipc-contract`, `pnpm planning-gates`.

### Quirk handling (D-20)
Copy for parity, file each as a todo; never fold a golden diff and a fix. Known copies listed in RESEARCH D-12 "Quirks" (push without persist at sites 2, 10b, 12; `getFileSize` throw vs coerce-to-0; `install_size` formatted string and `''` for a bridge mark) and D-13 flag (boot does not run `refreshInstallState` today; record as filed delta).

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `gamelib-steamlib/src/runs.rs` (run-token ledger, rank order) | service | event-driven | No forward-only ledger exists; use `Slot.gen`/`PollGuard.id` in `gamelib-steampoll/src/{install_loop,registry}.rs` as token source and RESEARCH D-11 for semantics (Rust poll statuses only, D-29; API must let 90 plug TS emitters in). |
| Rust micro-benchmark of a 546 KB persist (A4/A8) | test | file-I/O | No existing timing test; Wave 0 item, write as a plain `#[test]` with printed timings, not an assertion on speed. |

## Metadata

**Analog search scope:** `src-tauri/crates/{gamelib-steampoll,gamelib-store,gamelib-info,gamelib-proc,gamelib-humble}`, `src-tauri/src/{steampoll_dispatch,engine_dispatch}.rs`, `src/backend/{__tests__,enginewine,testUtils,storeManagers/steam}`, `src/common/types/ipc/sidecarInternal.ts`.
**Files scanned:** about 25 read or excerpted; counts and lists from `git ls-files` (analogs tracked: steamPollsPortComplete, engineWineShimSchedule, storeMirrorSchedule, selectionView, steampoll_dispatch, humbleOracle harness, humble goldens).
**Pattern extraction date:** 2026-11-28
