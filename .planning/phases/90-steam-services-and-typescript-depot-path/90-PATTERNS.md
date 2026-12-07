# Phase 90: Steam services and TypeScript depot path (sub-phase 90) - Pattern Map

**Mapped:** 2026-12-02
**Files analyzed:** 14 new/modified groups
**Analogs found:** 13 / 14 (all analog paths verified git-tracked)

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `src-tauri/crates/gamelib-steamsvc/Cargo.toml` | config | n/a | `gamelib-steamcm/Cargo.toml` (rust-version 1.89, steam-vent) + `gamelib-steamlib/Cargo.toml` (Tauri-free layering comment) | exact |
| `gamelib-steamsvc/src/token.rs` (SteamTokenSource trait, cache, dedupe, 120 s memo, epoch) | service | request-response + cache | `gamelib-humble/src/secrets.rs` | exact |
| `gamelib-steamsvc/src/{trigger,session,signin,redeem,refresh,client_setup}.rs` | service | request-response / event-driven | `gamelib-steamlib/src/{session,refresh,sink}.rs` (owner callers) and `gamelib-steamcm/src/{session,refresh/mod}.rs` | role-match |
| `gamelib-steamsvc/src/sink.rs` (StateSink / SignInSink / Emitter traits) | provider | pub-sub | `gamelib-steamlib/src/sink.rs`, `gamelib-steampoll` `host::Notification` | role-match |
| `gamelib-steamsvc/src/lib.rs` (OPS, dispatch, async entries) | service | request-response | `gamelib-steamlib/src/dispatch.rs`, `gamelib-steamcm/src/lib.rs` | role-match |
| `gamelib-steamsvc/tests/golden_*.rs` + `fixtures/golden/<family>/` | test | batch replay | `gamelib-humble/tests/golden_secrets.rs`, `gamelib-steamlib/tests/golden_session.rs` | exact |
| `src-tauri/src/steam_secrets.rs` (KeyringSteamTokenSource + dev-vault) | provider | request-response | `src-tauri/src/humble_secrets.rs` (+ `info_secrets.rs`) | exact |
| `src-tauri/src/steamsvc_dispatch.rs` (native handlers, rustInvoke shim channels) | controller | request-response | `humble_dispatch.rs` (native `NativeFuture`) + `steamlib_dispatch.rs` (rustInvoke sync arms) | exact |
| `src-tauri/src/native_router.rs` (modified: `invoke.insert`) | route | request-response | the Phase 94 humble inserts | exact |
| `src/common/types/ipc/nativeChannels.json` (modified) | config | n/a | `humbleGetGiftedAt` entry | exact |
| `src/backend/testUtils/steamServicesOracle/harness.ts` | test util | batch record | `src/backend/testUtils/steamLibOracle/harness.ts` | exact |
| `src/backend/storeManagers/steam/sessionShim/*.ts` (scheduled TS shim layer) | service | request-response | `steam/mirror/sessionShims.ts` / `libraryShims.ts` | exact |
| sign-in frame listener (`registerSteamSignIn*Listener`) | listener | pub-sub | `steam/mirror/oneWayFrames.ts` | exact |
| `src/backend/__tests__/steamServicesShimSchedule.test.ts`, `steamServicesPortComplete.test.ts` | test | static scan | `steamLibShimSchedule.test.ts`, `steamCmPortComplete.test.ts` | exact |
| CI wiring: `.github/workflows/rust-test.yml`, `cargoFeatures.test.ts` `EXPECTED_LOCKFILE_CRATE_NAMES` | config | n/a | Phase 94-02 gamelib-humble addition | exact |

## Pattern Assignments

### `gamelib-steamsvc/src/token.rs` (service, request-response with cache)

**Analog:** `src-tauri/crates/gamelib-humble/src/secrets.rs` (a Rust copy of the TS `SidecarKeyringSlotStore`, already replayed against goldens). Copy the shape; the Steam source has one slot (refresh token) and `read(trigger)`.

