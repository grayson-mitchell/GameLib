# Phase 97: Steam bridge DRM mode, overlay and known fixes - Research

**Researched:** 2026-12-13
**Domain:** Rust port of the last bridge TypeScript (launch head, DRM mode, Shift+Tab overlay, per-game known fixes), macOS, CrossOver, Steam DRM boundary
**Confidence:** HIGH on inventory, landing sites and constraints (all read this session); MEDIUM on sizing and on the three design choices in Open Questions (they need operator input)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

**Split and order**
- **D-01 (measure, then split):** As in 96 D-01, the first planner pass sizes the phase. If it comes to more than about 15 plans, the planner proposes a 97 family (97, 97.1, ...) that runs in strict sequence and shares this CONTEXT.md, and the operator approves the split before execution. Retired rows carry the sub-phase that deletes them as their `deletedBy` value once its ROADMAP heading exists (the 91.1 and 96 precedent).
- **D-02 (launch prep layer first):** The verdict, route, notices and launch heads, which assemble the Rust launch op's inputs (96 D-06), port first. DRM mode and then the overlay follow, and plug into a Rust launch head rather than a TS residue. The cutover, final deletion and live gate come last. The planner may reorder inside a sub-phase if the importer graph forces it, and says why.
- **D-03 (keep the 96.4 dating):** 97 deletes every row dated 97. The drivers stay 98 (the router). A row whose last caller turns out to be 98 is re-dated by last caller, with a raw importer pass and a row census before each deletion plan (the 90.2-14 and 96.3-18 rule).

**Live gate**
- **D-04 (all three DRM titles live):** At the gate, Grim Dawn (219990), Raft (648800) and Ranch Simulator (1119730) are each relaunched live on the final tree, with fresh evidence under the strict criterion (DRM mode: the `[bridge-drm]` anchor plus a `role=game` lsteamclient trace, D-56-15/16). All three are installed in their `GameLibSteamBridge-<appid>` bottles on this Mac (checked 2026-12-13). Success criterion 1 is met as written, not negotiated down.
- **D-05 (overlay on both paths):** The Shift+Tab overlay is proven on one TCP-mode game (Avernum 6 206060 or The Planet Crafter 1284190, through the Phase 60 CX_ENV clone) and one DRM-mode game (Grim Dawn, through the DRM runner).
- **D-06 (one gate at the end):** One operator live gate after the final sub-phase, on the final tree (95 D-04, 96 D-08). `pnpm bridge-census` runs first. The gate also relaunches the census-verified TCP-mode titles (Avernum 6, The Planet Crafter) so the launch-prep port cannot regress TCP mode. There is no early DRM smoke.

**DRM runner and Valve client**
- **D-07 (one shared clone core):** The DRM runner clone and the overlay runner clone become one Rust module for clone, sign and verify, with two policies:
  - DRM: the ntdll allowlist (`CFBundleVersion` plus the clean ntdll sha256), the table-driven patch, and the strict 5-key entitlements.
  - Overlay: no patch, no allowlist, derived entitlements (every stock key plus the dyld one), any build.

  The installed CrossOver is only ever read, and both clones stay APFS clones under the app folder. The difference between the policies is stated in one place.
- **D-08 (unknown CrossOver fails closed):** A CrossOver build missing from the ntdll allowlist fails closed as `unsupported-crossover` and is never patched, with the existing notice. Adding a build stays a deliberate table update.
- **D-09 (fetch trust unchanged):** The Valve client keeps its trust model: the three-host allowlist, TLS, and the `steam_client_win64` manifest's own `sha2`. GameLib pins no hash (Phase 56, RESEARCH Pitfall 9). The `lsteamclient` component keeps the catalogue shipped in the signed app, and fails closed on `component-missing` or `component-verify`. Rust `reqwest` replaces the TS fetch. Downloads are bounded, and each holds a `gamelib_core::shutdown::global()` Registrant. Any spawn (codesign, unzip, cp) goes through `gamelib-proc` as `SpawnClass::Helper`.

**Folded todos and routing**
- **D-10 (verdict and route quirks fixed in the port):** The three quirks the earlier ports filed are fixed here, and their cases re-recorded (the standing fix-as-you-go rule supersedes 90.2 D-18):
  - the bridge verdict's `installPath` is the game's own folder, not the bottle's `steamapps/common`;
  - a user-forced bridge over a CEG title drops the stale `knownBadReason: "drm-wrapped"` (or shows the notice; the researcher picks the one that matches what the player should see and says why);
  - with Windows forced, the nested bridge verdict is computed with the forced-Windows input, so it no longer reads `not-eligible` under an `eligible: true` answer.
- **D-11 (wine log path confined):** Rust builds the DRM and overlay wine-log paths itself, confined to the GameLib trace root, and opens them with `O_NOFOLLOW` (no `symlink_metadata`-then-`open` race). This closes F-96.2-10 / AR-96.2-02. The launch bottle is checked to be the game's own per-game bridge bottle.
- **D-12 (only DRM routes to bottled Steam):** `route.rs` stops returning `Route::Bottle` for `FailedThisSession` and `Win64NoShim`. Instead, the launch stays on the bridge and shows the failure:
  - `FailedThisSession` retries the bridge and shows the bridge's own failure notice;
  - `Win64NoShim` fails the launch with a notice that names the missing shim.

  `KnownBad` (CEG, `drm-wrapped`) still routes to the bottle, the one permanent exception, and `UserForcedBottle` is still honoured as the player's choice. Nothing goes to bottled Steam silently. This is a behaviour change, and the affected route goldens are re-recorded.
  - **Reversibility:** reversible - a route arm and its notices; no stored data or published contract depends on it (no users yet).

**Carried forward (locked in earlier phases; not re-asked)**
- **The DRM boundary** (user ruling 2026-10-27, Phase 56): fetching Valve's genuine client and trampolining its exports in memory to `lsteamclient` are in bounds. Patching game exes, decrypting DRM, and a GameLib stand-in for Steam's private protocol are out. CEG (`STEAMSTART` servicing) stays unsolved and out of scope. The STEAMSTART capture-and-replay idea is not built by Claude.
- **The strict bridge-verified criterion:** HELLO plus a clean game Steam-init log. In DRM mode there is no shim HELLO; the evidence is the `[bridge-drm]` anchor plus a `role=game` lsteamclient trace (D-56-15/16), never a `role=helper` line. In-Game never counts.
- Rust never calls TS (95 D-03). Each step is record, then port, then delete, with goldens recorded from the real TS before each port (the 95 and 96 family rhythm).
- Only per-game `GameLibSteamBridge-<appid>` bottles exist. The shared bridge bottle is retired (`sharedBridgeBottleRetired.test.ts`).
- Writes into a bottle use a same-directory temp file and a rename inside a resolved real parent (`originals.rs` `write_file_atomically`, `parent_is_within_bottle`).
- Ops follow the `src-tauri/src/steambridge_dispatch.rs` pattern: each op holds a Registrant and refuses new work once shutdown starts. Exit work fits the one 5 s `ExitBudget::DEFAULT`.
- Quit drain for per-game bridge bottles is `wineserver -k` per bottle (D-964-07). That covers DRM-mode and overlay sessions too.
- Bottled Steam is a narrow fallback, and the goal is to eliminate it. Do not reroute known-bad titles to it (D-12 tightens this).
- Standing rules: fix quirks during the port, never copy them and file a todo; no back-compat or migration code (there are no users yet).

### Claude's Discretion
- The crate shape: extend `gamelib-steambridge` (it already has `session/`, `drm_stamp.rs`, `verdict.rs`, `bottled/`) or add `drm/` and `overlay/` modules or a new crate. The research default is the starting point.
- Whether `drmTrace.ts`'s grammar, which `meta/bridgeCensus.ts` bundles (D-51-15, zero imports), moves to Rust with the census re-pointed at the CLI (as in 95) or keeps a TS copy only for the census, and until which phase.
- The DRM restore and registry lifecycle (`drmRestore.ts`, `drmRegistry.ts`) and how they map to the Rust bottle lifecycle (`gamelib-engine` `bottles/`): research proposes.
- Overlay failure behaviour: today the overlay installer lets the launch continue without the overlay, while the DRM component does not (D-13 of 56). Keep both unless research finds a reason not to, and flag it if so.

### Folded Todos
- `2026-12-05-steam-bridge-verdict-install-path-is-the-bottle-common-folder.md`: the verdict's `installPath` is the bottle's `steamapps/common`. Fixed by D-10 when the bridge arm ports.
- `2026-12-05-steam-route-user-forced-bridge-over-ceg-keeps-drm-wrapped.md`: a stale `drm-wrapped` reason on a user-forced bridge. Fixed by D-10.
- `2026-12-05-steam-route-bottle-eligible-forced-windows-nests-not-eligible-bridge.md`: a contradictory nested verdict under forced Windows. Fixed by D-10.
- `2026-12-11-confine-the-bridge-wine-log-path-and-check-the-launch-bottle.md`: F-96.2-10. Fixed by D-11 once Rust builds the paths.
- `2026-12-11-steam-route-non-drm-reasons-still-route-to-bottled-steam.md`: non-DRM reasons route to bottled Steam. Fixed by D-12.

### Deferred Ideas (OUT OF SCOPE)
- CEG coverage in DRM mode, and the retirement of bottled Steam once that exists (96 D-04).
- Reviewed, not folded: `2026-12-12-planet-crafter-in-game-quit-intermittently-freezes-under-the-bridge.md` (note it if it reproduces at the gate; not a 97 success criterion); `2026-10-29-winebus-iohid-wedges-on-powera-switch2-pad.md`; `2026-10-25-x86-shim-modern-sdk-and-flat-api-parity-deferred.md` (backlog 999.2); `2026-12-13-bottled-play-hides-gamelib-at-waiting-for-steam.md`.
- Out of scope: the install and maintenance drivers (`bridgeInstallDriver.ts`, `bridgeMaintenanceDriver.ts`, `installFlight.ts`, `bottleInstallRoute.ts`, dated 98 by 96.4 D-964-01, stay 98 per D-03); Phase 98 (shell cutover), 99 (sidecar deletion), 101 (running poll).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STM-05 | DRM mode, the Shift+Tab overlay and bridge known fixes run in Rust; Grim Dawn, Raft and Ranch Simulator stay bridge-verified (REQUIREMENTS-v0.11.md:37) | Section "TS to port and delete" (inventory and Rust landing per cluster); "DRM boundary rules"; "Overlay mechanics"; "Known fixes data model"; "Validation Architecture" (SC1-SC4 map); "Sizing and proposed split" |
</phase_requirements>

## Summary