**Module doc contract to restate** (lines 1-26): process-lifetime success cache; in-flight dedupe unless `invalidate` ran after the call began; negative memo `FAILURE_MEMO_MS = 120_000` on `ctx.clock`; epoch bumped by `invalidate` so an in-flight read never writes over cleared state; totality; write/delete invalidate BEFORE the source call; errors are fixed categories `timeout`/`unavailable`, never values.

**Trait seam** (lines 76-86):
```rust
pub trait HumbleSecretSource: Send + Sync + 'static {
    fn get(&self, slot: HumbleSlot) -> Result<Option<String>, String>;
    fn set(&self, slot: HumbleSlot, value: &str) -> Result<(), String>;
    fn delete(&self, slot: HumbleSlot) -> Result<(), String>;
    fn available(&self) -> Result<bool, String>;
}
```
Steam version per RESEARCH Pattern 1: `trait SteamTokenSource { fn read(&self, trigger:&str)->Result<Option<String>,TokenFailure>; fn write; fn clear }`. Keep `Unavailable*Source` default (lines 88-105) so a ctx has a safe default. Imports (lines 31-39): `gamelib_store::json::Json`, `tokio::sync::watch`, ctx/clock from the crate's own ctx. Crate has no `keyring` dependency.

Outcome type to match: TS `TokenReadOutcome` = present / absent / unreadable(`timeout`|`unavailable`) (`steam/tokenStore.ts`). Source of behaviours: `sidecar/keyringTokenStore.ts:19-140`.

---

### `src-tauri/src/steam_secrets.rs` (provider, request-response)

**Analog:** `src-tauri/src/humble_secrets.rs` (370 lines). `use super::*;` plus `crate::info_secrets::{keyring_delete_account, keyring_read_account, keyring_write_account, open_vault, DevVaultSecretSource, SourceKind, DEV_SECRET_VAULT_ENV}`.

**Slot resolved through the allowlist, no account typed in the crate** (lines 36-54):
```rust
fn slot_name(slot: HumbleSlot) -> &'static str { match slot { HumbleSlot::Session => "humble-session", ... } }
pub(crate) fn slot_account(slot: HumbleSlot) -> Result<&'static str, String> {
    keyring_account(slot_name(slot))
}
const CHANNEL_GET: &str = "humble_secret_get";
```
**Source impl** (lines 57-83): `keyring_read_account(CHANNEL_GET, slot_account(slot)?)` etc.; `available` uses `rpc_keyring_available`. Steam: use the existing Steam refresh-token slot name already in `keyring_account`'s allowlist (find via `grep keyring_account src-tauri/src/keyring_dispatch.rs`; do not add a new slot, FND-07 / no new Keychain prompt).

**Dev vault arm** (lines 85-125): `DevVaultHumbleSecretSource { vault: DevVaultSecretSource }`, `delete` writes `""`, `available` is `Ok(true)`; `choose_source(env, is_dev, ...)` selects vault only when `GAMELIB_DEV_SECRET_VAULT == "1"` AND `tauri::is_dev()`. Vault key for Steam is the TS vault's Steam key name in `devSecretVault.ts`.

**Boot work** (lines 155-172): bounded boot work holds a shutdown registrant; log label only (`shell_log(&migration_line(word))`). Steam has no migration, so only mirror this if the research adds one.

---

### `src-tauri/src/steamsvc_dispatch.rs` (controller, request-response)

Two analogs, use both.

**(a) Native async handler** — `src-tauri/src/humble_dispatch.rs:258-268`:
```rust
pub(crate) fn get_gifted_at(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(no_arg_read(
        "humbleGetGiftedAt", "humble_get_gifted_at",
        "humbleGetGiftedAt: the read did not finish", args))
}
```
Steam handlers are `Box::pin(async move { gamelib_steamsvc::x(args).await })` (RESEARCH Pattern 2; never `block_on`, never the sync steamcm facade on a tokio thread, Pitfall 1). Validate args through the generated Args struct first (below). Also see `humble_dispatch.rs` `run_humble_op(Arc::clone(humble), op, Vec::new(), failed).await` (line ~255) for an op runner with a failure arm, and `engine_dispatch.rs:599` / `knownfix_dispatch.rs:154` for more `NativeFuture` handlers.

**Registration** — `native_router.rs:576-582`:
```rust
invoke.insert("humbleGetGiftedAt", humble_dispatch::get_gifted_at);
invoke.insert("humbleGetOwnershipOverrides", humble_dispatch::get_ownership_overrides);
```
A send channel (`logoutSteam`, G-30-01) must be registered as a send, not an invoke; find the send map beside `invoke` in `native_router.rs`. A slice const lives near `HUMBLE_SLICE` (line 382); add `STEAMSVC_SLICE`. Native-manifest test pattern: `native_manifest_humble_channels_are_registered_in_the_humble_slice` (line ~1068) — add the Steam equivalent.

**(b) rustInvoke sync arms** (for channels the surviving TS shim still calls) — `steamlib_dispatch.rs:26-31`:
```rust
pub(crate) fn rpc_steamlib_apply_refresh(args: &[Value]) -> Result<Value, String> {
    SteamlibApplyRefreshArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_apply_refresh", args)
}
```
Module doc (lines 1-17): "no sidecar fallback", "nothing formats an argument, path or title into a log line (T-28-04): counts and error kinds only". `steamcm_dispatch.rs:1-6` repeats T-28-04 and notes sync handlers run on the rustInvoke worker thread, never a tokio thread. Lifecycle fn pattern: `install_steamlib_owner` / `on_sidecar_ready_steamlib` / `steamlib_exit_flush` (steamlib_dispatch.rs doc); session-closing exit work must fit `ExitBudget::DEFAULT` and hold a `gamelib_core::shutdown::global()` registrant (`STEAMCM_SHUTDOWN_BOUND = 5 s` at steamcm_dispatch.rs:12).

Guided-install spawn (`client_setup`) goes through `gamelib-proc` as `SpawnClass::Helper`; the helper path allowlist analog is `helper_path_ok` (steamcm_dispatch.rs:~55-80: absolute, no `ParentDir`, exact file name, canonicalised equal to the bundled path).

---

### `src/common/types/ipc/nativeChannels.json` (config)

**Analog entry** (lines 2116-2123):
```json
"humbleGetGiftedAt": {
  "kind": "invoke", "slice": "humble", "args": [],
  "returns": "{ [machineName]: number }",
  "valid": [[]], "invalid": [[1], ["x"]]
}
```
Add one per channel in the RESEARCH list (`checkSteamInstalled`, `steamStartQR`, `steamPollQR`, `steamPollCredential`, `steamStartCredentials`, `steamSubmitGuard`, `getSteamUserInfo`, `logoutSteam` as `kind: send`, `redeemSteamKey`, `steamClientSetupStart`, `steamClientSetupRecheck`, `getSteamSyncedAt`), delete the sidecar zod entry, regenerate the IPC snapshot.

---

### `gamelib-steamsvc/tests/golden_*.rs` (test, replay)

**Analog:** `gamelib-humble/tests/golden_secrets.rs` and `gamelib-steamlib/tests/golden_session.rs` (fixtures at `gamelib-steamlib/tests/fixtures/golden/<slice>/`). Shape (golden_secrets.rs lines 1-50): goldens carry no script, so the Rust test holds a scenario per case id mirroring the TS recorder; a scripted `GoldenSource` asserts each call is the next recorded call (op, slot, value, fake-clock time) and answers what the TS answered; compares result and post-state bytes; asserts no log line carries a value. Pinned clock constant `BASE_MS = 1_795_521_600_000` (that is the TS harness `PINNED_NOW_MS`, relative `atMs`). Fake values `"fake-secret-value-0001"`. Final line prints `compared N floor N` (line ~710 "every golden ran" check). Use `tokio::time::pause` for the 120 s memo / 1 s sign-in wait / 60 s idle grace.