Phase 97 is the last of the bridge ports. After 96.4 the bridge TypeScript that is still alive is: the **launch head** (`gameBridgeLaunch.ts` 579 lines, `gameBridgeWineLaunch.ts` 492, `gameBridgeLaunchGate.ts` 103, `bridgeLaunchRoute.ts`, `bridgeLaunchUpdateGate.ts`, `bridgeLaunchNotices.ts` 527, `directLaunchBridge.ts`, `bridgeSessionReactions.ts` 331 and friends), **DRM mode** (`bridge/drm/`, about 5.6k lines), the **Shift+Tab overlay** (`bridge/overlay/`, about 2k lines), and the per-game **known-fix applier** (`bridgeKnownFixes.ts` 501, `bottleDllOverrides.ts`, `gameMakerRunner.ts`). `bridge/` (including `drm/` and `overlay/`) is 11,889 lines in 56 files; the head, the engine glue and the tests around it add several thousand more [VERIFIED: `wc -l` this session]. Rust already owns everything the head *calls*: the launch op (`session/launch.rs`, whose input struct `LaunchInput` is the TS head's output as data), shim placement (`place.rs`), exe and working-dir resolution (`launch_exe.rs`), helper ensure, other-session guard, the verdict reader and five of nine verdict writers, the engine (`gamelib-engine` decision, fallback, bottle switch, `crossover::run_tool`, `locate`, `tested_versions`), and the known-fix reader and registry/overlay-env applier (`gamelib-knownfix`). What is missing is the **head itself in Rust**, **DRM mode** (clone, ntdll patch, Valve fetch, lsteamclient component, staging, restore, registry, trace grammar, env), the **Steam overlay** (clone, CX_ENV tokens, attach watch, exit notice, wine log), and the **session reactions** that today run in TS from `steamBridgeSessionEvent` frames.

The single biggest structural fact: **Rust's Play already runs every route except the bridge one, and hands the bridge route (and "Launch without Steam" over a bridge install) to the TS `launchBridgeRouteInFlight` through a `Handoff` plus an adopted flight id** [VERIFIED: `gamelib-steamlaunch/src/play.rs` module doc and `Handoff` enum; `router/steamRouter.ts:157-190`]. 97's cutover replaces that hand-off with an in-process terminal (the 96.3-03 pattern: `PlayTerminals::bottled_steam` calls `gamelib_steambridge::bottled::launch::play`), which retires the `Handoff` wire, `launch_flight_end`, the `flightId` argument and the TS late-DRM fallback re-entry. This touches one 98-dated file (`steamRouter.ts`) in two lines.

The phase is far over the D-01 threshold (about 25 to 32 plans by my sizing), so a **97 family is required** (proposed split below). Four findings need an operator answer **before planning** (Open Questions 1 to 4): the pre-launch update gate needs the TS download queue (Phase 93 is not planned, and Rust never calls TS); two 98-dated drivers still call 97 code (`runBridgeDrmPrefetch`, `liveLaunchPhase`); the success-criterion-4 wording ("all remaining bridge TypeScript") cannot be literally true for the gate and the session-shim rows; and the 96.3 UAT decision on `FailedThisSession` ("a notice that offers the bottle") differs from D-12 ("retries the bridge").

**Primary recommendation:** Plan a four-part 97 family in strict sequence (97 head, verdict and known fixes; 97.1 clone core and DRM mode; 97.2 overlay and session reactions; 97.3 cutover, deletion, channel retirement, gates and the one live gate), build each part dark behind goldens, flip Play to the in-process Rust bridge terminal exactly once in 97.3, and land the new Rust under `gamelib-steambridge` as `head/`, `clone/`, `drm/` and `overlay/` modules over the existing `gamelib_engine::crossover::run_tool` isolated-profile tool runner.

## Project Constraints (from CLAUDE.md)

- Conventions are triggers; load `Skill("gamelib-conventions")` before acting on them [CITED: CLAUDE.md "Conventions"].
- **Child processes in Rust (`src-tauri/`):** spawn through `gamelib-proc` (`SpawnClass::Helper`; `Game` only for what must outlive GameLib); hold a `gamelib_core::shutdown::global()` Registrant for in-flight work; exit work fits `ExitBudget::DEFAULT` (5 s); bound boot work; never `PR_SET_PDEATHSIG`, never a hand-rolled kill. Enforced only at the mechanism level (`cargo test -p gamelib-proc` orphan harness).
- **Child processes in `src/` or `meta/`:** use `createFakeHomeProfile()`, never a hand-rolled `env` literal; isolated by default plus a named, justified real-profile arm (`fakeHomeIsolation.test.ts`). 97's real-profile arms: the DRM launch (needs the user's real CrossOver bottle and Mac Steam's `steamclient.dylib`), the overlay attach watch (reads Mac Steam's `console_log.txt`).
- **Sidecar timers/watchers/sockets/handles:** `unref()` and no unbounded boot work (`smoke:sidecar` misses slow exit).
- **`<verify>` blocks:** run `npx prettier --check` over the exact paths written, scoped, after `--file-info`; if all paths are prettier-ignored (`.planning/**` is) say so and omit it.
- **Todos** in `.planning/todos/pending/` need `severity:`, `platform:`, `ready:` (CI: `pnpm planning-gates`). UAT items: `### N.` at column 0, `expected:` inline, `result:` opens with a status word.
- **Tech stack:** React + TypeScript on a Rust/Tauri shell; do not raise deviation from upstream Heroic as a concern.
- **Token economy:** executors get named SUMMARY frontmatter only, never "all prior summaries"; carry-forward obligations go into the receiving PLAN.md as a task; test/build/lint output filtered (`2>&1 | tail -40`).
- **GSD enforcement:** repo edits go through a GSD workflow; use `/gsd-execute-phase` for this work; say `/gsd-...` with a hyphen.
- **graphify / gsd-graph:** `graphify query` before grep for code questions; `gsd-graph` for `.planning/` questions; never read `GRAPH_REPORT.md`.
- Memory rules that bite 97: dev launch is `pnpm tauri:dev` (never `tauri:dev:run`); `tauri dev` does not rebuild the sidecar; a fresh worktree needs `build:sidecar-sea` + vite build + `build-steam-bridge`; bridge "verified" is strict; bottled Steam is a narrow fallback; no back-compat for retired keys; GSD `commit` sweeps dirty `.planning` unless `--files`; round-2 review IDs must continue numbering; alert "human required" before any turn that waits on the user; overnight runs pre-ask blocking checkpoints.

## Architectural Responsibility Map

GameLib is Tauri (Rust shell), a React renderer, and a Node sidecar that this milestone is deleting. "Tier" below is that stack, not a web stack.

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Play over a bridge route (route, gate, head, op) | Rust (`gamelib-steamlaunch` terminal over `gamelib-steambridge` head) | Renderer (frames) | Rust never calls TS (95 D-03); the head is the last TS between Play and the Rust op |
| Bridge verdict arm of "Launch without Steam" | Rust (`gamelib-steamlaunch/direct.rs` + `gamelib-steambridge` probes) | none | `direct.rs` already holds the PICS read (`LaunchPics`), the v4 cache and the Mac-native arm; the bridge arm is the missing half |
| Shim placement, exe/working-dir resolve, helper ensure, other-session | Rust (already ported) | none | Reused as in-process calls by the head, not shims |
| Per-game known fixes (tier-1/2, registry, overlay env, winetricks verbs, runInPrefix, launch args/exe override, shim feature cfg lines, DLL override table, GameMaker default) | Rust (`gamelib-knownfix` data + `gamelib-steambridge` applier) | `gamelib-wine` (verbs, `reg add`) | Data model is already Rust (reader, registry, overlay env); only the applier orchestration is TS |
| Runner clone, sign, verify (DRM and Steam-overlay policies) | Rust (`gamelib-steambridge::clone`) | `gamelib-engine::crossover::run_tool` (cp, xattr, codesign, plutil, ps) | One shared core (D-07); tool runner already Rust and isolated-profile |
| ntdll detour patch | Rust (pure bytes-in, bytes-out) | none | Table-driven, pinned `patchedSha256`, deterministic |
| Valve client fetch, `lsteamclient` component install | Rust (`reqwest`, `zip`, `sha2`) | `gamelib-steamfiles` (manifest parse), `gamelib-knownfix::overlay::archive` (strict tar.gz reader) | D-09; `gamelib-depot/steam_api_pin.rs` is the in-tree precedent for a CDN fetch |
| DRM bottle stage, restore, registry | Rust (`gamelib-steambridge::drm`) | `gamelib-wine` (`reg add`), `originals.rs` (restore) | Reuses `originals.rs` atomic writes and `parent_is_within_bottle` |
| DRM trace grammar and evidence | Rust (writer and reader in one place) | `gamelib-steambridge-cli` op for `meta/bridgeCensus.ts` | A TS copy would drift from the Rust writer (research recommendation, discretion item 2) |
| Steam overlay (CX_ENV tokens, attach watch, exit notice, wine log) | Rust (`gamelib-steambridge::overlay`, session effects) | renderer (toast frame) | The session already emits the events the TS reactions react to; the reactions move next to the emitter |
| Quit drain of DRM/overlay sessions | Rust (`wineserver -k` per bottle, D-964-07) | none | Already built in 96.4-15; nothing to add |
| Pre-launch update prompt (queue add) | **Unresolved** (Open Question 1) | TS download queue until Phase 93 | The queue is TS (`downloadmanager/downloadqueue.ts`) and Phase 93 is not planned |
| `setSteamBridgeUserRoute` (renderer channel) | Rust native channel (`nativeChannels.json`, steamlaunch slice) | `verdict.rs::set_user_route` | Removes the sidecar registration; mechanism exists (`native_router.rs`) |

## Standard Stack

### Core (all already in the tree; no new package enters the lock)

| Library | Version | Purpose | Why standard here |
|---------|---------|---------|-------------------|
| `gamelib-steambridge` (in-repo) | 0.1.0, rust-version 1.89 | Home of the new `head/`, `clone/`, `drm/`, `overlay/` modules | Already holds `session/`, `drm_stamp.rs`, `verdict.rs`, `originals.rs`, `place.rs`, `launch_exe.rs`, `helper/`, `bottled/` [VERIFIED: `Cargo.toml`, `lib.rs`] |
| `gamelib-engine` (in-repo) | path | `crossover::run_tool` (the five allowlisted tools: `/bin/cp`, `/usr/bin/xattr`, `/usr/bin/codesign`, `/usr/bin/plutil`, `/bin/ps`), `crossover::locate`, `crossover::tested_versions` (`TESTED_CROSSOVER_BUILDS = ["26.3.0.39832"]`), `decision::decide_launch_engine`, `fallback`, `bottles` | The isolated-profile spawn runner "moved from `steam/bridge/drm/runnerClone.ts`" is already here [VERIFIED: `crossover/run_tool.rs:1-3,27-33`] |
| `gamelib-proc` (in-repo) | path | `SpawnClass::Helper` spawns | CLAUDE.md rule; `gamelib-steambridge` already depends on it |
| `gamelib-knownfix` (in-repo) | path | tier-1/2 reader, `apply_bridge_registry_fixes`, `overlay/archive.rs` (strict tar.gz), `launch.rs` (`resolve_exe_override`, `read_launch_overrides`), `catalogue.rs` (JSON-shared catalogue pattern) | The data model of "known fixes" is already Rust |
| `gamelib-wine` (in-repo) | path | `run_wine_command`, `GameSettingsView`, winetricks verb install | Already a dependency; the DRM `reg add`s and the known-fix verbs go through it |
| `reqwest` | 0.13.4 (locked; features `rustls-no-provider`, `stream` as `gamelib-engine`/`gamelib-depot` use them) | Valve CDN and GitHub release fetches | D-09; precedent `gamelib-depot/src/steam_api_pin.rs` (`redirect(Policy::none())`, host list, bounded) [VERIFIED: Cargo.lock; `steam_api_pin.rs:237-250`] |
| `zip` | 4.6.1 (locked; reached via `gamelib_depot::container::unzip_entry_named`) | Open `bins_win64.zip.<sha1>` in process | Removes the `unzip` child the TS spawned; fewer spawns, one fewer Registrant |
| `sha2` | 0.10.9 (locked; already a direct dep of the crate) | manifest `sha2`, component archive and per-file pins, ntdll hashes | Already used |
| `libc` | 0.2.186 (locked) | `O_NOFOLLOW` for D-11 (`OpenOptionsExt::custom_flags`) | Shell already does exactly this (`info_secrets.rs`) [VERIFIED: grep `O_NOFOLLOW`] |

### Supporting