---

### `src/backend/testUtils/steamServicesOracle/harness.ts` (test util, batch record)

**Analog:** `src/backend/testUtils/steamLibOracle/harness.ts` (header lines 1-37, imports 38-69).
```ts
export type SteamLibGoldenMode = 'write' | 'compare'
export const PINNED_NOW_MS = Date.UTC(2026, 10, 29, 12, 0, 0)
```
Key rules to copy: `GAMELIB_WRITE_<NAME>_GOLDEN=1` writes from the TS (write mode only in the TS oracle, no hand-typed expected values); fresh `createFakeHomeProfile()` per case (D-20); `TZ=UTC`; pinned `Date`; scripted `requestRustInvoke` where an unscripted channel rejects by name; no module-level mocks; spawns nothing. Layout `golden/<family>/{<case>.json, cases.json, MANIFEST.json {count,floor}, deltas.json}`; floor enforced via `assertAtOrAboveFloor` from `backend/testUtils/censusFloor`. Oracle tests are write-once recorders deleted with their TS. Also see sibling `humbleOracle/{harness,wireRecorder}.ts` for a recorder of keyring calls (`keyringCalls` in the golden), needed for the `token` family.

---

### `src/backend/storeManagers/steam/sessionShim/*.ts` (service, request-response)

**Analog:** `steam/mirror/libraryShims.ts` and `sessionShims.ts` (89-15..19). Rule (86 shape rule, schedule-test header lines 14-22): each shim is an exported async function making exactly one returned typed `requestRustInvoke(RUST_STEAMSVC_*)` call; an apply-shim variant routes through one `callAndApply` helper that does one call and one `applyReply` after the await; push-shims apply nothing. Name the files by survivor group (acquire/lease client for 90.1/95-97, anonymous PICS view for 90.2/95-97, `isLoggedIn`/`probeCredentialPresence` for 94, Refresh manager shim for 98). Do not rename `user.ts` / `cm/` (D-08: "by name"). The backfill (`backfillBridgeLaunchTargets`) runs as a TS step after `steamsvc_refresh` returns (RESEARCH Headline 3).

Imports to expect (from oneWayFrames.ts lines 1-7): `requestRustInvoke` channel consts from `common/types/ipc/...`, `logInfo, logWarning, LogPrefix` from `backend/logger`, `ManagerDeps` from `backend/services/types`.

---

### Sign-in frame listener (listener, pub-sub)

**Analog:** `steam/mirror/oneWayFrames.ts` lines 9-40:
```ts
type Listener = (event: unknown, ...args: unknown[]) => void
export function registerSteamAdoptionStateListener(
  ipc: Pick<IpcRegistry, 'on'>, manager: () => ManagerDeps): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.steamAdoptionState.safeParse(args)
    if (!parsed.success) return
    const [{ appId, adopted, signedIn }] = parsed.data
    ...
```
Ack-less, shell-only channel (not in the renderer allow-list), re-validated with a strict zod schema from `common/types/ipc/sidecarInternal`, dropped when malformed, creates no timer or handle (sidecar exit contract), payload labels only (no token, account name or id). The listener calls `signIn.outcomes.noteSignInSucceeded('steam')` / `noteSignedOut('steam')` / `applySignInVerdict` (fenced by `epochs.capture('steam')`). Rust side sends via the steampoll sink-style frame (see `gamelib-steamlib/src/sink.rs`, `steamlib_dispatch.rs` `on_sidecar_ready_steamlib` for resend on READY). Register in `sidecar/handlers.ts`. Each is a `listener` schedule row.

---

### `steamServicesShimSchedule.test.ts` (test, static scan)

**Analog:** `src/backend/__tests__/steamLibShimSchedule.test.ts`. Imports (lines 28-48): `assertAtOrAboveFloor`, `checkShimShape, findExportedValues, findImporters, findRustCalls, REPO_ROOT, walkStripped` from `backend/testUtils/infoPortGate`, types `ShimRow, StrippedFile`, `typescript`. Row shape (lines 125-149):
```ts
{ name: 'registerSteamAdoptionStateListener',
  file: `${MIRROR_DIR}/oneWayFrames.ts`,
  shape: 'listener',
  callers: ['src/backend/sidecar/handlers.ts'],
  deletedBy: 90 }
```
`deletedBy` is an integer or a decimal phase declared in ROADMAP `### Phase N.M:` headings (90.1, 90.2 are). Keep both-direction discovery and the planted-fixture detector proofs (82 D-05), `BACKEND_FILES_FLOOR = 400`, never lower. Also amend in the same commit: `steamLibShimSchedule.test.ts` (reassign the ~30 `deletedBy: 90` rows per D-07: rows whose last caller is in 90's slice stay 90, others move to 90.1/90.2/95-97) and `storeMirrorSchedule.test.ts` plus `82-STATE-OWNERSHIP.md`.

---

### `steamServicesPortComplete.test.ts` (test, deletion gate)

**Analog:** `src/backend/__tests__/steamCmPortComplete.test.ts` (177 lines). Skeleton:
```ts
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
const ROOT = join(__dirname, '..', '..', '..')
const STEAM = 'src/backend/storeManagers/steam'
const DELETED = [ `${STEAM}/cm/steamCmFlags.ts`, ... ]   // 90: cm/, user*, rustSession, tokenStore, authTrigger, anonymousClient, clientSetup (minus RESEARCH Headline 1/6 survivors)
const spec = (name: string): RegExp => new RegExp(`(?:from\\s*|require\\(\\s*|import\\(\\s*|mock\\(\\s*)['"]${name}(?:/[^'"]*)?['"]`)
const FORBIDDEN: Array<[string, RegExp]> = [ ... ]
const KEPT = [ `${FIXTURES}/...`, 'src-tauri/crates/.../Cargo.toml' ]
const SELF = join(__dirname, 'steamCmPortComplete.test.ts')   // file names forbidden symbols by design
const SCANNED_FILES_FLOOR = 500                               // never lower
function walk(dir, out) { skip node_modules, __tests__, '.__probe__.' ... }
```
Assert: each DELETED path is absent, no FORBIDDEN symbol in non-test source (skip SELF), KEPT paths exist (Rust crate + fixtures + manifest floor), scanned count at or above floor. Use the `walk` guard comment about `runTsSignals.test.ts` probe files.

---

### CI wiring (config)

**Analog:** Phase 94-02 (gamelib-humble). Same commit as the crate: add `-p gamelib-steamsvc` to the `cargo test -p ...` line (`.github/workflows/rust-test.yml:143`), add to the step name (line 140) and the comment (g) at line 70 if listed, and add `"gamelib-steamsvc"` to `EXPECTED_LOCKFILE_CRATE_NAMES` in `src/backend/__tests__/cargoFeatures.test.ts` (line ~239, alphabetical). No third-party crate may enter the lockfile unlisted. Also `src-tauri/crates/README.md` section 1.

### `gamelib-steamsvc/Cargo.toml`

**Analog:** `gamelib-steamcm/Cargo.toml` (use rust-version 1.89 with the same exception comment as steamcm):
```toml
[package] name = "gamelib-steamsvc"; version = "0.1.0"; edition = "2021"; rust-version = "1.89"; publish = false
[lib] path = "src/lib.rs"
[dependencies]
gamelib-steamcm = { path = "../gamelib-steamcm" }
gamelib-steamlib = { path = "../gamelib-steamlib" }   # write API only; services call the actor, never the reverse (D-17)
gamelib-steampoll = { path = "../gamelib-steampoll" }
gamelib-store = { path = "../gamelib-store" }
gamelib-core = { path = "../gamelib-core" }
gamelib-proc = { path = "../gamelib-proc" }            # guided-install spawn (SpawnClass::Helper)
tokio = { version = "1", features = ["rt-multi-thread","sync","time","macros"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
[dev-dependencies] tempfile = "3"; tokio = { version = "1", features = ["test-util","macros","rt-multi-thread"] }
[lints.clippy] dbg_macro = "deny"; todo = "deny"
```
Layering comment style from `gamelib-steamlib/Cargo.toml` lines 11-14 ("Tauri-free ... nothing depends on it except the shell"). No `tauri`, no `keyring`, no env reads (as `gamelib-humble`).

## Shared Patterns

### Secrets never reach a log or error
**Source:** `humble_secrets.rs` lines 1-23, `secrets.rs` lines 1-26, `steamcm_dispatch.rs` line 3 (T-28-04). Fixed error categories (`timeout`, `unavailable`); log lines carry channel label, account and outcome only. Apply to all steamsvc code, redeem (no key in any log, Pitfall 7), sign-in frame, shim.

### Dispatch with Args validation, no sidecar fallback
**Source:** `steamlib_dispatch.rs:26-31` and `humble_dispatch.rs:258-268`. Apply to every channel in `steamsvc_dispatch.rs`.

### Tauri-free crate, shell owns the OS
**Source:** `gamelib-humble` Cargo.toml comment, `secrets.rs` header. Keychain, vault and Tauri meet the crate only through a trait implemented in `src-tauri/src/*_secrets.rs`.

### Shutdown contract (Rust)
**Source:** `steamlib_dispatch.rs` module doc (registrants `steamlib-persist`, `steamlib-mirror`), `steamcm_dispatch.rs:12`. Hold a `gamelib_core::shutdown::global()` Registrant for the CM session, sign-in flow and depot work; exit work within `ExitBudget::DEFAULT`; spawns via `gamelib-proc`; bound boot work (Pitfall 6). Load `Skill("gamelib-conventions")` before planning.

### Golden discipline
**Source:** `steamLibOracle/harness.ts` header + `golden_secrets.rs`. Record from TS before porting, vacuous-pass guards (`MANIFEST` count/floor, `compared N floor N`), assert entries and emits not `applied` flags, deltas in `deltas.json`, no module mocks, two-profile rule with `createFakeHomeProfile()`.

### Prior-phase plan shape
Phase 89 (`.planning/phases/89-steam-library-state/89-01..21-PLAN.md`, `89-PATTERNS.md`) and Phase 94 (`.planning/phases/94-humble-bundle-and-shortcuts/`) are the wave/plan precedents: Wave 0 records goldens, then crate port, then shell wiring, then shim and schedule rows, then deletions plus `*PortComplete` test last.

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `steamsvc` `client_setup.rs` guided OS installer spawn (per-OS argv) | service | process spawn | Closest are `helper_path_ok` allowlist in `steamcm_dispatch.rs` and `gamelib-proc` `SpawnClass::Helper` callers (grep `SpawnClass::Helper` in `gamelib-steamcm/src/macowned.rs`); no existing Rust guided-installer. Port from TS `clientSetup.ts` and its goldens (`client_setup` family). |
| Sign-in epoch/outcome frame producer in Rust | service | pub-sub to sidecar | `oneWayFrames.ts` is the TS receiver only; the sender precedent is the steampoll sink in `gamelib-steamlib/src/sink.rs` (read it when planning). |

## Metadata

**Analog search scope:** `src-tauri/src`, `src-tauri/crates/{gamelib-humble,gamelib-steamlib,gamelib-steamcm}`, `src/backend/testUtils`, `src/backend/__tests__`, `src/backend/storeManagers/steam/mirror`, `src/common/types/ipc/nativeChannels.json`, `.github/workflows/rust-test.yml`
**Files read:** about 14 (several partially, targeted ranges)
**Pattern extraction date:** 2026-12-02