| Library | Purpose | When to use |
|---------|---------|-------------|
| `gamelib-steamfiles` (`steamfiles_parse_valve_manifest`) | Parse the `steam_client_win64` manifest | TS already calls `RUST_STEAMFILES_PARSE_VALVE_MANIFEST` from `valveClient.ts`; the Rust port calls it in process |
| `gamelib-i18n` (`Catalog`) | Notice copy in the per-call profile language | Every `i18next.t(...)` string in the notices, DRM step text, overlay step text moves with its key and inline default; run `pnpm lint-translations` |
| `gamelib-scan` | PE scans (`detect_steam_drm_in_pe` family, GameMaker runner probes) | `gameMakerRunner.ts` has no Rust twin yet (see Don't Hand-Roll) |
| `gamelib-log` (dev-dep) | Prove log-line contract with the census patterns | Mirror `tests/helper_log_contract.rs` for `[bridge-drm]` and `bridge drm [<appid>]:` lines |

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| New modules in `gamelib-steambridge` | A new `gamelib-steamclone` crate for the shared clone core | The clone core has no steam dependency, so a crate is clean, but it adds a crate, a README row and a lockfile entry; `gamelib-engine` already hosts the sibling `crossover/` helpers. **Default: modules in `gamelib-steambridge`** (CONTEXT default). Put it in `gamelib-engine::crossover` only if a second consumer appears. |
| `plutil`/`codesign` text parsing via `run_tool` | `plist` crate (1.10.0, locked transitively) | Parsing the entitlements dump in process is cleaner, but TS parsed `codesign -d --entitlements` text with a strict "reject anything not `<key>..</key><true/>`" rule; keep that rule through `run_tool` for parity. |
| `unzip` child (TS) | `zip` crate in process | In-process; hostile-zip fixtures (`bins_win64.hostile/missing/symlink.fixture.zip`) must still pass |

**Installation:** none. `gamelib-steambridge/Cargo.toml` gains `reqwest = { version = "0.13", default-features = false, features = ["rustls-no-provider", "stream"] }` and `libc = "0.2"` as direct deps (both already locked), the one Cargo.toml change.

**Version verification:** versions read from `src-tauri/Cargo.lock` this session (reqwest 0.13.4, zip 4.6.1, sha2 0.10.9, flate2 1.1.9, tar 0.4.46, plist 1.10.0, libc 0.2.186). Toolchain on this Mac: rustc 1.99.1, cargo 1.99.1, node v22.23.4, pnpm 10.28.0 [VERIFIED: commands run this session].

## Package Legitimacy Audit

No new external package is installed by this phase. The two crates promoted to direct dependencies were already resolved in `Cargo.lock` and are used by sibling crates; the legitimacy seam was still run for the three network and archive crates.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| reqwest | crates.io | 10 yrs (2016-10) | ~25M/wk | github.com/seanmonstar/reqwest | OK | Approved (already locked, used by 6 crates) |
| zip | crates.io | 12 yrs (2014-11) | ~9.9M/wk | github.com/zip-rs/zip2 | OK | Approved (already locked; reached via `gamelib-depot`) |
| sha2 | crates.io | 10 yrs (2016-05) | ~38M/wk | github.com/RustCrypto/hashes | OK | Approved (already a direct dep) |
| libc | crates.io | n/a | n/a | n/a | not separately checked (locked, used by the shell) | Approved by precedent |

[VERIFIED: `gsd-tools query package-legitimacy check --ecosystem crates reqwest zip sha2 libc` this session; first three returned `OK`]

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Sizing and Proposed Split (D-01)

Counts are from `wc -l` and an importer pass over `src` and `meta` this session [VERIFIED]. The phase is well over about 15 plans. Proposed family (strict sequence, shared CONTEXT, operator approves before execution):

| Part | Content | Est. plans | Why here |
|------|---------|-----------|----------|
| **97** (head, verdict, known fixes) | Wave 0 recorders; the four missing verdict writers; D-10/D-12 route and direct-launch changes with deltas; the bridge arm of the direct-launch verdict in `direct.rs`; the known-fix applier (`apply_known_fixes`, shim cfg lines, DLL-override table, GameMaker probe, launch args/exe override); per-game env and settings composition; TCP engine selection; update gate (per Open Question 1); head notices; connectivity fresh check; Rust `head::run` for TCP, no-steam-api, withheld and without-Steam arms; D-11 wine-log confinement | 8 to 10 | D-02: everything the Rust op's input is made of, before DRM and overlay plug into it |
| **97.1** (clone core and DRM mode) | Shared clone core with two policies; ntdll patch and table; entitlements; Valve client; `lsteamclient` component (+ `steamclientLayerCatalogue.json`); DRM setup orchestrator; stage, restore, registry; DRM env (`buildDrmLaunchEnvironment`), anchor, trace file, relog; trace grammar and the census CLI op; prefetch op for the 98 drivers | 8 to 10 | Largest single piece (`drm/` ~5.6k TS lines) |
| **97.2** (overlay and reactions) | Overlay policy, paths, tokens, notice, attach watch, wine log sink, the TCP overlay prepare, session reactions moved into `session/effects.rs`; overlay on the DRM clone | 4 to 5 | Needs the clone core (97.1) and the head (97) |
| **97.3** (cutover, deletion, gates, live gate) | `PlayTerminals::bridge_launch`; retire `Handoff`, `flightId`, `launch_flight_end`, the `steamBridgeSessionEvent` frame and its schema, `registerBridgeSessionEvents`, `setSteamBridgeUserRoute` registration (native channel), rustInvoke channels; delete TS in importer order with a census before each deletion plan; make the schedules and the port-complete lists final; oracle rig deletion; `pnpm bridge-census`, then the one live gate | 6 to 8 | One flip, one gate (D-06) |

Total about 26 to 33 plans. **Ordering constraints from the importer graph** (the planner may reorder inside a part and says why, D-02):
- DRM and overlay arms are inputs of the head's op call, so the head's TCP-plain arm can be finished in 97, but the head **cannot be wired live** until 97.1 and 97.2 land (overlay is default-on for every darwin TCP launch, so a TCP launch needs the overlay clone too). Everything before 97.3 is therefore dark and proven by goldens and Rust integration tests; the single wiring flip is the 97.3 cutover.
- `bridgeRuntime.ts` (39 lines; the signer/runner builder, 96's correction to D-02) is imported by `drm/drmLaunchSetup.ts`, `overlay/overlayLaunch.ts`, `sidecar/bootstrap.ts` and `services/types.ts` [VERIFIED: importer pass]; it dies with the clone core, but the `bootstrap.ts` wiring line is a 98 file, so the deletion plan edits one line there.
- `drm/*` files have almost no importers outside the cluster: only `gameDrmLaunch.ts`, `steamProcesses.ts` (`drmLaunchSetup`), `bridgeInstallDriver.ts` and `bridgeMaintenanceDriver.ts` (`runBridgeDrmPrefetch`), and `meta/` (`drmTrace` in `bridgeCensus.ts`; `drmPaths` in `buildSteamClientLayerArchive.ts`) [VERIFIED: importer pass]. The meta imports must be re-pointed before those files can go.

## TS to Port and Delete (exact inventory)

Importer data is from a regex importer pass over non-test `src` and `meta` [VERIFIED this session]; the planner must still re-run the raw importer pass and the row census before each deletion plan (D-03, the 90.2-14 and 96.3-18 rule).

### A. Launch head, verdict, route, notices (97)

| TS file (lines) | Role | Rust landing / action |
|-----------------|------|----------------------|
| `gameBridgeLaunch.ts` (579) | `launchBridgeGameBody`: connectivity, resolve exe, bottle-ready/exe gate, DRM detect (`detectLaunchDrmWrapper`, CEG markers), mode verdict write, DRM install-root, engine selection (`selectLaunchEngine` or the DRM CrossOver preflight), `drmLaunchSetup`, TCP overlay prepare, shim placement + verdict persist, CEG refusal, helper data, `fireBridgeWineLaunch` | `gamelib-steambridge/head/` calling `launch_exe`, `place`, `drm_stamp`, `verdict`, engine, `helper` in process |
| `gameBridgeWineLaunch.ts` (492) | `fireBridgeWineLaunch`: per-game env fold, known fixes, DLL overrides, DRM env + 4 registry writes, overlay merges, cwd, wine log path, command parts, builds `LaunchInput`, registers reactions, calls `steambridge_launch`, post-op bookkeeping | Same head; `LaunchInput` stays the op's input struct but becomes an internal Rust value (the `deny_unknown_fields` wire decoder is only needed while TS calls the op; keep the struct, drop the wire arm in 97.3) |
| `gameBridgeLaunchGate.ts` (103) | G26 in-flight dedupe, "already starting" toast, bottle settle cancel | Rust already holds the session registry and `settle_cancel`; the dedupe maps to `Registry::begin`/flight table |
| `bridgeLaunchRoute.ts` (117), `bridgeRoute.ts` (26), `bridgeLaunchUpdateGate.ts` (110), `bridgeLaunchOp.ts` (132), `livePhase.ts` (46) | handed-route runner, `NOTICE_REASONS`, the update gate, `buildBridgeLaunchOpInput`, live phase read | Route runner becomes the terminal; `livePhase` is `Registry` phase (still has two 98 callers, Open Question 2) |
| `bridgeLaunchNotices.ts` (527) | `maybeNotifyBridgeLimited`, `maybeNotifyDrmModeFailed`, `sendLaunchDone`, `notifyCrossoverRequired`, `selectLaunchEngine` (the TCP engine choice with the G22/G25 offline refusal) | `head/notices.rs`; engine choice uses `gamelib_engine::decision::decide_launch_engine`, `fallback::ensure`, `bottles::switch`, `decision::offline` |
| `directLaunchBridge.ts` (270), `directLaunchVerdictCore.ts` (255), `bridgeDirectLaunchOutcome.ts` (105), `importScan.ts` (77), `shimDrmWrapper.ts` (89), `peScan.ts` (53) | Bridge arm of "Launch without Steam": probes, cached v-record, `launchBridgeWithoutSteam`, outcomes | `gamelib-steamlaunch/direct.rs` gains the bridge arm over `LaunchPics`, `KnownFixDrm`, `walk.rs`, `drm_stamp.rs`, `originals.rs`; `toView` is imported by `sidecar/steamFlowRegistration.ts` and types by `session/launchReplies.ts` |
| `bridgeVerdict.ts` (444) | the `.bridge` store reader/writer | `verdict.rs` has `read_*`, `set_launch_target`, `write_scan_verdict`, `set_steam_api_prescreen`, `set_user_route`, `write_drm_verdict`, `write_mode_verdict`. **Missing:** `clearBridgeScanVerdict`, `setBridgeNoticeAcknowledged`, `markBridgeLimitedNoticeShown`, `setBridgeIdentityFallback` (goldens already recorded, replay deferred) |
| `bridgeSessionReactions.ts` (331) | DRM trace relog, overlay attach watch, overlay abnormal-exit notice (30 s window, 3 s wrapper grace), direct-launch early-exit report, launch-failure notices | `session/effects.rs` (the emitter of `steamBridgeSessionEvent`); the frame, `sidecarInternalSendArgs.steamBridgeSessionEvent`, `registerBridgeSessionEvents` (handlers.ts:424) and `gameSession.bridgeSessionReactions` die with it |
| `bridgeInstallForm.ts` (90), `bridgeRoute.ts` | `handleSetSteamBridgeUserRoute` (`setSteamBridgeUserRoute`, row dated 97) | Native renderer channel in the steamlaunch slice over `set_user_route`; removes the registration at `steamAuthFlowRegistration.ts:158` |
| `launchTarget.ts` (91) | `resolveBridgeLaunchWorkingDir` | Already Rust: `launch_exe.rs::resolve_launch_working_dir` |
| `bridgeInstallState.ts` (148), `gameSessionState.ts` (348), `bridgeBottleSettle.ts` (62), `gameEngineDialogs.ts` (199), `drmKnownFix.ts` (33) | `persistBridgeDrmSignal`, `reconcileBridgePrescreen`, `resolveBridgeGameInstallRoot`; session-state maps; the cancel forward; engine dialogs; `knownFixSaysCeg` | Mixed callers (drivers, library): trim to what the 97 head used; `markBridgeFailedThisSession` / `syncBridgeRunning` / `bridgeLaunchesInFlight` also have driver callers (98) |
| `connectivityNow.ts` (180) | G25 fresh offline check at Play (interface scan + DNS, 1500 ms cap) | **No Rust twin**: Rust has only `engine.is_online()` (the renderer-fed monitor, `LaunchNetwork`). Port to Rust for the head; the TS file stays (also used by `online_monitor.ts`, `bootstrap.ts`, 98/101) |

### B. DRM mode (97.1), `bridge/drm/` (about 5.6k lines)

`drmLaunchSetup.ts` 757, `valveClient.ts` 751, `runnerClone.ts` 644, `steamclientLayerInstall.ts` 517, `drmTrace.ts` 437, `stageDrmBottle.ts` 401, `runnerCrossover.ts` 297, `drmRestore.ts` 268, `runnerVerify.ts` 258, `runnerEntitlements.ts` 219, `drmScanExe.ts` 181, `bottleProcesses.ts` 193, `drmRegistry.ts` 183, `drmModeLaunch.ts` 179, `steamclientLayerMode.ts` 146, `stageWineLog.ts` 134, `ntdllPatch.ts` 114, `drmPaths.ts` 102, `stageDrmTypes.ts` 84, `ntdllPatchTable.ts` 58, `boundedListing.ts` 42. Outside the directory: `gameDrmLaunch.ts` (521: `buildDrmLaunchEnvironment`, `prepareDrmTraceFile`, `drmWineLogPathFor`, `relogDrmTrace`, `createDrmModeNoticeLatch`), `bridgeBottle.ts` (486, the in-memory `DrmBridgeRunners` registry and DRM/overlay runner settings), `src/common/steamclientLayerCatalogue.ts` (pinned component catalogue, also read by `meta/` build scripts and tests).

Already Rust and reused: `drm_stamp.rs` (SteamStub wrapper + CEG markers, ported from `shimDrmWrapper.ts`/`drmScanExe.ts`) [CITED: CONTEXT code_context]; `gamelib_engine::crossover::{run_tool, locate, demo_status, tested_versions}`; `originals.rs` (`write_file_atomically`, `parent_is_within_bottle`, restore of `.gamelib-orig`) for `drmRestore`.

### C. Overlay (97.2), `bridge/overlay/` (about 2k lines)

`overlayRunnerClone.ts` 595, `launchOverlay.ts` 496, `overlayLaunch.ts` 344, `overlayAttachWatch.ts` 179, `overlayWineLog.ts` 154, `overlayNotice.ts` 108, `overlayPolicy.ts` 57, `overlayPaths.ts` 49. Plus `bottleLaunchSignals.ts` (74: `readBoundedTail`, `parseTimestampedLine`, used only by the attach watch) and `bridge/bottleGameSettings.ts` (61, imports `overlayPolicy`; its `getBottleGameSettings` row is dated **98**, so it stays and its `overlayPolicy` import needs a different source, or the policy keeps a 98-dated TS reader of the stored override, see Pitfall 11).

### D. Known fixes and engine glue

`bridgeKnownFixes.ts` 501 (`applySteamBridgeKnownFixes`, `steamShimFeatureCfgLines`, `steamBridgeLaunchCommandParts`), `bottleDllOverrides.ts` 94, `gameMakerRunner.ts` 104, `launchrust/knownFixes.ts` 132 and `knownFixTwins.ts` 668, `knownFixLaunchReply.ts` 110, `runnerAdapter.ts`, `engine/*` 859 (`steamEngineDeps`, `engineSync`, `prepareBottle`, `offlineRefusal`, `pinnedEngine`, `rustRunTool`, `engineDecisionReply`; several have non-head callers such as `sidecar/engineWineResolvers.ts`, `bridgeInstallDriver.ts`, `bridgeWineTools.ts`, so only head-only pieces die).

### E. The deletion contract: rows dated 97

118 `deletedBy: 97` literals by grep across the six schedule files (steamServicesShimSchedule 52, engineWineShimSchedule 26, steamLaunchShimSchedule 25, launchPortComplete 7, steamLibShimSchedule 5, steamLaunchPortComplete 3) [VERIFIED: script this session]. Three in `steamLaunchPortComplete` are self-test string literals, and three in `steamLaunchShimSchedule` (lines 1270, 1275, 1971) appear to sit in expectation or fixture tables rather than rows, so the true row count is about 112; the planner's census fixes the exact number. Groups:

| Group | Rows (examples) | Likely fate |
|-------|-----------------|-------------|
| Launch head / bridge shims | `gateBridgeLaunchOnUpdate`, `launchBridgeRouteInFlight`, `launchBridgeWithoutSteam`, `bridgeDirectLaunchVerdict`, `registerBridgeSessionEvents`, `buildBridgeLaunchOpInput`, `fireBridgeWineLaunch`, `withUserGameEnv`, `liveLaunchPhase`, `handleSetSteamBridgeUserRoute`, notices (`NOTICE_DELETED_BY`: five rows), `runBridgeDrmPrefetch`, `readLaunchExeCegMarkers`/`launchDrmModeGame` (`DRM_USERS`), the overlay (`OVERLAY_*` rows) | Delete in 97.3 (97). `runBridgeDrmPrefetch` and `liveLaunchPhase` have 98 callers: Open Question 2 |
| bridge session shims | `steambridgeResolveLaunchExe`, `steambridgePlaceShim`, `steambridgeOtherSession`, `steambridgeSessionPhase`, `steambridgeLaunch`, `steambridgeBottleStop`, `steambridgeBottleSettle` + their `parse*Reply` | Importer pass shows `bridgeShims.ts`/`bridgeReplies.ts` are also imported by `bridgeInstallDriver.ts`, `bridgeMaintenanceDriver.ts`, `bridgeBottleLifecycle.ts`, `sweepInstallCopies.ts`, `sidecar/bootstrap.ts`, `steamFlowRegistration.ts` (98). Expect these to split 97/98 |
| install shims | `steaminstallCancel`, `steaminstallUpdatePromptPlan/Answer`, `steaminstallSelectFiles` + parsers | Callers include `downloadqueue.ts`, `installFlight.ts`, `bridgeMaintenanceDriver.ts`, `gameMaintenance.ts`, `moveNative.ts`, `library/index.ts` (98/93): expect re-dating |
| session shim cluster | `createSteamSessionShim`, `SteamSessionShim`, `getClient`, `acquireOpenAuthenticated`, `dropLeases`, `releaseForShutdown`, `createAnonymousPicsSource`, `isPublicOnlyEntry`, `createRustCmClient`, `createLiveLeaseClient`, `createRustAnonClient`, `SteamCmOpResult`, `RawContentServer`, `Auth*` types | Last callers: `sidecar/bootstrap.ts`, `services/types.ts`, `signInProbe/pass.ts` (98), `bridgeInstallDriver.ts` (`acquireAuthenticated` is already 98 in the same file). `anonPics` dies when `directLaunchBridge.ts` does. Expect most to re-date 98 |
| enginewine / launchrust glue | `reconcileBottleEngineMarker`, `clearEngineSelection`, `preflightCrossover`, `isCrossoverMissing`, `recordLaunchDecision`, `publishOverlayNotice`, `publishOverlayExitNotice`, `rustRunTool`, `cancelRunTool`, `winetricksInstallVerbs`, 3 `twin.ts`, 3 `knownFixes.ts`, `wineCommandRun`, `launchFlightEnd`, 8 `knownFixTwins.ts`, 3 `knownFixLaunchReply.ts`, 3 `runnerAdapter.ts` | By last caller; many have driver callers (98) |
| other | `SteamGameHandle` (+ `MEMBER_READS`), `SteamLibraryMirror`, `steamlibBridgeFailed/RunningSet/RunningClear`, `bottleSettles`, `readBoundedTail`, `parseTimestampedLine`, `detectDrmWrapper`, `detectExeSteamDrm`, `findRuntimeLoadedSteamApiDlls`, `findUnrealLayout`, `resolveWalkRoot`, `isGameLibShimBytes`, `probeOriginalBackup`, `scanSteamApiImports`, `resolveBridgeLaunchWorkingDir` | `SteamGameHandle` is the type every 98 file also uses; `bridgeScan.ts` keeps `isContainedWithin` (101) so the file is **trimmed, not deleted** (steamBridgeInstallPortComplete KEPT list says so) |

The KEPT list in `steamBridgeInstallPortComplete.test.ts` (around lines 606-620) is the gate form of this contract: it names `bridge/launchTarget.ts`, `bridge/shimDrmWrapper.ts`, `bridge/bridgeScan.ts` (`isContainedWithin (101)`, others 97), `bridge/shimOriginals.ts`, `bridge/importScan.ts`, `session/bridgeShims.ts`, `session/bridgeReplies.ts` [VERIFIED: read lines 606-620]. 97's gate edit moves each from KEPT to DELETED (or trims) and rewrites that docblock to "final".

## Architecture Patterns

### System Architecture Diagram (after the 97.3 cutover)

```
Renderer "Play" / "Launch without Steam"
        |
        v
SteamRouterGame.launch()  (TS, 98 file)  --one await-->  steamlaunch_play  (rustInvoke, Rust)
                                                               |
                          route verdict (route.rs: D-10, D-12 changes)
                                                               |
        +---------------+-------------------+------------------+-----------------+
        |               |                   |                  |                 |
     Native        BottledSteam        CrossoverRequired   Bridge route    bridge-without-steam
   (steam://)   (96.3 Rust, unchanged)  (96.3 Rust)             |                 |
                                                                 |        direct.rs bridge arm verdict
                                                                 |        (PICS via LaunchPics, v4 cache)
                                                                 v                 |
                    PlayTerminals::bridge_launch(ctx, app_id, route)  <------------+
                                  |   (in-flight flight, joins/ends in Rust)
                                  v
   gamelib_steambridge::head::run
     1 fresh connectivity (G25)         7 DRM arm? -> drm::setup (steam check, CrossOver allowlist,
     2 resolve_launch_exe                   component, runner clone+patch, Valve client, stage)
     3 bottle-ready / exe gate          8 TCP arm -> engine choice -> overlay prepare (clone + CX_ENV)
     4 drm_stamp: wrapper + CEG         9 place_shim + verdict writes + CEG refusal
     5 write mode verdict                10 known fixes (verbs, runInPrefix, env, DLL overrides)
     6 update gate (Open Question 1)    11 compose LaunchInput + wine log path (confined, D-11)
                                  |
                                  v
                   session::launch (96.2, unchanged op body)
                      settle cancel -> begin -> helper ensure -> cfg -> deadline -> redist
                      -> ledger -> monitor -> wine spawn (SpawnClass::Helper)
                                  |
              session effects (now incl. reactions): DRM trace relog, overlay attach watch,
              overlay 30 s exit notice, direct-launch early exit, failure notices
                                  |
                          frames to renderer (toasts, setup-required, status)
```

### Recommended project structure (new, under `src-tauri/crates/gamelib-steambridge/src/`)

```
head/        # mod.rs run(), settings.rs (global + bottle + per-game env), engine.rs (TCP choice),
             # notices.rs, update_gate.rs, known_fixes.rs, connectivity.rs, input.rs (LaunchInput build)
clone/       # mod.rs Policy { Drm, Overlay }, locate/clone/sign/verify, entitlements.rs,
             # ntdll_patch.rs, patch_table.rs, flights.rs (single-flight per build)
drm/         # mode.rs, setup.rs, valve_client.rs, component.rs, stage.rs, restore.rs, registry.rs,
             # env.rs, trace.rs (grammar + anchor + relog), paths.rs
overlay/     # policy.rs, paths.rs, tokens.rs (CX_ENV), notice.rs, attach_watch.rs, wine_log.rs
```
Each top-level module takes a port trait for every effect (fetch, tool run, wine run, fs root, clock, notices), as `session/ports.rs` and `bottled/mod.rs` do, so golden replays run on a fake HOME with scripted ports.

### Pattern 1: In-process terminal instead of a hand-off (the 96.3-03 precedent)

**What:** add `fn bridge_launch(&self, ctx, app_id, route) -> Result<bool, String>` to `PlayTerminals`; `RustTerminals` calls `gamelib_steambridge::head::run`. The Play keeps its flight (it never adopts it away), so `Flights::adopt_guard`, `PlayAnswer::Handoff` and the TS `launchBridgeRouteInFlight` go.
**When:** 97.3 only (the one wiring flip).
**Example (existing pattern):**
```rust
// Source: src-tauri/crates/gamelib-steamlaunch/src/play.rs (PlayTerminals impl, 96.3-03)
fn bottled_steam(&self, _ctx: &LaunchCtx, app_id: &str) -> Result<bool, String> {
    gamelib_steambridge::bottled::launch::play(app_id)
}
```

### Pattern 2: Shared clone core with a policy

**What:** one function `ensure_runner(policy: &Policy, ...)`, the policy a value, not two copies:

| Aspect | `Policy::Drm` | `Policy::Overlay` |
|---|---|---|
| Allowed builds | only `NTDLL_PATCH_ROWS` keys and a matching clean ntdll sha256 (today the single key `'26.3.0.39832'`) | any build matching `CROSSOVER_BUILD_RE` |
| Patch | `applyNtdllPatch` over clean bytes + payload, result must equal `patchedSha256` | none |
| Entitlements | strict: exactly the five stock keys plus the dyld key; anything else refuses | derived: every dumped stock key plus the dyld key |
| Root | `<appFolder>/steam-bridge/drm/runners/` (0700) | `<appFolder>/steam-bridge/overlay/runners/crossover-<build>/CrossOver` |
| Re-sign | `lib/wine/x86_64-unix/wine` (DRM also installs lsteamclient builtins) | both `lib/wine/x86_64-unix/wine` and `bin/wineloader` |
| xattr | `xattr -cr` equivalent on the clone | targeted scrub (orchestrator resolution 5) |
| Failure | fail closed (`unsupported-crossover` etc.), no launch | fail open (launch continues without overlay) |

[VERIFIED: `ntdllPatchTable.ts:25-27`; `runnerEntitlements.ts:20-27` quoted below; overlay clone docblock in `overlayRunnerClone.ts`; `runnerClone.ts` docblock]

```ts
// runnerEntitlements.ts:20-27 (the DRM strict set; the overlay set is derived from `codesign -d --entitlements`)
export const DYLD_ENTITLEMENT =
  'com.apple.security.cs.allow-dyld-environment-variables'
export const STOCK_LOADER_ENTITLEMENTS: readonly string[] = [
  'com.apple.security.cs.allow-unsigned-executable-memory',
  'com.apple.security.cs.disable-executable-page-protection',
  'com.apple.security.cs.disable-library-validation',
  'com.apple.security.device.audio-input',
  'com.apple.security.device.camera'
]
```

### Pattern 3: Wine-log sink confined and `O_NOFOLLOW` (D-11)

**What:** the head derives the log path itself from the trace root (`<appFolder>/steam-bridge/drm/trace` for DRM, `.../overlay/trace` for the overlay, name shapes `<appId>-<digits>.log`, `.wine.log`, `.overlay.wine.log`), and `BoundedWineLog` opens the final component with `custom_flags(libc::O_NOFOLLOW)` plus `fstat` for regular-file, instead of the current `symlink_metadata`-then-`open` (`prod.rs:1064-1089`). The launch input's `wine_log` member then stops being data from outside: build it in Rust and keep `path_ok` only as a bound. Also add the "settings bottle equals `bridge_bottle_name_for(app_id)`" check in `LaunchInput::within_bounds` for the bridge arm.

```rust
// prod.rs:1064-1089 today (the racy shape D-11 replaces)
let existing = match std::fs::symlink_metadata(path) {
    Ok(meta) if meta.is_file() => meta.len(),
    Ok(_) => return None,
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
    Err(_) => return None,
};
let mut options = std::fs::OpenOptions::new();
options.append(true).create(true);
```
Also: write no truncation marker into a file already past the cap (todo text).

### Pattern 4: Golden families, record then port then delete

The harness is `testUtils/steamBridgeOracle/harness.ts` (`GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the real TS, never from Rust); Rust replays through `tests/common/mod.rs::load_family_in` with a `MANIFEST.json {count, floor}` enforced by the loader [CITED: harness.ts docblock; 96.4-RESEARCH section F]. Existing families: 25 under `gamelib-steambridge/tests/fixtures/golden/` including `launch_flow`, `verdict`, `place`, `session_monitor` [VERIFIED: `ls`]. **The TS rigs for the launch head (`launchRig`, `sessionRig`, etc.) are already deleted**, so Wave 0 of 97 must create the recorders it needs (see Validation Architecture).

### Anti-Patterns to Avoid
- **Wiring the Rust head live before DRM and overlay exist** (the TCP launch needs the overlay clone). One flip, in 97.3.
- **Two clone implementations.** D-07 says one module; the divergence is the policy value.
- **Reading a TS file at Rust boot or calling TS for the queue.** Rust never calls TS.
- **Spawning `unzip`/`cp`/`codesign` outside `gamelib-proc` or `run_tool`.** `run_tool` already does it right (isolated profile, 1 MiB output cap, 0700 temp dir).
- **Re-recording route goldens from TS.** The recorder is gone (see Pitfall 2).
- **Letting `gamelib_bridge.cfg`-style writes target a bottle path unchecked.** Use `parent_is_within_bottle` and `write_file_atomically`.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Spawn cp/xattr/codesign/plutil/ps with the fake-HOME profile | a new `Command` wrapper | `gamelib_engine::crossover::run_tool::run_tool` | Isolated-profile arm, 1 MiB cap, cancel ids, exactly the five tools [VERIFIED: `run_tool.rs`] |
| Locate/inspect CrossOver, tested-build warning | a new locator | `gamelib_engine::crossover::{locate, demo_status, tested_versions}` | `TESTED_CROSSOVER_BUILDS` is the notice list (separate from the ntdll rows) |
| Fetch from Valve's CDN with a host allowlist and bounds | ad-hoc `reqwest` calls | the `steam_api_pin.rs` shape: single `OnceLock<reqwest::Client>`, `redirect(Policy::none())`, host list, size cap, fixed error words | Same trust model as D-09 |
| Open the Valve zip, reject traversal/symlinks | a spawn of `unzip` | `gamelib_depot::container::unzip_entry_named(buf, name, cap)` / the `zip` crate | Hostile-zip fixtures already exist in `drm/__tests__/fixtures/` |
| Read the `lsteamclient` archive | a tar child | `gamelib_knownfix::overlay::archive` strict `read_overlay_tar_gz` | The TS installer already used the Rust-twin reader (`readOverlayTarGz`) |
| Share a pinned catalogue between TS tooling and Rust | duplicate constants | convert `src/common/steamclientLayerCatalogue.ts` to a `.json` read by both, exactly as `knownFixOverlayCatalogue.json` (Rust `include_str!`, jest proves field-for-field equality) | `meta/buildSteamClientLayerArchive.ts` and `meta/__tests__/*` still read the catalogue |
| `reg add` into the bottle with a timeout and already-present skip | a second registry writer | `gamelib-knownfix` `apply_bridge_registry_fixes` machinery (`wait: false`, prefix check skipped, `system.reg`/`user.reg` skip, timed-out `reg add` killed) for the four DRM HKCU writes, keeping the DRM retry (`DRM_REG_ADD_RETRIES`) | Identical failure modes (winebus HID spin on a fresh bottle) |
| Atomic bottle writes | `fs::write` | `originals.rs::write_file_atomically` + `parent_is_within_bottle` | Carried-forward rule |
| Process list / game pid | new `ps` parser | `launch::process_listing::parse_ps_line` (already used by the monitor) | One parse |
| Frames and toasts | a new emitter | existing `SessionCtx` ports (`frontend`, `sidecar` one-way frames, `dialogs`) | The 96.2 effects already use them |

**Key insight:** every hard part of 97 already has a Rust sibling; the risk is in the long tail of **orchestration order and failure arms** of the TS head (it is 1,500 lines of ordered early returns and notices), not in any one primitive.

## Runtime State Inventory

This is a port, not a rename, but the work reads and writes real on-disk and OS state. The Rust must produce the **same layout**, so that nothing needs migration (no users yet, so no migration code and no legacy-key protection either).

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `.bridge` sub-record of `steam_metadata` (`mode`, `drm`, `scan`, `userRoute`, `limitedNoticeShown`, `identityFallback`, `launchTarget`), written by the head; stored per-title `steamOverlayOverride`; direct-launch verdict cache (`steam_direct_launch_verdict`, v-record) | Rust writers must be byte-equal to the recorded goldens (`verdict` family: 10 recorded steps of the four missing writers); add the bridge arm to the v4 cache |
| Live service config | none (no external service holds a renamed string); Mac Steam's `console_log.txt` is read-only input to the attach watch | none |
| OS-registered state | the staged DRM files inside each bottle (`C:\Program Files (x86)\Steam\steamclient64.dll`, `tier0_s64.dll`, `vstdlib_s64.dll`, `lsteamclient.dll`, `steam.exe`), the HKCU `ActiveProcess` values written by `reg add` (`SteamClientDll64`, `Universe`, `SteamPath`, ...), the shim `.gamelib-orig` swaps | Same paths and values; stage and restore stay idempotent on every DRM launch; HKCU only (D-21, never HKLM) |
| Secrets / env vars | `GAMELIB_DRM_TRACE_FILE` (`DRM_TRACE_ENV`), `GAMELIB_DRM_WINEDEBUG`, `GAMELIB_STEAM_MAC_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `SteamGameId`, `SteamAppId`; the helper's per-spawn secret never leaves Rust (T-96-34) | Keep the names; `GAMELIB_DRM_WINEDEBUG` is read from the process env in TS (`drmWineDebugFromEnv`); Rust reads it once at the head |
| Build artifacts / installed state | `~/Library/Application Support/gamelib/steam-bridge/drm/{runners,valve-client,component,trace}` and `.../overlay/{runners,trace}` exist on this Mac with runner clones, the cached Valve client, the `lsteamclient` component and old traces; the runner markers (`OVERLAY_MARKER_SCHEMA = 'overlay-1'`, DRM marker) and APFS clone layout | Rust must keep the marker schema and the re-hash-on-every-launch rule, so existing clones are reused and the operator does not re-clone; if a marker byte-shape is changed, the old clone is simply rebuilt (acceptable, no migration) |

**Nothing found in a category:** Live service config: none, verified by reading both attach-watch and fetch modules (only Valve CDN, GitHub release, Mac Steam's log).

## Common Pitfalls

### Pitfall 1: Calling the pre-launch update gate "just a dialog"
**What goes wrong:** the gate reads queue facts (`getQueueInformation()`: an update already queued, queue running, native install in flight) and, on "Update now", calls `getDownloadQueue().addToQueue(buildUpdateQueueElement(...))` [VERIFIED: `bridgeLaunchUpdateGate.ts`]. The queue is TS; Phase 93 ("Download manager") is `not planned` in ROADMAP [VERIFIED: ROADMAP.md:208]; Rust cannot call it.
**How to avoid:** resolve Open Question 1 before planning; do not port the gate as if the queue were reachable.
**Warning signs:** a plan task "port `gateBridgeLaunchOnUpdate`" with no queue answer.

### Pitfall 2: "Re-record the route goldens" has no TS to record from
**What goes wrong:** D-10 and D-12 say the cases are re-recorded. The route and direct-launch TS recorders were deleted in 90.2-25 (`steamLaunchRoute.oracle.test.ts`, `steamLaunchDirect.oracle.test.ts` are in `DELETED_RECORDERS`) [VERIFIED: `steamLaunchPortComplete.test.ts:166-175`], and `golden_route.rs` states "a case is never re-recorded and `deltas.json` is the record of how the Rust differs".
**How to avoid:** a changed behaviour is a documented **delta**: add the case id to `DELTAS` in `golden_route.rs` / `golden_install_route.rs`, write the reason in `route/deltas.json`, and derive the expected step from the recording (never by hand). Do the same for `dl--bridge-install-handoff` (`installPath` fix). `bottled_no_widening.rs` pins the four reasons and must change in the same plan as `route.rs` ("Do not edit one without the other", todo). Note D-12 also changes the **install route** (`route.rs` rows 2 and 5 feed `InstallRoute::SetupRequired`/`Bottle`).

### Pitfall 3: The route verdict and the Play route are different functions
**What goes wrong:** Play's `launch_route` already retries a failed bridge unless the title is CEG (`route.rs:1333-1344`: `if !(failed && needs_windows_steam_client)`), but the **verdict** (`route.rs:~534` row 2 `failed_this_session`, row 5 `win64_no_shim`) still answers `Route::Bottle` and feeds the install route and the UI notice. D-12 changes the verdict; the Play route is mostly already right.
**How to avoid:** change rows 2 and 5 of the verdict, re-check `launch_route` for the `failed && CEG` carve-out, and decide `fallbackAvailable` for the failure frames (Open Question 4).

### Pitfall 4: Two different "overlays"
**What goes wrong:** `gamelib-knownfix/src/overlay/{env,install,archive}.rs` is the **tier-2 GStreamer plugin overlay** (`GST_PLUGIN_PATH`), not the Steam Shift+Tab overlay. CONTEXT lists "the overlay env" under reusable Rust; it is only reusable for the GStreamer env step and for `read_overlay_tar_gz` (the strict archive reader the `lsteamclient` installer also uses).
**How to avoid:** name modules `steam_overlay` in comments and tests; the Steam overlay has no Rust yet.

### Pitfall 5: Real-CrossOver tests silently skip in a worktree
**What goes wrong:** `ntdllPatch.realCrossover.test.ts` and `overlayRunnerClone.realCrossover.test.ts` use `existsSync(NTDLL) && existsSync(PAYLOAD) ? describe : describe.skip`; the payload is `build/steamclient-layer/steamclient-layer-cx26.3.0.39832/detour-cx26.3.0.39832.bin`. That directory exists in the main checkout (`/Users/graysonmitchell/Projects/GameLib/build/steamclient-layer`) but **not in this worktree** [VERIFIED: `ls`]. A green run proves nothing.
**How to avoid:** Wave 0 either symlinks or builds the artifact into the worktree, and the Rust port's equivalent test (clean ntdll + payload gives `patchedSha256`) asserts the file exists instead of skipping when `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.

### Pitfall 6: A 98 file calls a 97 function, so the 97 file cannot just go
**What goes wrong:** `drm/drmModeLaunch.ts::runBridgeDrmPrefetch` is imported by `bridgeInstallDriver.ts` and `bridgeMaintenanceDriver.ts` (98); `livePhase.ts::liveLaunchPhase` by `bridgeMaintenanceDriver.ts` and `engine/steamEngineDeps.ts`; `bridgeBottleLifecycle.ts`, `gameSessionState.ts` by the drivers; `bridgeShims`/`bridgeReplies` by drivers, `bootstrap.ts`, `steamFlowRegistration.ts` [VERIFIED: importer pass]. Their schedule rows say 97.
**How to avoid:** the D-03 census, plus Open Question 2 for the prefetch.

### Pitfall 7: Deleting `harness.ts` breaks `gate_tags.rs`
**What goes wrong:** `tests/gate_tags.rs` reads the `GATE_TAGS` literal out of `testUtils/steamBridgeOracle/harness.ts` (`.find("export const GATE_TAGS = [")`) [VERIFIED: `gate_tags.rs:158-168`]; D-964-03 keeps the rig until 97. Also `BottledFacts`'s subject (`bottle.ts`, 307 lines) is still imported by 14 test files and by 98/101 code (`downloadqueue.ts`, `bootstrap.ts`, `acfState.ts`, ...), so deleting its oracle while keeping the twin is a decision, not an accident.
**How to avoid:** move the `GATE_TAGS` literal (a `const` list in a small kept TS file or into the Rust test) before the rig goes; state in the plan that `bottle.ts` stays and why.

### Pitfall 8: DRM-mode fidelity is in details that look like noise
**What goes wrong:** byte-level contracts that the TS tests pin and a rewrite can drop: `DRM_DLL_OVERRIDES = 'steamclient=n;steamclient64=n;lsteamclient=b'` carried as the wrapper's `--dll=` argv (channel `dll-option`, path channel `not-needed`) [VERIFIED: `gameDrmLaunch.ts:44-51`]; the four HKCU `reg add` argv arrays and the user.reg staging check (`drmRegistry.ts:29,54-59`); `reg add` retry once after a timeout; the helper's `CreateProcessW` gets the game's `C:\` path never `Z:`; the game starts in the install root / launch entry's `workingdir`, not the exe dir (Grim Dawn null-derefs from `x64/`); `STEAM_COMPAT_CLIENT_INSTALL_PATH` points at Mac Steam's `Contents/MacOS` dir; the 8-per-app trace retention; trace `role=game|helper` tagging (Pitfall 10 of 56).
**How to avoid:** port these as vectors recorded from the TS (`buildDrmLaunchEnvironment`, `drmBottleWinPath`, `parseDrmTraceLine`, the registry argv) and replay them in Rust.

### Pitfall 9: Overlay evidence cannot be a screenshot
**What goes wrong:** `screencapture -l` returned byte-identical stale frames of the Metal surface with the overlay open (spike 062 run 3); the overlay drawing correctly is operator-verified only [CITED: `steam-overlay-in-bottles.md` "What to Avoid"].
**How to avoid:** the gate item asks the operator, and records `vmmap <pid>` (steamloader + gameoverlayrenderer + shim), Steam's `console_log.txt` `GameOverlay: started '.../gameoverlayui' (pid N) for game process P` within the window, and the shim stderr trace `hook_set_pixel_format`.

### Pitfall 10: Starting `gameoverlayui` yourself, or editing a running sh script
**What goes wrong:** GameLib must not start `gameoverlayui` (two overlays); `DYLD_INSERT_LIBRARIES` as plain env is dropped by CrossOver's wrapper, so the **only** channel is `CX_ENV` on a cloned runner whose **both** loaders (`bin/wineloader` and `lib/wine/x86_64-unix/wine`) carry the dyld entitlement. A CX_ENV single-quoted value rejects a `'` in a path.
**How to avoid:** keep `appendCxEnvTokens` semantics (existing `CX_ENV` kept first, case-insensitive key, reject quote) as a recorded vector.

### Pitfall 11: The overlay policy is also read by a 98 file
**What goes wrong:** `bottleGameSettings.ts` (row `getBottleGameSettings`, dated 98) imports `overlayPolicy.ts`, and the policy reads `steamOverlayOverride` through `titleSettings.readStoredTitleConfig`.
**How to avoid:** decide who owns the stored-override read in 97 (the Rust policy and a thin TS reader in the 98 file), and say so in the plan.

### Pitfall 12: A fresh worktree and the live gate
**What goes wrong:** exit 101 on `tauri:dev:run` in a fresh worktree; `tauri dev` does not rebuild the sidecar; a bridge install/launch needs `build-steam-bridge`; `tauri:dev:run` skips the dev-vault flag (Keychain prompts every launch) [CITED: memory notes].
**How to avoid:** the gate-prep task runs `pnpm build:sidecar-sea`, a vite build and `build-steam-bridge`, and launches with `pnpm tauri:dev`.

## Code Examples

### DRM boundary: what the Valve client fetch is allowed to be
```ts
// Source: src/backend/storeManagers/steam/bridge/drm/valveClient.ts:39-55 (read this session)
export const VALVE_CLIENT_BASES = [
  'https://client-update.akamai.steamstatic.com',
  'https://steamcdn-a.akamaihd.net/client',
  'https://media.steampowered.com/client'
] as const
export const VALVE_CLIENT_MANIFEST_NAME = 'steam_client_win64'
export const MAX_VALVE_PACKAGE_BYTES = 200 * 1024 * 1024
```
`isAllowedValveUrl` also rejects non-https, userinfo, ports, query and fragment, and requires `parsed.href === url`. Package file names must match `^bins_win64\.zip\.[0-9a-f]{40}$`, `sha2` `^[0-9a-f]{64}$`. Port as a pure function with recorded vectors.

### The Valve CDN fetch precedent to copy (Rust)
```rust
// Source: src-tauri/crates/gamelib-depot/src/steam_api_pin.rs:237-250
fn pin_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    // ... reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()) ...
}
```

### Strict criterion evidence the census reads (lines the Rust must keep byte-compatible)
`[bridge-drm]` anchor (parsed by `parseDrmLaunchAnchor`) and re-logged trace lines `bridge drm [<appid>]: ...` carrying `role=game|helper` [CITED: `drmTrace.ts` docblock]. Mirror `tests/helper_log_contract.rs` (format each line through the real `gamelib-log` line format and prove the census patterns still attribute it) as `tests/drm_log_contract.rs`.

### Overlay attach regex (the diagnostic)
```ts
// overlayAttachWatch.ts:37-38; timeouts :27 and :30 (10_000 and 30_000 in DRM mode); polls 1 s, 64 KiB tail
const OVERLAY_ATTACH_RE =
  /^ GameOverlay: started '([^'\n]{1,1024})\/gameoverlayui' \(pid ([0-9]{1,10})\) for game process ([0-9]{1,10})$/
```
Real-profile arm: reads Mac Steam's real `console_log.txt`; the Rust equivalent holds a Registrant and ends on the shutdown token.

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| TS head + `steambridge_launch` op with TS-prepared data | Rust head + same op body | 97 | `LaunchInput` stays; the wire arm is dropped in 97.3 |
| `steamBridgeSessionEvent` frames to TS reactions | reactions inside `session/effects.rs` | 97.2 | The frame, its zod schema and `registerBridgeSessionEvents` retire |
| Plain-wrapper `unzip` child | in-process `zip` | 97.1 | one fewer spawn and Registrant |
| Forwarder `steamclient64.dll` (Phase 52) | genuine Valve client + loader trampoline + `lsteamclient` | Phase 56 | Phase 97 keeps this boundary; the forwarder stays removed (D-14, D-20 of 56) |

**Deprecated/outdated:** the CONTEXT line "the overlay env is already Rust" (it is the GStreamer overlay; see Pitfall 4); `launchTarget.ts`'s own comment "deleted by 96" (the KEPT list and a 97 row say 97).

## Known Fixes Data Model (SC4)

The user-visible "known fixes" are data layers read by Rust today:
- **Tier-1** `<appId>-steam.json` (bundled `public/fixes/`, local `fixes/local/`, remote layer): `envVariables`, `winetricks`, `runInPrefix`, `launchArgs`, `exeOverride` (contained to the install root), `drm: "ceg"`, `macArch` hint, `notes`. Reader: `gamelib_knownfix::reader` [VERIFIED: `lib.rs`/`reader.rs` exist; TS `readKnownFixes` is the twin].
- **Tier-2** `<appId>-steam.profile.json` (bundled and local only, never remote): `registry`, `dllOverrides`, `overlays` (GStreamer), `shimFeatures` (`wgl.hideExtensions`, 1 to 16 patterns each `^[A-Za-z0-9_]{1,62}\*?$`, becoming `fix.<feature>=<value>` cfg lines), the Steam-overlay-off flag (D-03 of 60).
- **Code tables in TS to port:** `BRIDGE_BOTTLE_DLL_OVERRIDES` (one entry: `'3410180'` -> `nvapi64`, exe `Overlooting.exe`, an HKCU `AppDefaults\<exe>\DllOverrides` `reg add`, `/f`, idempotent), the GameMaker D3D11 detector (`CX_GRAPHICS_BACKEND=dxvk` when unset by user env and tier-1, only for CrossOver), `knownFixSaysCeg`.
- **Bundled files today:** `1603180`, `200510`, `203140`, `205930`, `284100` (profile), `3205720`, `402060`, `57300`, `63000` (+ profile) [VERIFIED: `ls public/fixes`]. **None exists for Grim Dawn (219990), Raft (648800) or Ranch Simulator (1119730)**, so SC1/SC4 for those three is the DRM-mode path plus whatever local layer the operator has, not a bundled fix. "Known fixes apply per game" is proven at the gate on a title that has one (for example HOARD 63000's `shimFeatures`, or Mining Mechs 1603180's `CX_GRAPHICS_BACKEND`), and by goldens for every tier.
- **Precedence to keep:** user env > tier-1 > GameMaker default; tier-1 env follows the user's own entries; `setupWineEnvVars` (`CX_BOTTLE`) still wins so a fix cannot redirect the bottle; winetricks verbs re-run every launch (no ledger, D2); the applier never rejects (a fix failure logs and the launch continues, so it can never mark the bridge failed).
- Existing Rust: `apply_bridge_registry_fixes`, `resolve_known_fix_overlay_env`, `resolve_exe_override`, `read_launch_overrides`, the reader, `report`. **Missing in Rust:** the applier orchestration (verbs through `gamelib-wine`, `runInPrefix` with containment, tier-1 env shape rule, the merge order), `steamShimFeatureCfgLines`, the DLL-override table, GameMaker detection, `knownFixSaysCeg` for the bridge head (direct.rs has `KnownFixDrm`). `gamelib-launch/src/prepare/install_fixes.rs` is the non-Steam analogue to read first, but its own header says it cannot be reused as is for the bridge bottle (same reason as TS: it resolves the game's own settings, not the bridge bottle).

## DRM Boundary Rules that Constrain the Port

Binding on every plan [CITED: `bridge-steam-drm.md` Requirements; CONTEXT carried-forward]:
1. **Every DRM answer comes from a genuine Valve client**: the signed-in Mac Steam (SteamStub mode) or genuine Windows Steam (CEG, bottled fallback). GameLib never answers a DRM check itself.
2. **In bounds:** fetch `steamclient64.dll`, `tier0_s64.dll`, `vstdlib_s64.dll` from Valve's own CDN onto the user's machine (never shipped or redistributed); rewrite that genuine client's exports **in memory** to jump to `lsteamclient` (the ntdll loader detour, applied to a **clone**).
3. **Out, always:** patching or editing game exes (including SteamStub flags), decrypting DRM payloads or `SteamDrmp.dll`, any stand-in answering Steam's private protocols (`Steam3Master` IPC, a fake `ISteamClient`, a hand-built CEG `STEAMSTART` answer). The `.bind` header read is diagnostic, read-only.
4. **Never modify the user's CrossOver in place**; the clone is an APFS clone under the app folder, `0700` root, re-hashed on every launch. Never re-sign inside a copied `.app`.
5. **`lsteamclient` is under the Steamworks SDK licence**: an on-demand, separately licensed component, unsigned `.so`, never linked into GPL code, never inside the signed `.app`. Catalogue shipped in the signed app; fail closed (`component-missing`, `component-verify`).
6. **Do not register the genuine client without the trampoline**; **do not create `HKLM\Software\Valve\Steam`** in a bridge bottle (CEG then runs `steam.exe -applaunch`); HKCU only.
7. **Do not route ordinary (non-`.bind`) titles through `lsteamclient`**; CEG (`drm-wrapped`) stays on bottled Steam. Do not plan any work that depends on STEAMSTART capture and replay.
8. Never commit a `.STEAMSTART` file or a whole-library census; redact identity values from committed env evidence.
9. **Verification is strict**: in DRM mode there is no shim HELLO; the evidence is the `[bridge-drm]` anchor plus a `role=game` lsteamclient trace (first `CreateInterface` and a game-originated call beyond init). Reaching the menu, helper-originated calls and Mac Steam's "In-Game" never count.
10. **Per-build fragility:** the ntdll detour is derived per CrossOver build; the only pinned build is `26.3.0.39832`, which is also what is installed on this Mac [VERIFIED: `defaults read ... CFBundleVersion` = 26.3.0.39832; `NTDLL_PATCH_ROWS` single key]. A different CrossOver fails closed (D-08).

## Overlay Mechanics (SC2)

[CITED: `steam-overlay-in-bottles.md`; VERIFIED against `overlayRunnerClone.ts`, `overlayAttachWatch.ts`, `bridgeSessionReactions.ts`]
- **Inject, don't spawn:** load `steamloader.dylib` + `gameoverlayrenderer.dylib` (with `SteamOverlayGameId`) into the game process; Mac Steam attaches `gameoverlayui` itself.
- **Channel = `CX_ENV` on a cloned runner**: tokens `DYLD_INSERT_LIBRARIES='<overlay_shim.dylib>:$SBIN/steamloader.dylib:$SBIN/gameoverlayrenderer.dylib' SteamOverlayGameId=<appid> SteamGameId=<appid> SteamAppId=<appid>`; the shim goes **first**; the Steam dylibs come from the user's own Mac Steam (`.../Steam.AppBundle/Steam/Contents/MacOS`), so nothing of Valve's is redistributed.
- **Runner:** the overlay-only clone (policy `Overlay`): clone only the inner `SharedSupport/CrossOver`, re-sign **both** loaders with every stock entitlement kept plus the dyld one.
- **Metal fix:** NotProton's `overlay_shim` (GPLv3, built by GameLib's pipeline, never NotProton's prebuilt) fixes the 10-bit `RGB10A2Unorm` layer; `overlay_commit=missing` is normal with it. Path comes from `deps.paths.builtOverlayShimPath` (shell-provided).
- **Policy:** default on for darwin; `steamOverlayOverride` of `automatic|on|off` per title; a known fix can turn it off and the **user wins both ways**; non-darwin disables.
- **Fallback engine** (Wine-Staging + DXVK): same values as plain env vars (CX_ENV is ignored there).
- **Fail-open vs fail-closed (discretion item 4): keep both.** The overlay is a nicety (`OVERLAY_STEPS`: steam-dylibs, shim, crossover-detect, clone, resign, env; a failed step shows a notice and the launch continues without the overlay), the DRM component is the launch itself (D-13 of 56). I found no reason to change either; the Rust port of `notifyOverlaySetupFailed` stays notice-only.
- **Attach watch (diagnostic only, no UI):** poll Mac Steam's `console_log.txt` every 1 s for 10 s (30 s in DRM mode, where the `steam.exe` helper hop attaches about 13 s in), one 64 KiB tail read per second, log exactly one line: attached or not attached. In Rust it holds a Registrant and ends on the shutdown token.
- **Abnormal-exit notice:** a game seen and then gone within 30 s of start (`OVERLAY_ABNORMAL_EXIT_WINDOW_MS = 30_000`), non-zero or unknown wrapper code, with a 3 s wrapper grace (`OVERLAY_EXIT_GRACE_MS = 3000`); text pointer to Run > Steam overlay; never retries, never changes settings.
- **Out of reach:** non-GPU 2D titles (SDL 1.2 windib/GDI) never attach (Valve's renderer hooks only GPU presents); not a regression.

## Open Questions (RESOLVED)

All questions were resolved at plan time on 2026-12-13. The answers are recorded in `97-CONTEXT.md` (Planning-time decisions, D-13 to D-16) and in the ROADMAP 97-family sections.

1. **Where does the pre-launch update gate run? (BLOCKING for the head plan)**
   - **RESOLVED (D-14):** Option A. The gate stays a TS pre-step in the 98 router, its rows are re-dated to 93, and ROADMAP SC4 is amended (it now sits in 97.3 SC4).
   - What we know: the gate needs (a) queue facts only the TS queue holds and (b) a queue add on "Update now"; Rust never calls TS; Phase 93 (download manager) is not planned; Rust's `steaminstall_update_prompt_plan/answer` already decide, TS only shows the dialog and queues. The dedupe of in-flight native installs is also TS state.
   - What's unclear: whether the operator accepts a TS step in front of Play.
   - Options: **(A, recommended)** keep the gate as a TS pre-step in the 98 router, called only when `steamlaunch_launch_route` answers a bridge route, then `steamlaunch_play`; re-date `gateBridgeLaunchOnUpdate`, `steaminstallUpdatePromptPlan/Answer` and their parsers to 93 (the queue's phase) and amend SC4's "all remaining bridge TypeScript" the way D-964-02 did. **(B)** Rust runs the dialog (Rust `dialogs` exists) and sends a one-way frame `steamBridgeQueueUpdate` for the add, and treats the queue facts as unknown (never blocks on missing facts); this is a new sidecar handler that 93 then replaces, and it silently drops the "already queued/running" guard. **(C)** ship the head with the gate answering "launch" (a silent behaviour loss; not recommended).
   - Recommendation: **A**, operator confirms before `/gsd-plan-phase`.

2. **What replaces `runBridgeDrmPrefetch` and `liveLaunchPhase` for the 98 drivers?**
   - **RESOLVED (D-15):** a dedicated `steambridge_drm_prefetch` op, plus the three-line driver edits. `liveLaunchPhase` callers call `steambridgeSessionPhase` directly. This is owned by 97.1 (97.1 SC3).
   - What we know: both drivers call `runBridgeDrmPrefetch` after Rust's install/update answer `drmPrefetch`; `bridgeMaintenanceDriver.ts` and `steamEngineDeps.ts` call `liveLaunchPhase`; the drivers stay 98 (D-964-01, D-03).
   - Recommendation: a dedicated Rust op `steambridge_drm_prefetch` (smaller blast radius than folding the download into `steambridge_install`/`_update` and re-recording `install_flow`/`update_flow`), and a three-line edit in each driver to call its shim (progress frames `drm-setup` come from Rust). `liveLaunchPhase` has no logic of its own, so the drivers call `steambridgeSessionPhase` directly (the shim row stays 98). The planner records both edits as carry-forward tasks in the receiving PLAN.md (token-economy rule).

3. **SC4 wording versus D-03.** STATE already records that SC4 "excludes the router-layer drivers dated 98" [VERIFIED: STATE.md 96.4-11 decision line]. Also note the **ROADMAP Phase 98 success criteria never name the Steam router or the drivers** (`steamRouter.ts`, `bridgeInstallDriver.ts`, `bridgeMaintenanceDriver.ts`, `installFlight.ts`, `bottleInstallRoute.ts`, the session-shim holders): nobody is currently tasked with deleting them. Flag for the ROADMAP owner; not a 97 task.
   - **RESOLVED (D-14, ROADMAP):** SC4 moved to 97.3 SC4 and was amended. It excludes the update-gate rows re-dated to 93 and the router-layer rows dated 98. That Phase 98's criteria never name the Steam router and drivers stays a ROADMAP-owner note, not a 97 task.

4. **`FailedThisSession` and `fallbackAvailable`.** The 96.3 UAT decision (2026-12-12) was "a notice that offers the bottle (the user chooses), not an automatic reroute"; D-12 (2026-12-13, later, locked) says "retries the bridge and shows the bridge's own failure notice". Both agree nothing goes to bottled Steam silently. Recommendation: follow D-12, keep `steamBridgeSetupRequired` `fallbackAvailable: true` for `bridge-launch-failed` and `win64-no-shim` so the user may still choose the bottle (the existing "Try the bridge anyway" / fallback UI), and have the plan state it in one line. Confirm in the plan, not as a blocker.
   - **RESOLVED (accepted default, CONTEXT planning-time decisions):** follow D-12 and keep `fallbackAvailable: true` for `bridge-launch-failed` and `win64-no-shim`. This is stated in 97-08.

5. **D-10(b), which to pick: drop the stale `knownBadReason` or show the notice.** Recommendation: **drop it** on the user-forced-bridge row. Why: `knownBadReason` is non-null only on rows after row 4, and row 4 returns first unless `user_route == Bridge`; row 6 (`UserForcedBridge`; row 5 `Win64NoShim` also carries it, and D-12 changes that row anyway) is the row that carries it for a CEG title, with `notice_required: false` (`route.rs:552, 587-594`) [VERIFIED]. The UI shows the known-bad line only when `payload.knownBadReason !== null && payload.reason !== 'known-bad'` (`SteamBridgeRouteNotice.ts:134`), so on a forced bridge a stale reason produces a "this will not work" line next to a notice the player already dismissed. The player explicitly chose; nagging again contradicts D-51-11 ("honoured"). The launch still logs "the user forced the bridge -- continuing" for CEG (`persistBridgeDrmSignal`), so the evidence trail stays. Re-record `route--row4-ceg-user-forced-bridge-falls-to-row6` as a delta.
   - **RESOLVED (D-16):** drop it. The re-recording is a documented delta in 97-04.

6. **Where the per-app runner state lives in Rust.** TS keeps `DrmBridgeRunners` (an in-memory map `appId -> {kind: 'drm'|'overlay', runner}`) read by `getBridgeBottleSettings`. Recommendation: a field on the head's context (a `RunnerRegistry` beside `Registry`), cleared when the session ends, not in the session record (a TCP launch swaps a stale DRM runner out before the session begins, `hadDrmRunner` logic). Plan-time decision for the head plan.
   - **RESOLVED (accepted default):** a `RunnerRegistry` on the head context, in 97-09.

7. **Does the census move to Rust now?** Recommendation: **yes**, move the DRM trace grammar and anchor parser to `drm/trace.rs` (the Rust session becomes both the writer of `[bridge-drm]` and `bridge drm [<appid>]:` lines and, through a `gamelib-steambridge-cli drm_evidence` op, their only reader), re-point `meta/bridgeCensus.ts` (it already shells out to the steambridge CLI for coverage), and delete `drmTrace.ts` in 97.3. A TS copy kept "only for the census" would be the one remaining 97 file with no owner in 98/99. Cost: one CLI op and a `drm_log_contract.rs` test.
   - **RESOLVED (accepted default):** yes. The `drm_evidence` CLI op is in 97.1, and `drmTrace.ts` is deleted in 97.3.

8. **DRM Valve unzip.** Assumption A5: `unzip_entry_named` handles the `bins_win64.zip.<sha1>` layout and the three hostile fixtures; if it cannot refuse a symlink entry, spawn `/usr/bin/unzip` through `gamelib-proc` (Helper) as D-09 permits.
   - **RESOLVED (deferred to 97.1):** the A5 check, with the `/usr/bin/unzip` fallback through `gamelib-proc` (Helper) permitted by D-09, belongs to 97.1's Valve-client plan. No 97 plan depends on it.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | The phase is about 26 to 33 plans (family of four parts) | Sizing | Wrong split proportions; the operator approves the split anyway (D-01) |
| A2 | `reqwest` and `libc` can become direct deps of `gamelib-steambridge` with the same features as `gamelib-engine` without a lockfile change | Standard Stack | A `Cargo.lock` diff and a `deny.toml` re-check |
| A3 | Dropping `knownBadReason` on the forced-bridge row is what the player should see | Open Question 5 | A re-record of one delta case |
| A4 | Keeping `fallbackAvailable: true` on `win64-no-shim` and `bridge-launch-failed` is consistent with D-12 | Open Question 4 | A renderer-visible button that D-12's author meant to remove |
| A5 | `gamelib_depot::container::unzip_entry_named` refuses the hostile fixtures the TS `unzip` path handled | Open Question 8 | One spawn stays (Helper) |
| A6 | The update gate recommendation (A) is acceptable to the operator | Open Question 1 | Re-plan of the head's gate task |
| A7 | Per-app runner state belongs on the head context, not the session record | Open Question 6 | A moved field |
| A8 | Most `steamServicesShimSchedule` session-shim rows re-date to 98 by last caller | TS inventory E | The deletion list in 97.3 is shorter than the row count suggests |
| A9 | The `plist` crate is not needed (entitlement text parsing stays via `run_tool`) | Standard Stack | A new direct dep if the strict parser proves hard to port |
| A10 | The live gate can run on this Mac (CrossOver 26.3.0.39832, Mac Steam running, five bottles) | Environment Availability | Gate is blocked if CrossOver auto-updates before the gate |

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| CrossOver | DRM clone, overlay clone, every bridge launch | yes | 26.3.0.39832 (equals the only `NTDLL_PATCH_ROWS` key and `TESTED_CROSSOVER_BUILDS`) | none; a different build fails DRM closed (D-08) |
| Mac Steam, signed in, running | DRM mode (`steamclient.dylib` present at `~/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS/`), overlay, helper | yes (`steam_osx` pid 62519 at check time) | n/a | none for the gate |
| Bottles `GameLibSteamBridge-{219990,648800,1119730,206060,1284190}` | live gate | yes (all five listed) | n/a | none |
| rustc / cargo | all Rust work | yes | 1.99.1 / 1.99.1 (crate needs 1.89) | none |
| node / pnpm | jest, gates, census, build scripts | yes | v22.23.4 / 10.28.0 | none |
| `build/steamclient-layer/...` (detour payload, component archive) in **this worktree** | the real-CrossOver tests, the component catalogue check | **no** (exists only in the main checkout) | n/a | copy or rebuild with `meta/buildSteamClientLayerArchive.ts`/`buildLsteamclient.ts` before Wave 0 |
| `src-tauri/target` build cache | fast `cargo test` | yes (`debug`, `tmp`) | n/a | cold build otherwise |
| Existing `steam-bridge/{drm,overlay}` app data | reuse of runner clones, cached Valve client | yes | traces and clones present | rebuilt on first launch |

**Missing dependencies with no fallback:** none for planning. **With fallback:** the worktree's `build/steamclient-layer` (copy from the main checkout).

## Validation Architecture

### Test Framework

| Property | Value |
|----------|-------|
| Framework | Rust `cargo test` (per-crate integration tests, golden loader `tests/common/mod.rs::load_family_in`); jest for schedules, port-complete gates, censuses and the TS oracle recorders |
| Config file | `src-tauri/crates/gamelib-steambridge/Cargo.toml`; `jest.config.js` |
| Quick run command | `cd src-tauri && cargo test -p gamelib-steambridge --test <family> 2>&1 \| tail -40` (the narrowest family) or `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLaunchPortComplete.test.ts 2>&1 \| tail -40` |
| Full suite command | `cd src-tauri && cargo test -p gamelib-steambridge -p gamelib-steamlaunch -p gamelib-steaminstall -p gamelib-steamsvc -p gamelib-engine -p gamelib-proc -p gamelib-knownfix 2>&1 \| grep -E "test result\|FAILED\|panicked" \| tail -40`, then `pnpm check:ipc-contract && pnpm codecheck && pnpm lint && pnpm planning-gates && pnpm find-deadcode 2>&1 \| tail -40`, then `pnpm test 2>&1 \| tail -40` |

Known noise (96.4-VALIDATION): the host-dependent `cargo test --bin gamelib-shell` failure `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`; two `clippy::type_complexity` warnings in `steambridge_dispatch.rs`; the flaky `session::launch::tail_tests::the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record`. Run `pnpm gen:ipc-contract` (never bare `cargo fmt`, it rewrites `ipc_contract.rs`) after any channel change.

### Phase Requirements to Test Map

| Req / SC | Behavior | Test Type | Automated Command | File Exists? |
|---|---|---|---|---|
| STM-05 / SC1 | Grim Dawn, Raft, Ranch Simulator launch and stay bridge-verified | live gate (manual, `97-UAT.md`) after `pnpm bridge-census`; unit: `drm_log_contract.rs` (anchor + `role=game` lines attributed by the census patterns) | `pnpm bridge-census`; `cargo test -p gamelib-steambridge --test drm_log_contract` | Wave 0 |
| SC1 | DRM setup order and failure arms (steam-check, crossover-allowlist, component, runner, valve-client, bottle-stage) | golden replay over scripted ports (`drm_setup` family) | `cargo test -p gamelib-steambridge --test golden_drm_setup` | Wave 0 (recorder over the TS `drmLaunchSetup`) |
| SC1 | ntdll patch is byte-exact | vector test + real-CrossOver test reproducing `patchedSha256` | `cargo test -p gamelib-steambridge ntdll`; `GAMELIB_REQUIRE_REAL_CROSSOVER=1 ...` | Wave 0 (needs `build/steamclient-layer` in the worktree) |
| SC1 | Valve URL allowlist, manifest and zip handling incl. hostile fixtures | vectors from TS + the three `bins_win64.*.fixture.zip` | `cargo test -p gamelib-steambridge valve_client` | fixtures exist (TS dir); Rust copies Wave 0 |
| SC1 | DRM env, command prefix, registry argv, `drmBottleWinPath` | pure vectors recorded from TS (`buildDrmLaunchEnvironment` etc.) | `cargo test -p gamelib-steambridge --test golden_drm_env` | Wave 0 |
| SC1 | stage/restore tree results | tree-manifest goldens (`fixtureTrees.treeManifest`) over a fake bottle | `cargo test -p gamelib-steambridge --test golden_drm_stage` | Wave 0 |
| SC2 | Overlay tokens, merge, policy, attach regex, exit-notice window, wine-log sink | vectors + golden (`overlay` family) | `cargo test -p gamelib-steambridge --test golden_overlay` | Wave 0 |
| SC2 | Shift+Tab overlay opens on one TCP and one DRM game | **manual only**: pixel evidence is unreliable (spike 062); operator verifies; evidence = `vmmap`, Steam `console_log.txt` attach line, shim trace | `97-UAT.md` items | n/a |
| SC3 | DRM launch trace equals the previous trace shape | census + log-contract test; TS grammar vectors replayed against `drm/trace.rs` | `cargo test -p gamelib-steambridge --test golden_drm_trace` | Wave 0 |
| SC4 | per-game known fixes apply (tier-1 env/verbs/runInPrefix/args/override, tier-2 registry/dllOverrides/overlays/shimFeatures, DLL table, GameMaker default) | golden family `known_fixes` recorded from `applySteamBridgeKnownFixes` | `cargo test -p gamelib-steambridge --test golden_known_fixes` | Wave 0 (`steamBridgeKnownFixes.test.ts` exists as a unit test, not a recorder) |
| SC4 | Four verdict writers | replay the deferred steps (10) already recorded | `cargo test -p gamelib-steambridge --test golden_verdict` (drop `DEFERRED_OPS`, `DEFERRED_STEPS = 10`) | goldens exist |
| SC4 | head arms (TCP plain, no-steam-api, withheld, without-Steam, DRM, overlay, shim error, CEG refusal, exe unresolved, bottle absent) | golden family `launch_head`: the `LaunchInput` and ordered effects the head produces, recorded from the TS `launchBridgeGameBody` | `cargo test -p gamelib-steambridge --test golden_launch_head` | Wave 0 |
| SC4 | D-10/D-12 route, install-route and direct-launch changes | delta entries in `golden_route.rs`, `golden_install_route.rs`, `golden_direct_launch.rs`; `bottled_no_widening.rs` updated in the same plan | `cargo test -p gamelib-steamlaunch --test golden_route --test golden_install_route --test golden_direct_launch --test bottled_no_widening` | goldens exist; deltas Wave 0 |
| SC4 | D-11 (path confined, `O_NOFOLLOW`, planted symlink refused, foreign bottle refused) | Rust unit tests | `cargo test -p gamelib-steambridge --lib prod::` | Wave 0 |
| SC4 | all remaining bridge TS and registrations deleted | jest gates: every `deletedBy: 97` row gone, DELETED/FORBIDDEN lists final, channel counts lowered with history lines | `pnpm exec jest steamLaunchShimSchedule steamServicesShimSchedule steamLibShimSchedule engineWineShimSchedule launchPortComplete steamLaunchPortComplete steamBridgeInstallPortComplete sharedBridgeBottleRetired`; `pnpm find-deadcode`; `pnpm check:ipc-contract` | exists; edited |
| Shutdown contract | DRM downloads, clone, attach watch each hold a Registrant and stop on shutdown; spawns are Helper | extend `tests/shutdown*.rs` and `gamelib-proc` orphan harness (mechanism only) | `cargo test -p gamelib-steambridge --test shutdown -p gamelib-proc` | Wave 0 |

### Sampling Rate
- **Per task commit:** the narrowest `cargo test -p <crate> --test <family>` or the one jest file touched, plus `npx prettier --check` over the exact paths written (after `--file-info`; `.planning/**` is prettier-ignored, say so and omit it there).
- **Per wave merge:** the schedule/port-complete jest set, `pnpm check:ipc-contract`, `pnpm find-deadcode`, and the Rust crates the wave touched.
- **Phase gate:** full suite green, `pnpm planning-gates` green, `pnpm bridge-census`, then the live gate recorded in `97-UAT.md`. Max feedback latency 60 s per task.

### Wave 0 Gaps
- [ ] New TS oracle recorders (the rigs were deleted in 96.2/96.3): `launch_head` (head arms), `drm_setup`, `drm_stage` (stage/restore/registry over a fake bottle with tree manifests), `drm_env` + `drm_trace` vectors, `overlay` vectors, `known_fixes`, `direct_bridge_verdict`, `notices` copy. Each family needs `MANIFEST.json {count, floor}` and a floor in the test itself (82 D-05).
- [ ] `tests/drm_log_contract.rs` (mirror `helper_log_contract.rs`).
- [ ] Worktree prep so the real-CrossOver tests run (copy `build/steamclient-layer/` from the main checkout) and a `GAMELIB_REQUIRE_REAL_CROSSOVER=1` guard so a skip is a failure on the gate machine.
- [ ] Move the `GATE_TAGS` literal off `harness.ts` before the rig is deleted (Pitfall 7).
- [ ] `steamclientLayerCatalogue.json` and the jest equality test (the `knownFixOverlayCatalogue` pattern).
- [ ] Live-gate contract authored by a plan that does **not** run it, with the Structural Reachability Review (seven tests, a table of REACHABLE / IMPOSSIBLE / CONDITIONAL with evidence) [CITED: `live-gate-contract-authoring.md` Section 2, standing rule D-E].

Live gate shape (D-04 to D-06): preflight (a clean app instance, `pnpm tauri:dev`, Mac Steam signed in, no leftover wineservers, offline items only with the network off for the action, then on), `pnpm bridge-census`, then per title Play, verify, Stop, relaunch: Grim Dawn 219990, Raft 648800, Ranch Simulator 1119730 (DRM: `[bridge-drm]` anchor plus `role=game` lsteamclient trace), Avernum 6 206060 and The Planet Crafter 1284190 (TCP: HELLO plus clean init), the overlay on Avernum 6 or Planet Crafter (TCP, CX_ENV clone) and on Grim Dawn (DRM), one title with a per-game known fix. UAT items must keep the `### N.` / `expected:` / `result:` shape. If the Planet Crafter in-game quit freeze reproduces, note it (deferred todo), do not fail the gate on it.

## Security Domain

`security_enforcement` is not set in `.planning/config.json`, so it is enabled.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no (Steam sign-in untouched) | n/a |
| V3 Session Management | no | n/a |
| V4 Access Control | yes (own-bottle and own-root confinement) | `bridge_bottle_name_for(app_id)` equality, `parent_is_within_bottle`, trace-root confinement (D-11) |
| V5 Input Validation | yes | strict `deny_unknown_fields` decode and UTF-16 bounds for `LaunchInput`; appId `^[0-9]{1,10}$`; CrossOver build regex; CX_ENV rejects `'`; wine log name shapes |
| V6 Cryptography | yes (verification, never hand-rolled) | `sha2` for the manifest `sha2`, component archive and per-file pins, ntdll clean/payload/patched hashes; TLS via `reqwest` rustls |
| V10 Malicious Code | yes | downloaded Valve DLLs and the `lsteamclient` component are untrusted until hashed; fail closed |
| V12 Files and Resources | yes | `O_NOFOLLOW`, regular-file `fstat`, bounded downloads (`MAX_VALVE_PACKAGE_BYTES` 200 MiB, DLL 128 MiB, manifest 512 KiB), zip traversal and symlink refusal, 0700 roots |
| V14 Configuration | yes | allowlisted CrossOver builds; `unsupported-crossover` closed |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Tampered Valve client or component in transit or cache | Tampering | three-host allowlist, TLS, no redirects, manifest `sha2`; component catalogue pins archive and every file; re-hash on every use |
| Re-signed loader with dyld env and library validation off widens trust | Elevation of Privilege | clone only, `0700` root, re-hash on every launch, never re-sign inside `.app`, strict five-key set for DRM; documented trust widening (THIRD-PARTY-NOTICES) |
| Symlink or path swap into the wine log or a bottle write | Tampering | D-11 confinement + `O_NOFOLLOW`, atomic same-dir temp + rename inside a resolved real parent |
| Hostile zip or tar (traversal, symlink, bomb) | Tampering / DoS | `unzip_entry_named` cap, strict tar.gz reader, `EXTRA_UNCOMPRESSED_BYTES` bound |
| Log or frame leaking paths, secrets, `.STEAMSTART` env block | Information Disclosure | log words and appIds only (T-28-04); never commit `.STEAMSTART`; helper secret never an input, answer, frame or log word |
| Unbounded in-flight download or watch at quit | Denial of Service | every task holds a `shutdown::global()` Registrant and refuses new work on shutdown; exit work fits the 5 s budget |
| A frame from outside forging session events | Spoofing | the `steamBridgeSessionEvent` frame is shell-originated and validated; it is deleted in 97.2/97.3 because the reactions run in Rust |

## Sources

### Primary (HIGH confidence, read this session)
- `.planning/phases/97-.../97-CONTEXT.md`, `STATE.md`, `ROADMAP.md` (97, 93, 98 blocks), `REQUIREMENTS-v0.11.md` (STM-05)
- `.planning/phases/96.4-.../96.4-CONTEXT.md`, `96.4-RESEARCH.md` (sections C to F), `96.4-VERIFICATION.md`, `96.4-VALIDATION.md`
- `.claude/skills/spike-findings-gamelib/references/bridge-steam-drm.md`, `steam-overlay-in-bottles.md`, `bridge-engines-and-game-fixes.md`, `live-gate-contract-authoring.md`
- TS: `bridge/**` (all of `drm/`, `overlay/`), `gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`, `gameBridgeLaunchGate.ts`, `bridgeKnownFixes.ts`, `gameDrmLaunch.ts`, `bridgeInstallState.ts`, `drmKnownFix.ts`, `session/launchShims.ts`, `router/steamRouter.ts` (grep), the six schedule/port-complete tests
- Rust: `gamelib-steambridge` (`lib.rs`, `session/mod.rs`, `session/launch.rs`, `verdict.rs`, `prod.rs` wine log, `bottled/launch.rs`, `bottled/facts.rs`, `tests/golden_verdict.rs`), `gamelib-steamlaunch` (`play.rs`, `route.rs`, `direct.rs`), `gamelib-engine/src/crossover/*`, `gamelib-knownfix` (`catalogue.rs`, layout), `gamelib-depot/src/steam_api_pin.rs`, `src-tauri/src/steambridge_dispatch.rs`, `native_router.rs`
- Registry check: `gsd-tools query package-legitimacy check --ecosystem crates reqwest zip sha2 libc`

### Secondary (MEDIUM confidence)
- 96.3 UAT decision quoted from the folded todo `2026-12-11-steam-route-non-drm-reasons-still-route-to-bottled-steam.md`
- Memory notes for live-gate mechanics (dev launch, sidecar rebuild, worktree prep)

### Tertiary (LOW confidence)
- Plan-count estimates (A1) and the recommended options in Open Questions 1, 2, 5, 6 (judgement, operator to confirm)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH - every crate and module read in the tree; no new packages.
- Architecture: HIGH for the landing sites and the hand-off structure; MEDIUM for the sizing and the exact split.
- Pitfalls: HIGH - each was found in source or a gate file this session.

**Research date:** 2026-12-13
**Valid until:** 2026-12-27 (fast-moving: `main` carries phases 93/94/98 work in parallel; re-run the importer pass and the row census before each deletion plan regardless)
