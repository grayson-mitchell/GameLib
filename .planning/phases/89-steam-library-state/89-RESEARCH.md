# Phase 89: Steam library state - Research

**Researched:** 2026-11-28
**Domain:** Moving Steam library, game-session and update-detection state from the sidecar's TS maps into one Rust owner (`gamelib-steamlib`), deleting the Phase 80 state-event handler/outbox/ack/seq, with a read-only TS mirror and write shims for the Steam TS that survives until Phase 90.
**Confidence:** HIGH for the code inventory, field ownership, byte-compat constraints and deletion lists (all read this session). MEDIUM for the actor-shape and window choices (reasoned from in-repo precedent, not benchmarked in Rust). Four CONTEXT premises are contradicted by the code (see "Headline findings"); each carries a recommendation but needs a planner or user decision.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

**Ownership boundary and the TS left for Phase 90**
- **D-01:** **Rust is the only writer. The TS that stays until 90 reads a read-only mirror.** The sidecar keeps a read-only copy of the Steam library and session state that Rust pushes on every change, on the same ordered frame path as `pushGameToLibrary`. Sync readers such as `SteamGame.getGameInfo()` stay sync. Every TS write (about 20 Steam modules today, among them `resumeBreadcrumbs`, `bridgeInstallState`, `gameUninstall`, `gameInstall`, `macArchKnownFix`, `playAdoption`, `queueHeadRevalidation`) becomes a typed async `rustInvoke` shim. The mirror and each shim are schedule-test rows with deleting phase 90 (86 D-05/D-06 pattern; the 85 `storeMirrorSchedule.test.ts` shape). Research lists each sync write site and its async ripple. — **Reversibility:** costly — every Steam TS module that 90 deletes reads through the mirror and writes through the shims until then.
- **D-02:** **A write shim gives read-your-writes.** It resolves only after Rust has applied the change and the mirror holds it (the Rust reply carries the resulting entry, and the shim updates the mirror before it resolves). A caller that awaits its write always reads that write back, which is the same guarantee the current sync Map gives.
- **D-03:** **The owner holds four groups:** (1) the library Map + `steamLibraryStore`, installedMap and refresh; (2) the game-session maps. The Phase 80 R7 direction reverses here: Rust owns `nativeInstallsInFlight`, and the TS push `steampoll_native_in_flight` is deleted. (3) The update-state cache and estimates; the anonymous PICS read is already Rust. (4) Resume breadcrumbs and applying the Mac arch verdict (Phase 80 R5/R6 deferred both to here).
- **D-04:** **Mac arch: Rust owns the state and TS owns the prompt.** Rust writes the verdict into the library entry, `macArchStore`/`steamMetadataStore` and the known-fix report, then emits an event. The i386 recovery prompt and its reinstall through `SteamGame` stay in TS, triggered by that event, until 90 deletes them.
- **D-05:** **The metadata-fetch limiter stays TS until 90.** `pendingFetches`, the 5-slot semaphore and the 15 s timeout in `state.ts` belong to the store-metadata fetch path in `games.ts`, not to library state. They are split off from `SteamLibraryState` and go with 90.
- **D-06:** **Research settles the `steam_metadata` mirror row.** `82-STATE-OWNERSHIP.md` deletes its TS mirror in 89, but the fetch path that writes it stays TS (D-05). Default: those writes go through D-01 shims and the mirror is deleted in 89 as scheduled. If research finds a sync consumer that cannot be shimmed, amend the row to 90 in `82-STATE-OWNERSHIP.md` and `storeMirrorSchedule.test.ts` together.

**Phase 80 open warnings**
- **D-07:** **A-WR-01 and A-WR-02 are verified, then closed.** Both were fixed after the re-review was written: `c4a444479` (other manifests' installdir reduced to the top-level folder; test in `gamelib-steampoll/tests/acf_copies_security.rs`) and `4a4100057` (running poll registered inside `start()`'s state lock; 8-thread barrier test in `tests/install_loop.rs`). The TS bottle path is guarded by C/EXTRA-01 (`gameUninstall.ts` refuses a nested installdir). Research checks each fix against the review's full case list: `Studio/GameB`, `Studio/`, `.\Studio`, the Windows `Studio.`/`Studio ` forms, and the start/stop interleave. Any missing case is added as a test first. Then amend the ROADMAP Phase 89 research flag and record the closure against the Phase 80 review.
- **D-08:** **No retry loop survives; bad events are bounded and logged once.** With the handler and outbox gone, Rust applies poll results to state it owns, in-process. Bounded string fields (`SizeOnDisk`, `buildid` and the like) are truncated, not rejected, so a corrupt ACF still moves install state. A write that fails is logged once per (appId, kind) and dropped, because the next poll tick or reconcile re-derives it from disk. This retires C-IN-04/IN-04 (the poison-event cap) and A-IN-01 (unbounded outbox log growth) together with the outbox.
- **D-09:** **The surviving Phase 80 Info findings become todos, not 89 work:** A-IN-01's `let _ = remove_file` half, A-IN-02 (dead `canon_root.parent()` check), A-IN-04 (`pending_outcome.take()` order), A-IN-05 (`testing` feature in `gamelib-steampoll-cli`) and IN-03 (a cancelled running-poll task emits after `stop()`). Each is filed with the three triage keys. 89 stays a port (88 D-20). If the D-10/D-11 design makes IN-03 impossible, research says so and the todo is closed with that evidence.

**Stale write-back (SC3)**
- **D-10:** **Field ownership: each field group has one writer class.** Install and update fields (installed, path, size, buildid, update state, incomplete) come only from disk via the polls and reconcile. Ownership and metadata come only from Refresh/enrichment. Session status comes only from the session (D-11). Breadcrumb and Mac arch fields come from their own writers. Refresh merges its own fields into the *current* entry when it finishes, so a slow Refresh (up to about 150 s) can never overwrite install state it snapshotted earlier (79-REVIEW WR-01, WR-04). Every D-01 TS write shim is assigned to exactly one group. Research produces that table, and the planner pins it with a test per group. — **Reversibility:** costly — the field-group split is the actor's write API, which 90's ported services call.
- **D-11:** **Run tokens order game status.** Each install or launch run gets a token. A status from a token that is no longer current is dropped, and within a run status only moves forward (launching → playing → done; installing → done). This closes the 80 C-WR-01 shape (a late `launching` overwriting `playing`) for the state the actor owns.
- **D-12:** **Persistence: coalesced atomic writes through the existing Rust StoreHost.** `steam_library` is already Rust-persisted since Phase 85 (RH). A change marks the store dirty, and a short coalescing window (around 250–500 ms; research picks) writes it once, atomically. Exit flushes inside `ExitBudget::DEFAULT` and holds a `gamelib_core::shutdown::global()` Registrant. A Refresh of a large library is one write. The file stays byte-compatible with what the TS writes today.
- **D-13:** **Boot shows the store first and reconciles after.** The persisted store is served immediately so the library renders fast. A bounded reconcile against the ACFs then runs (crash mid-install → incomplete/resumable; a game removed outside GameLib → removed) and pushes corrections through the same event path. This matches today's TS boot order and the bounded-boot rule.

**Live gate**
- **D-14:** **No live gate in Phase 89 (amended 2026-11-24 by `90-CONTEXT.md` D-13).** At the operator's direction, 89 closes on goldens and three-OS CI only: no signed Phase 89 build checkpoint and no `89-HUMAN-UAT.md`. The three items first planned here (Refresh during install then launch; the update badge and update; upgrade and crash survival with the boot reconcile) are merged into the single Phase 90.2 gate (`90-CONTEXT.md` D-12 items 1–3), which installs a signed 90.2 build over a signed Phase 88 build. Because a 90.2 gate failure may trace back to 89, the 89 goldens (D-17) must be dense enough to localise it.
- **D-15:** **The Mac Steam-managed title moves with the gate (amended 2026-11-24).** The one Mac Steam-managed title that proves the shared poll → state path is now in `90-CONTEXT.md` D-12 item 4. Bridge-bottle library-state rows are still pinned by goldens only, and their live proof waits for 95–97.

**Carried forward (already decided, not re-asked)**
- **D-16:** No flag. Each sub-slice's TS is deleted once its goldens pass, and a gate failure is fixed in Rust and never revived (87 D-06, 88 D-18).
- **D-17:** Goldens are recorded from the TS before porting (88 D-11 shape). For a state owner they record the input event sequences (poll results, Refresh results, TS writes) and the resulting library entries, emits (`pushGameToLibrary`, `gameStatusUpdate`, notifications) and store writes, with the Phase 82 D-05 vacuous-pass guards. The existing `steamPollStateEventParity.test.ts` fixture is a starting point, but its handler assertion cannot detect a refusal (80 IN-05). Assert entries, not the `applied` flag.
- **D-18:** Event names and payloads stay the same (`pushGameToLibrary`, `gameStatusUpdate`, the install/update notifications), so the renderer is untouched (86 D-08, 88 D-23).
- **D-19:** A native channel never falls back to the sidecar. Its Rust serde struct is the schema, the zod entry is deleted with the TS registration, and the IPC snapshot is regenerated (83 D-04/D-06/D-07).
- **D-20:** Quirks are copied for parity and each is filed as a todo with the three triage keys. A golden diff never mixes a port with a fix (86 D-03, 88 D-20).
- **D-21:** Rust shutdown contract: any spawn goes through `gamelib-proc`, in-flight work holds a Shutdown Registrant, exit work fits `ExitBudget::DEFAULT`, and boot work is bounded (D-13). Load `Skill("gamelib-conventions")` before planning.
- **D-22:** Two-profile rule: the TS golden harness is isolated with `createFakeHomeProfile()`. Any real-profile arm (for example a real Steam library root) is named and justified.
- **D-23:** Windows and Linux are proven by golden replay on the three-OS CI matrix, and any real-title live check moves to Phase 99 (86 D-16, 88 D-16).
- **D-24:** Amend `82-STATE-OWNERSHIP.md` in one amendment: confirm the 89 rows (`libraryState`, `gameSession`, `update-detection cache`, and the four store mirrors with D-06's possible move), add the D-01 in-memory read mirror as a row deleted in 90, and record that the update-state cache splits from `steam-install-runtime` (still 90).
- **D-25:** v0.11 rules: the live gate is authored before coding, goldens are recorded from TS before porting, and the phase's last plan leaves no TS or registrations for any ported module except the D-01 mirror and its scheduled shims.

### Claude's Discretion
- The crate: a new `gamelib-steamlib` (+cli) as `82-STATE-OWNERSHIP.md` names it, or modules in `gamelib-steampoll`, keeping a one-way dependency (the polls feed the actor, never the reverse).
- The actor shape (a tokio task with a command channel, or a mutex-guarded owner) and op names.
- The mirror's push granularity (per entry or batched per change set) and its frame format.
- The coalescing window inside D-12's bounds, and the reconcile's bound and ordering inside D-13.
- The sub-slice order (research may suggest the owner and mirror first, then the polls feeding it in-process and the handler/outbox deletion, then the update cache, then breadcrumbs and Mac arch).

### Deferred Ideas (OUT OF SCOPE)
- All live proof, including uninstall → Phase 90.2's gate (D-14, amended; `90-CONTEXT.md` D-12/D-13).
- Live bridge-bottle library-state proof → Phases 95–97 (D-15).
- Phase 80 Info findings → individual todos (D-09).
- Any quirk the port copies → individual todos (D-20).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STM-01 | Steam library state, game sessions and update detection run in Rust; the Phase 80 state-event handler and the `polls=ts` fallback are deleted | Owner design and crate choice (Architecture), the write-site inventory and field-group table (D-01/D-10), the deletion list, the four contradicted premises (Headline findings), goldens and gates (Validation Architecture). `polls=ts` confirmed already gone from code. |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- GameLib is an independent project; do not raise deviation from upstream Heroic as a concern. [CITED: CLAUDE.md "Constraints"]
- Steam CM/sign-in/Refresh/enrichment/depot keys are Rust (`gamelib-steamcm` on steam-vent); `gamelib-steamfiles` reads ACF/VDF; Mac Steam bridge path on by default; launch is `shell.openExternal("steam://rungameid/{appId}")`. Do not re-propose rejected Steam stacks. [CITED: CLAUDE.md "Technology Stack (Steam)"]
- Six conventions, load `Skill("gamelib-conventions")` (loaded this session): (1) todo files in `.planning/todos/pending/` carry `severity:`, `platform:`, `ready:` bare/lowercase/in that order; (2) fake-HOME two-profile rule via `createFakeHomeProfile()`; (3) sidecar exit contract: `unref()` every handle and leave no unbounded boot work; (4) Rust: spawn through `gamelib-proc`, hold a `gamelib_core::shutdown::global()` Registrant for in-flight work, fit `ExitBudget::DEFAULT` (5 s total, 3.5 s drains), bound boot work, never `PR_SET_PDEATHSIG`; (5) UAT item shape; (6) every task `<verify>` runs `npx prettier --check` over the exact paths written (check `--file-info` first; `.planning` and `public/locales` are prettier-ignored so the check is vacuous there and must be omitted, not carried). [VERIFIED: Skill gamelib-conventions, read this session]
- Phase 89 has no live gate and no `89-HUMAN-UAT.md` (D-14 amended), so the UAT-shape rule does not apply to 89 artifacts. [CITED: 89-CONTEXT.md D-14]
- GSD commands use hyphens (`/gsd-execute-phase`); `gsd-tools commit "msg" path` sweeps all dirty `.planning`, only `--files` scopes it; three machines run gsd-core. [CITED: user memory index in system context]
- A Rust crate's `rust-version` is `1.77.2` (every crate); a new crate needs its own `-p` entry in `.github/workflows/rust-test.yml` and an `EXPECTED_LOCKFILE_CRATE_NAMES` update in `cargoFeatures.test.ts`. [CITED: src-tauri/crates/README.md section 1 and 8]

## Headline findings (the planner must read these first)

These contradict or sharpen CONTEXT. Each has a recommendation; the starred ones need a user or planner decision because they touch a locked decision (see Assumptions Log).

1. **\* `nativeInstallsInFlight` cannot become an awaited Rust write without breaking the single-flight guard (D-03).** Its entries hold the run's `Promise` and are compared by identity (`nativeInstallsInFlight.get(appId) === entry`), and `installDepotDownload` relies on a *synchronous* check-then-register "before runNativeDepotDownload's first real await" (T-23-12, T-23-15, D-UAT-05). The same is true of `bridgeLaunchesInFlight` (`Promise<boolean>`) and `bridgeLaunchBottles` (identity compare). A promise cannot cross to Rust. Recommendation: these three maps are **join-handle tables, not state**; they stay TS survivors (schedule rows, deleted 90/96). Rust owns the *flags* (native in-flight set + `aborted`, `bridgeFailedThisSession`) fed by an order-insensitive token shim that replaces `MirroredInFlightMap`'s serialised chain. The `steampoll_native_in_flight` channel is replaced, not merely deleted. [VERIFIED: gameInstallDepot.ts:100-130, verifyBridge.ts:54-83, gameSessionState.ts:111-175]
2. **\* The `adoptionState` event cannot be applied by the actor, so one one-way frame survives (D-04 only names the Mac arch event).** The handler's `adoptionState` branch writes `steam_pending_adoption` and `steamInstallRuntime.adoption.signedIn` and pushes `steamAdoptionStatus` (all Phase 90, row `steam_pending_adoption` = 90). Recommendation: the handler file and the `steamPollStateEvent` invoke channel are deleted, but two ack-less shell-to-sidecar `send` frames (`steamAdoptionState`, `steamMacArchVerdict`) replace those two branches, with listeners scheduled for deletion in 90. No outbox, seq or retry is needed because a sidecar death restarts or exits the whole app (R1, `surface_dead_sidecar`) and the events are idempotent. [VERIFIED: steamPollEventRegistration.ts:183-199; adoptionWatch.ts:128-139; adoptionStatus.ts:100-107; lib.rs R1]
3. **\* D-06: `steam_metadata` AND `macArchStore` both have sync consumers that cannot be shimmed in 89.** `steam_metadata`: `bridge/bridgeVerdict.ts` (15 sync accesses, 12 sync read-modify-write writers, bridge 95-97), `gameEligibility.ts`, `installRoot.isBridgeAuthoritativeForInstallState`, `installFormIpc.ts`, `gameInstall.ts`. Amend its mirror row from 89 to **97**. `macArchStore` has **no Steam consumer at all**: its only readers/writers are `backend/macArch/recovery.ts` used by `gog/library.ts:1308`, `legendary/library.ts:733` and the two games modules; the 86-CONTEXT D-27 premise ("macArch ports with Steam library state") is wrong. Amend its mirror row from 89 to **92**, and D-04's "Rust writes macArchStore" does not apply to Steam. `steam_library` and `steam_sync` mirrors can be deleted in 89 as scheduled. [VERIFIED: grep + Read this session, see D-06 section]
4. **The 89 CONTEXT/ROADMAP test reference for A-WR-02 is wrong.** The 8-thread barrier test in `tests/install_loop.rs:1285` is `concurrent_uninstall_starts_spawn_exactly_one_poll`, a different finding. The A/WR-02 test is `start_racing_stop_on_other_threads_never_orphans_a_poller` in `tests/running.rs:352-410` (2-thread barrier, 20 rounds x 2000 starts). Both fixes pass today (`cargo test -p gamelib-steampoll --test running --test acf_copies_security`: 28 + 19 passed, run this session). The review's new IN-04 (macOS NFC/NFD case fold) is **not** in D-09's todo list and is not retired by the outbox deletion: file it. [VERIFIED: ran the tests; Read tests]
5. **Refresh builds whole entries and returns them; the actor must merge by field group (D-10).** `assemble_library` builds every owned entry from scratch including `install`, breadcrumb fields and `mac_arch`, from a *snapshot* the TS sent. TS currently patches the staleness with `overlayLiveInstallState`. The new Rust apply merges only the ownership/metadata group into the current entry and never writes `install.*` or `mac_arch` onto an existing one. The `steam_metadata` writes and the `withPlatformCaptureLock` TS mutex stay in TS `applyRustRefreshResult` until 90. [VERIFIED: assemble.rs:178-330; rustRefresh.ts applyRustRefreshResult]
6. **Byte-compat needs ordered JSON, not `serde_json::Value`.** `serde_json` without `preserve_order` sorts keys and the store crate forbids enabling it. The actor must hold entries as `gamelib_store::json::Json` (an `IndexMap` object with `insert_js`). The breadcrumb order the TS writes (`steamResumePending`, `steamResumeTargetSteamappsDir`, `steamResumeInstalldir`, `steamResumeInstalledAtStart`) is **not** alphabetical, so a serde struct or `Value` would change bytes. [VERIFIED: json.rs:1-12; resumeBreadcrumbs.ts:73-83; real profile file shows Refresh-built entries alphabetical, 409 games, 545,793 bytes]
7. **D-12 coalescing conflicts with one crash-survival rule.** `markSteamNativeInstallStarted` must be on disk before `downloadSteamDepots` starts (260821-rb5: a `kill -9` leaves no ACF, so the breadcrumb is the only record). It needs an `Immediate` persist class; everything else can coalesce because disk re-derives it (D-13). [VERIFIED: resumeBreadcrumbs.ts:46-83]
8. **SC1's "update-available badges update live" has no push channel today.** The renderer pulls `getSteamUpdateInfo`. D-18 says the renderer is untouched. Keep the pull; SC1 is met as "no TS state owner". Flag if the user expects a new push. [VERIFIED: SteamUpdateInfo.tsx:44, preload/api/misc.ts:29]
9. **The sidecar mirror must be hydrated by a bounded pull at boot, then kept by rev-ordered frames.** A frame sent before the sidecar exists is dropped silently (`send_frame_to_sidecar` returns on no state). [VERIFIED: engine_dispatch.rs:189-199]
10. **Tests ripple widely.** 67 test files reference `libraryState`, 16 the session maps, 23 `steamLibraryStore`; 13 Rust test files and the replay CLI use `AckMode`/`RecordingHost::state_event`. Size the plans for it. [VERIFIED: grep counts this session]

## Summary

Phase 89 replaces three TS in-memory owners (library Map + persisted `steam_library`, game-session maps, update-state cache) and the Phase 80 TS state-event handler with one Rust crate, `gamelib-steamlib`. The polls (`gamelib-steampoll`) stop sending `StateEvent`s to the sidecar and instead call an in-process `StateSink` trait that the new crate implements, which keeps the D-05 ordering (state applied and `pushGameToLibrary` emitted before the poll emits `gameStatusUpdate` and the notification) without an ack, timeout, seq or outbox. The remaining Steam TS (about 20 modules, all scheduled for 90 or 95-97) reads a rev-ordered read-only mirror and writes through typed `rustInvoke` shims whose replies carry the resulting entry (read-your-writes).

The risky parts are not the poll port. They are (a) the Refresh merge and the field-group write API that Phase 90 will call, (b) byte-compat of `store_cache/steam_library.json` (ordered JSON, `__timestamp.games` stamp, schema strip) under coalesced writes, (c) the promise-bearing session maps that cannot move, and (d) the number of TS tests that seed the Map directly. The plan should record goldens from the real TS first (the TS handler is still the oracle until it is deleted), then build the owner and mirror, then switch the polls, then migrate the TS writers module by module, then delete.

**Primary recommendation:** New crate `gamelib-steamlib` (no `-cli`), a mutex-guarded owner with an ordered effect queue (the `gamelib_store::host::Store` pattern), entries held as ordered `Json`, one `rev` counter, per-op persist class (`Immediate` for the breadcrumb start only, otherwise a 300 ms trailing window with a 2 s cap), `StateSink` in `gamelib-steampoll`, and keep the three promise-bearing maps as scheduled TS survivors.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Library entry state and field-group writes | Rust `gamelib-steamlib` (owner) | Sidecar read-only mirror | D-01: Rust sole writer; sync readers need a mirror |
| Persistence of `steam_library` / `steam_sync` / Rust-origin `steam_metadata` keys | Rust `gamelib-store` StoreHost (disk writer, already RH since 85) | Owner schedules the writes | Atomic write plus `__timestamp` stamp already exist; owner adds coalescing |
| Poll results to state | Rust `gamelib-steampoll` (observe) then `StateSink::apply` | — | Polls feed the owner, never the reverse |
| `pushGameToLibrary`, `gameStatusUpdate`, notifications | Rust (`FrontendEmitter`, `PollHost::notify`) | — | D-18: renderer untouched; order must hold |
| Refresh orchestration (lease, CM, metadata fetch lock) | Sidecar TS until 90 | Rust `steamcm_refresh` (already Rust) | Out of scope (Steam services = 90) |
| Refresh result application (entries, `syncedAt`) | Rust owner (`steamlib_apply_refresh`) | TS applies `steam_metadata` writes under its lock | D-10: merge by group; metadata store + lock stay TS |
| Single-flight join tables (promise maps) | Sidecar TS (survivor) | — | Promises cannot cross; sync check-and-set guard |
| In-flight flags, bridge-failed set, run tokens | Rust owner | TS shim | State, not handles |
| Update-state cache + decision function | Rust owner | TS gathers observations (ACF fields, PICS answer, Steam-running) | PICS client, bottle paths, process probe are TS services until 90 |
| Mac arch verdict state | Rust owner (library entry, `steam_metadata` sub-keys, known-fix report) | TS owns i386 prompt/reinstall via event | D-04 |
| Renderer library hydration | Renderer reads `steam_library` store snapshot directly (unchanged) | `pushGameToLibrary` for deltas | D-18 |

## Standard Stack

### Core (all already in the workspace; no new external packages)
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `gamelib-store` (in-repo) | path | `Store`, `StoreHost`, ordered `Json`, `migrate::strip::strip`, `schemas.json` GameInfo schema | Sole disk writer; `strip` already ports `stripToSchema` for the steam GameInfo [VERIFIED: strip.rs:202, libraries.rs:75-79] |
| `gamelib-info` (in-repo) | path | `cache_view::CacheView`, `js_date_string` (the `__timestamp.<key>` stamp) | TS `CacheStore` semantics over the host [VERIFIED: cache_view.rs:179-195] |
| `gamelib-core` (in-repo) | path | `shutdown::global()` Registrant, `emitter::FrontendEmitter`, `clock::Clock` | Shutdown contract D-21 |
| `gamelib-steampoll` (in-repo) | path | `StateEvent`, `PollHost`, `acf_state`, `format_file_size`, ACF readers | The polls the owner serves |
| `tokio` 1 / `tokio-util` 0.7 / `serde` 1 / `serde_json` 1 | locked in Cargo.lock | async runtime, cancel tokens, wire structs | Same pins as `gamelib-steampoll/Cargo.toml` [VERIFIED: Cargo.toml read] |

### Supporting
| Library | Purpose | When to Use |
|---------|---------|-------------|
| `gamelib-steamfiles` (in-repo) | ACF/VDF readers | Reconcile scans if not reached through `steampoll::acf_state` |
| `gamelib-knownfix` (in-repo) | `report::report_detected_fix(ctx, fix, enabled)` | Mac arch known-fix report. Prefer a small trait seam in steamlib (shell implements) so steamlib does not pull engine/wine/launch transitively |
| `gamelib-testutil::FakeHome` | 0700 fake profile | Rust golden/replay tests |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| New crate `gamelib-steamlib` | modules inside `gamelib-steampoll` | Polls already depend on neither store nor info; putting the owner there pulls `gamelib-store`/`gamelib-info` (reqwest, rustls, flate2 transitively) into the poll crate and makes "polls feed owner, never reverse" a module convention instead of a Cargo fact. 82-STATE-OWNERSHIP and 90-CONTEXT already name `gamelib-steamlib`. **Use the new crate.** |
| `gamelib-steamlib-cli` | none | The README recipe adds a `-cli` only if `meta/` tools need the code headlessly; goldens replay in-crate. A-IN-05 shows the cost of a CLI enabling `testing`. **No CLI.** |
| tokio actor task | mutex-guarded owner + ordered effect queue | See Architecture "Owner shape". **Mutex owner** |
| depending on `gamelib-info` | lift `CacheView` into `gamelib-store` | Lifting is cleaner long term but a refactor outside 89. Depending on `gamelib-info` is one-way (info never depends on steamlib). Note as optional follow-up |

**Installation:** none (workspace crates). Add `gamelib-steamlib` to `src-tauri/Cargo.toml` workspace members and the shell, add `-p gamelib-steamlib` to `.github/workflows/rust-test.yml` and update `EXPECTED_LOCKFILE_CRATE_NAMES` in `cargoFeatures.test.ts`. [CITED: src-tauri/crates/README.md section 1, 8]

**Version verification:** toolchain `cargo 1.99.1` locally; crate MSRV is `1.77.2`, so no `LazyLock`, `Option::is_none_or` or other post-1.77 std API. [VERIFIED: `cargo --version`; Cargo.toml `rust-version`]

## Package Legitimacy Audit

No external packages are installed by this phase (workspace crates and already-locked crates only). If a plan adds one, it must run `gsd_run query package-legitimacy check --ecosystem crates <pkg>` and update `EXPECTED_LOCKFILE_CRATE_NAMES`.

**Packages removed due to [SLOP] verdict:** none. **Packages flagged [SUS]:** none.

## Architecture Patterns

### System Architecture Diagram

```
                      poll tick / ACF scan (gamelib-steampoll)
                                    |
                      pure step -> Vec<Effect>   (Transition{StateEvent, Continuation} kept)
                                    |
                     apply_effects: Frontend/Notify/Log in order;
                     Transition = sink.apply(event).await      (replaces send_with_timeout + Outbox)
                                    |
                     StateSink  (trait in steampoll)  ---- implemented by ---->  gamelib-steamlib Owner
                                                                                   |  lock, mutate by field group,
 TS write shims (rustInvoke steamlib_*)  ------------------------------------->   |  bump rev, build effects
 TS reconcile/refresh/boot (rustInvoke) -------------------------------------->    |
                                                                                   +--> ordered effect queue (under lock)
                                                                                         |-- emit pushGameToLibrary  (FrontendEmitter, inline, in order)
                                                                                         |-- sidecar mirror frame     (writer thread, bounded, rev-ordered, never under the lock)
                                                                                         |-- one-way frames steamMacArchVerdict / steamAdoptionState
                                                                                         `-- persist: dirty flag -> 300 ms trailing window (2 s cap), Immediate for breadcrumb start,
                                                                                             flush at exit (Registrant) -> StoreHost: set games; set __timestamp.games
 apply() returns ApplyOutcome{title, mac_arch_check}  -->  poll then emits gameStatusUpdate + notify (D-05 order kept)

 sidecar (TS): SteamLibraryMirror (ReadonlyMap + rev guard) <-- boot pull steamlib_snapshot (5 s bound) + steamLibraryChanged frames
               sync readers (getGameInfo, getListOfGames, ...) read the mirror; writers call shims and apply the reply to the mirror
```

### Recommended Project Structure
```
src-tauri/crates/gamelib-steamlib/
  src/lib.rs            # Owner, dispatch table (OPS), design record (replaces the stale steampoll R1-R7 record)
  src/entry.rs          # ordered-Json entry, field-group views, clamp/strip, getFileSize via steampoll::format_file_size
  src/groups.rs         # install | resume | owner_meta | mac_arch write ops (the D-10 API Phase 90 calls)
  src/runs.rs           # run-token ledger (D-11)
  src/session.rs        # native in-flight flags + aborted, bridge-failed set
  src/updates.rs        # update-state cache + pure decide(); estimates; picsAt
  src/persist.rs        # dirty/coalesce/flush, Immediate class, Registrant
  src/mirror.rs         # rev, frame build, bounded writer queue, snapshot
  src/reconcile.rs      # boot + focus reconcile (bounded)
  src/mac_arch.rs       # apply verdict, seed from known-fix, event emit
  tests/golden_*.rs, tests/fixtures/golden/<slice>/{cases.json,MANIFEST.json}
src/backend/storeManagers/steam/mirror/   # SteamLibraryMirror + write shims (scheduled rows)
src/backend/testUtils/steamLibOracle/      # TS recorder harness (copy of humbleOracle/harness.ts shape)
src/backend/__tests__/steamLibPortComplete.test.ts, steamLibShimSchedule.test.ts
```

### Pattern 1: Owner shape = mutex-guarded owner with an ordered effect queue
**What:** `Arc<Mutex<State>>`; every op locks, mutates, bumps `rev`, appends effects to a queue **while holding the lock**, unlocks, then the drain runs effects in queue order. Emits inline in the drain (Tauri `emit` does not block); sidecar frames go to a separate bounded writer queue (never write the pipe under the lock).
**When to use:** here. Precedent in this repo: `gamelib_store::host::Store::apply_inner` enqueues each change "Still under the store's lock: the next writer cannot get a rev, or queue, before this" [VERIFIED: host.rs:383]; `InstallPolls` reads `native_in_flight` synchronously per tick from a `Mutex<HashSet>` [VERIFIED: install_loop.rs:122, 755].
**Why not a tokio actor task:** the shell calls ops from blocking worker threads (`dispatch_sync`), polls need cheap sync reads per tick, and the actor adds a channel hop with no ordering benefit the lock does not already give. An actor task would be the right shape only if ops needed to hold state across awaits; none do.
**Rejected hazard:** B/WR-01 shows a blocked stdin write outliving its deadline; hence the sidecar writer queue. On overflow mark the mirror dirty and send a full snapshot next drain (latest-wins per appId, bounded).

### Pattern 2: `StateSink` replaces `PollHost::state_event`
```rust
// in gamelib-steampoll (no dependency on store/info)
pub trait StateSink: Send + Sync + 'static {
    /// Applied in-process. Returns after the state is mutated and pushGameToLibrary was emitted.
    fn apply(&self, ev: StateEvent) -> BoxFuture<ApplyOutcome>;
}
pub struct ApplyOutcome { pub title: String, pub mac_arch_check: bool, pub bridge_authoritative: bool }
```
`Continuation::resolve(&AckReply)` becomes `resolve(&ApplyOutcome)`; `Effect::Transition` stays so the 29 recorded timelines keep their shape. `seq` fields on `StateEvent` go away (nothing orders by them: apply is in-process and total-ordered by the lock). `bridge_authoritative` is only ever supplied at start and never read from the reply today ("never read by the crate" [CITED: 80-REVIEW Part C]), so drop it from the outcome. [VERIFIED: events.rs, effects.rs, outbox.rs read]

### Pattern 3: Mirror protocol (rev-ordered, pull then push)
- Owner keeps `rev: u64` (per boot). Every applied change sets `entry_rev[appId] = ++rev`.
- Frame `steamLibraryChanged: [{ rev, upserts: SteamGameInfo[], removed: string[], session?, updates? }]`, one frame per applied op (a Refresh is one frame). Precedent: `engineSelectionChanged` + `selectionView.ts` ("write-through mirror ... Rust's answer, applied") and `send_frame_to_sidecar` [VERIFIED: selectionView.ts, engine_dispatch.rs:189-199, sidecarInternal.ts sendArgs].
- Shim replies carry `{ rev, entry|null }`; the shim applies the reply to the mirror before resolving (D-02). A frame and a reply can cross (stdin vs stdout), so the mirror keeps `appId -> rev` and drops anything not newer (same rule as `MirrorCell` "rev only ever rises"). Keep removal tombstones with their rev.
- Boot: the `steam-session-state` boot step awaits `steamlib_snapshot` with a **5 s** timeout (the default `rustInvoke` timeout is 60 s, too long for boot, sidecar contract half 2). On timeout start empty and apply the next frame; Rust also sends a full snapshot frame on sidecar READY as a backstop.
- zod schemas for the new internal frames go in `sidecarInternal.ts` (precedent), strict, bounded arrays.

### Pattern 4: Field-group write API (D-10) — the contract Phase 90 calls in-process
`install` (disk), `resume`, `owner_meta` (Refresh/enrichment), `mac_arch`. Each op takes the group's fields only, merges into the current entry with `Obj::insert_js`, and refuses to touch another group's keys. Unit-test each group with a "touches nothing else" property.

### Anti-Patterns to Avoid
- **Entries as `serde_json::Value` or a serde struct:** sorts or reorders keys, changes bytes (finding 6).
- **Awaiting a Rust call inside the single-flight guard:** breaks D-UAT-05 (finding 1).
- **Writing the sidecar pipe or a `StoreHost` fsync while holding the owner lock.**
- **Fire-and-forget pushes without ordering** (C-WR-06). Use tokens/rev.
- **Folding a golden diff and a fix together** (D-20): every quirk below is copied and filed.

## D-01: every write site and its async ripple

All enclosing functions of the sync writers are already `async` or are called from `async` functions, so there is **no sync-to-async cascade for writers**. The ripple is on *readers* (kept sync through the mirror) and on tests. [VERIFIED: caller greps, gameInstallDepot.ts:534/579/610, gameEligibility.ts:196-219]

Library entry writers (non-test). Persist = whether TS also wrote `steamLibraryStore`; Push = `pushGameToLibrary`.

| # | Site | Group | TS persists | TS pushes | Becomes |
|---|------|-------|-------------|-----------|---------|
| 1 | `sidecar/steamPollEventRegistration.ts:74-79` `persistAndPush` | install | yes | yes | deleted; `StateSink::apply` |
| 2 | `gameMetadata.ts:49` `enrichOnce` | owner_meta | **no** (library not persisted) | yes | `steamlib_apply_enrichment`; TS keeps the `steam_metadata` `store.set` and platform-capture lock |
| 3 | `games.ts:171` `findGameInfo` cache fill | — | no | no | deleted (mirror hydrated at boot) |
| 4 | `games.ts:571` `forceUninstall` | install | yes | yes | `steamlib_install_clear` |
| 5 | `bridgeInstallState.ts:178` `markBridgeGameInstalled` | install | yes | yes | `steamlib_install_set` (path, `install_size: ''`, platform `Windows`) |
| 6 | `bridgeInstallState.ts:217` `markBridgeGameUninstalled` | install | yes | yes + status `done` | `steamlib_install_clear` + status through run ledger; also the `bridgeUninstalled` event arm |
| 7 | `macArchKnownFix.ts:89` `propagateToLibrary` | mac_arch | yes | yes | `steamlib_mac_arch` (op `seedKnownFix`) |
| 8 | `library/macArch.ts:136` `applyMacArchVerdict` | mac_arch | yes | yes | `steamlib_mac_arch` (op `verdict`); also the `macArchVerdict` event arm |
| 9 | `library/refresh.ts:263-276` `refreshInstallState` | install | yes | yes | `steamlib_reconcile` (same function as boot) |
| 10 | `library/index.ts:51-53` init cache load; `:153` init resume surface; `:234` `migrateStaleArtUrls` | boot; resume (no persist, push yes); owner_meta (persist, **no push**) | mixed | mixed | Rust boot hydration + reconcile; art-URL rewrite moves into Rust boot (idempotent) |
| 11 | `library/rustRefresh.ts:302-318` `applyRustRefreshResult` | owner_meta (+ `steam_sync`) | yes | yes per entry | `steamlib_apply_refresh`; also sets `steam_sync.syncedAt` |
| 12 | `library/resume.ts:212` `resumeInterruptedSteamInstall` | resume | **no** | yes | `steamlib_resume` (op `clearPending`); persist quirk copied |
| 13 | `library/resumeBreadcrumbs.ts:35, 90, 136` | resume | yes | yes | `steamlib_resume` ops `markIncomplete`, `markStarted` (**Immediate**), `clear` |
| 14 | `library/uninstallPolling.ts:188, 229` `pollUninstallOnce` | install | yes | yes + status `done` + notify | `steamlib_uninstall_observe({appId, source, roots})` runs one in-process `uninstall_step`; callers `gameUninstall.ts:282/379`, `removeAllCopies.ts:92`, `gameUninstall.ts:558` |
| 15 | `library/localLibrary.ts:28` `restoreLocalSteamLibrary` | boot | no | yes | deleted; reconcile op |

Session and update writers:

| Site | State | Becomes |
|------|-------|---------|
| `gameInstallDepot.ts:123/378`, `verifyBridge.ts:77-80`, `updateBridge.ts:96-103` (`nativeInstallsInFlight` set/delete) | TS join table (promise) + Rust flag | join table stays TS; `steamlib_session_native({appId, token, op: begin|end|aborted})` replaces `MirroredInFlightMap.push` |
| `games.ts:609` aborted flip on stop | flag | same shim, `op: aborted` |
| `markBridgeFailedThisSession` (about 15 sites in `gameBridgeLaunch.ts`, `gameInstallBridge.ts`, `gameBridgeWineLaunch.ts`) / `clearBridgeFailedThisSession` (`gameInstallBridge.ts:746`) | `bridgeFailedThisSession` set | Rust-owned set, mirror read in `gameEligibility.ts:134`, `gameLaunch.ts:145`; shims |
| `gameBridgeLaunchGate.ts:63-67` (`bridgeLaunchesInFlight`), `gameBridgeWineLaunch.ts:613`/`games.ts:660` (`bridgeLaunchBottles`) | promise / identity-compared | TS survivors, deleted 96 |
| `loggedEmptyGameInfoMisses` | log dedup only | stays TS, dies with `getGameInfo` (90) |
| `updateDetection.ts` `cache.set`, `invalidate` (`updateBridge.ts:258`, `updateNative.ts:93`), `setEstimate` (`depotRust/updateEstimate.ts:190`) | update cache | `steamlib_update_*` ops (below) |
| `bridge_finalized` set (`steampoll_bridge_finalized`, `gameInstallBridge.ts:63`) | already Rust-only | no change; document as already single-owner |

Sync readers that stay sync through the mirror: `SteamGame.findGameInfo/getGameInfo`, `SteamLibraryManager.getGameInfo/getListOfGames` (today reads the persisted store, `library/index.ts` getListOfGames), `getSteamResumeBreadcrumbAppIds`, `titleFor`, `settingsFlowRegistration.ts:131`, `queueHeadRevalidation.ts:53`, `playAdoption.ts:179`, `safeSteamRemove.ts:94`, `gameUninstall.ts:128/226/390/719`, `isNativeInstallInFlight` (reads the TS join table), `bridgeFailedThisSession.has`. The type becomes `SteamLibraryMirror` exposing `ReadonlyMap`'s read surface plus an internal `applyFrame`; the 67 tests that seed with `library.set(...)` move to a test helper (codemod).

## D-06 answers (mirror rows)

| Row | Sync consumer that cannot be shimmed? | Decision |
|-----|---------------------------------------|----------|
| `steam_library` | Only `getListOfGames`/`getGameInfo`/`findGameInfo`, all served by the new D-01 mirror | Delete the store mirror in 89 as scheduled |
| `steam_sync` | One reader: `getSteamSyncedAt` IPC handler (`steamAuthFlowRegistration.ts:195`), can await a shim or read a mirror field | Delete in 89 |
| `steam_metadata` | **Yes.** `bridge/bridgeVerdict.ts` (sync `get`/`set` read-modify-write at lines 115, 145, 182, 217, 229, 247, 273, 294, 300, 321, 347, 371, 392, 437), `gameEligibility.ts:46,80,236`, `installRoot.ts:235`, `installFormIpc.ts:140`, `gameInstall.ts:126,527`, `bridgeRouteVerdict.ts:66`, `games.ts:204` | **Amend to 97** in `82-STATE-OWNERSHIP.md` and `storeMirrorSchedule.test.ts` (same pair of edits). The writer is already RH; Rust-origin writes (mac arch sub-keys) reach the TS view through the existing `changed` events (85-17) |
| `macArchStore` | **Yes, but not Steam.** `backend/macArch/recovery.ts` `recordedMacArch` (sync) is read by `gog/library.ts:1308` and `legendary/library.ts:733`; `checkInstalledMacArch` by `gog/games.ts:574` and `legendary/games.ts:691`; no Steam file references `macArchStore` | **Amend to 92** (latest consumer). Strike "macArchStore" from D-04's Rust write list |

Risk to test (steam_metadata, dual writers): TS writes the whole entry (`set(appId, {...existing, X})`) from its mirror view; if Rust wrote `mac_arch*` inside the delivery lag of the `changed` event, the TS write clobbers it. Write Rust mac-arch fields as dot-path sub-keys (`<appId>.mac_arch`, `.mac_arch_source`, `.mac_arch_verified`, in that order so entry key order matches the TS spread) and pin an ordering golden: Rust verdict, then a TS metadata read-modify-write. [VERIFIED: macArch.ts:102-122, MirrorCell doc]

## D-07: A-WR-01 / A-WR-02 verification

Ran: `cargo test -p gamelib-steampoll --test running --test acf_copies_security` → `19 passed` and `28 passed`, exit 0. [VERIFIED: run this session]

**A-WR-01** (`c4a444479`, `acf_copies.rs:88-148`: `top_level_segment` applied to both sides; `None` counts as a conflict):

| Review case | Covered by | Status |
|-------------|-----------|--------|
| `Studio/GameB` (other manifest nested) | `keeps_shared_dir_when_other_installdir_is_nested` | covered |
| `Studio/GameB` as the manifest being removed | `refuses_nested_installdir_and_keeps_shared_parent` | covered |
| `Studio/` trailing separator | `..._has_trailing_separator` | covered |
| `.\Studio` and `./Studio` | `..._has_dot_prefix` | covered |
| `Studio\GameB` | `..._nested_with_backslash` | covered |
| Windows `Studio.` / `Studio ` | `..._has_trailing_dot_or_space` | covered but `#[cfg(windows)]` only (runs on the Windows CI leg) |
| unparseable (`""`, `/`, `../Studio`, `Foo/../Studio`, `C:\Studio`, `/abs/Studio`) | `..._is_unparseable` | covered |
| non-conflicting sibling `Studios/GameB` | `removes_dir_when_other_installdir_is_a_different_folder` | covered |
| **Missing tests (add first, D-07):** (a) case-differing other spelling on macOS/Windows (`studio/GameB` vs `Studio`) and its negation on Linux (`same_installdir` is `to_lowercase` on macOS/Windows, exact elsewhere; no test names it); (b) `Studio.`/`Studio ` are *distinct* on unix (negative of the Windows case); (c) NUL and an ADS form (`Studio:stream`); (d) `Studio/./GameB`. | — | **gap** |
| macOS NFC vs NFD (`Café`) — the review's *IN-04* | none; `to_lowercase` does not normalise | **gap, and not in D-09**: file a todo (`severity: medium`, `platform: macos`, `ready: code`) |

TS bottle path: `gameUninstall.ts:820` `installdirShape(rawInstalldir)` guards a nested installdir (C/EXTRA-01, import at lines 40-42). [VERIFIED: Read]

**A-WR-02** (`4a4100057`, `running.rs:239-276`): `start()` registers under the state lock and stores the token; `stop()` takes and cancels it under the same lock. Test is `start_racing_stop_on_other_threads_never_orphans_a_poller` (`tests/running.rs:352-410`), not the `install_loop.rs` barrier named in CONTEXT. No further case missing for the interleave; the test asserts one probe per tick after a final stop/start.

**Closure steps:** add the missing tests (they are test-only; no production change needed because the code already handles the cases), amend the ROADMAP Phase 89 research flag, record closure against `80-REVIEW.md`, correct the test name in `89-CONTEXT.md` D-07.

## D-09: IN-03 is **not** made impossible

`running.rs`: the loop is `select! { _ = token.cancelled() => break, _ = ticks.tick() => poll.poll_once().await }`; once the tick arm wins, `poll_once` runs to completion after `stop()` and then emits from reset state. D-10/D-11 do not touch it: the running poll observes `RunningAppID`, it is not an install/launch run, so it holds no run token, and its emits stay on `PollHost::emit_frontend`. File IN-03 as a todo (D-09), plus the NFC/NFD todo from D-07. [VERIFIED: running.rs:239-276 read; the `select!` is at line 265]

D-09's other four (A-IN-01 `let _ = remove_file`, A-IN-02, A-IN-04, A-IN-05) are unaffected by this phase. A-IN-01's unbounded-log half, 80 IN-01/IN-02 (outbox log, `mark_ready` skip), C-IN-04/IN-04 and IN-05 retire with the outbox/handler. [VERIFIED: 80-REVIEW.md Part A/C lists]

## D-10: field-group ownership table

Entry = `SteamGameInfo` (`common/types/steam.ts:355`) over the strict schema (`gameInfoSchema.ts`). Each field has exactly one writer class. `steamResumePending` has **four** TS writers today (ACF startup scan, `markSteamInstallIncomplete`, breadcrumb start, `resumeInterruptedSteamInstall`/`clear`), so it is assigned to the **resume** group, and the disk group may only *request* "surface incomplete" through a resume op.

| Group | Fields (verbatim keys) | Only writers (Rust) | TS shims assigned |
|-------|------------------------|---------------------|-------------------|
| **install** | `is_installed`, `install.install_path`, `install.install_size`, `install.platform`, `install.version` (and `install: {}` on not-installed) | `StateSink::apply` of `installed`/`uninstalled`/`bridgeUninstalled`, `reconcile`, `uninstall_observe`, install_set/clear | `steamlib_install_set`, `steamlib_install_clear`, `steamlib_reconcile`, `steamlib_uninstall_observe` (sites 4, 5, 6, 9, 14) |
| **resume** | `install.steamResumePending`, `install.steamResumeTargetSteamappsDir`, `install.steamResumeInstalldir`, `install.steamResumeInstalledAtStart` | `installIncomplete` event, boot surface, resume ops | `steamlib_resume` (sites 10b, 12, 13) |
| **owner_meta** | `app_name`, `runner`, `title`, `store_url`, `art_cover`, `art_logo`, `art_background`, `art_icon`, `art_square`, `cloud_save_enabled`, `developer`, `extra.*` (`about`, `reqs`, `releaseDate`, `storeUrl`, `changelog`, `genres`, `steamPlaytimeMinutes`, `steamLastPlayed`), `folder_name`, `save_folder`, `canRunOffline`, `installable`, `thirdPartyManagedApp`, `is_mac_native`, `is_linux_native`, `is_windows_native`, `metacritic_score`, `description`, `version`, `overrides`, `is_delisted`, `steamPlatformsCaptured` | Refresh apply, enrichment apply, art-URL boot rewrite | `steamlib_apply_refresh`, `steamlib_apply_enrichment` (sites 2, 10c, 11) |
| **mac_arch** | `mac_arch` | verdict apply, known-fix seed, install event's probe | `steamlib_mac_arch` (sites 7, 8) |

Rules the tests pin: (1) Refresh/enrichment never write `install.*`, resume or `mac_arch` on an **existing** entry (a brand-new entry is inserted whole, then one reconcile pass runs for those appIds, because its install fields came from a snapshot); (2) install ops never write owner_meta/resume/mac_arch keys, except that `Uninstalled` with no survivor sets `install: {}` as the TS does, which also drops resume keys (copy this, it is today's behaviour: `{...existing, is_installed:false, install:{}}`); (3) Refresh removes entries absent from its result as `library.clear()` does today. Update state and session maps are separate maps, not entry fields. Session **status** (`gameStatusUpdate`) is not persisted: it is the run ledger below.

## D-11: run tokens, and what 89 can honestly close

`gameStatusUpdate` is sent from about 20 TS Steam files (`gameInstallBridge.ts` 10, `uninstallPolling.ts` 5, `gameUninstall.ts` 5, ...) directly or through `sendGameStatusUpdate` (`utils.ts:1164`, which also emits on the TS app event bus). The actor can only gate the statuses that route through it. Recommended scope for 89:
- Ledger `HashMap<appId, Run{token, kind, rank}>` with `rank` order install `installing < done`, launch `launching < playing < done`. A token is `(kind, gen)`; for polls the natural token is the existing `Slot.gen`/`PollGuard.id` [VERIFIED: install_loop.rs Slot, registry.rs].
- Route all **Rust poll** `gameStatusUpdate` effects (`apply_effects`) through the ledger in-process, and the native in-flight begin/end through TS-generated tokens (a per-boot monotonic counter; `begin` with an older token than current is ignored, `end` with a non-current token is ignored). This also makes the push order-insensitive, replacing C-WR-06's serialised promise chain.
- `steamLaunchWatch.ts` (the 80 C-WR-01 site) ports in 90, so the TS `launching` overwriting `playing` is closed there in 90, not 89. State this in the plan; pin the Rust ledger with a scripted "late launching after playing" case.

## D-12: persistence

- **Window:** 300 ms trailing debounce, 2 s maximum wait, `Immediate` class for `markStarted` only, flush on a `Flush` command and at exit. Reason: each persist is **two** fsync'd atomic writes (`CacheView::set` = `store.set(key)` then `store.set(__timestamp.key)`) of the whole `games` array, `steam_library` is `UserState` so `Durability::Synced`; the real file is 545,793 bytes / 409 games. Measured here: 546 KB atomic write with plain fsync median 0.3 ms, with `F_FULLFSYNC` median 7.0 ms (n=30, python `fcntl`); Rust `File::sync_all` uses `F_FULLFSYNC` on macOS [CITED: rust-lang/rust PR #60121], so about 28 ms per persist on this Mac. Poll ticks are 3 s apart; a Refresh is one op. 300 ms covers bursts without delaying the renderer's store mirror noticeably. Re-measure in a Rust micro-test in Wave 0.
- **Byte-compat:** reuse `CacheParams` (add a `STEAM_LIBRARY` const, no lifespan, `InvalidateCheck::Never`) via `CacheView::set`, so `__timestamp.games` and the envelope stay identical. File shape: top-level keys `games`, `__timestamp`, `__internal__` [VERIFIED: real profile structure read, content not read]. `steam_sync` is `{syncedAt, __timestamp, __internal__}` [VERIFIED]. Goldens must freeze the clock and run the TS recorder with `TZ=UTC` (the stamp is a local-zone `Date()` string).
- **Strip:** write the entry list through `gamelib_store::migrate::strip::strip(steam GameInfo node, ...)` with `dropInvalidOptional`, the same strip `refresh` applies (`stripToSchema`) and the `libraries.rs` migration applies. Today only the Refresh path strips; the handler/poll writers do not. Copy that (golden), do not unify.
- **Quirks to copy and file (D-20):** (1) site 12 and the init surface (site 10b) push without persisting, site 2 persists nothing for the library; the coalescer should therefore carry a `persist: bool` per op or the persisted file changes in these cases (record as `deltas.json` entries); (2) `getFileSize(Number(survivor.sizeOnDisk))` with a non-numeric string throws in `pollUninstallOnce` but the handler path coerces to 0 (`sizeOnDiskBytes`); (3) persisted `install_size` is the formatted string, `''` for a bridge mark-installed.
- **Failure (D-08):** a failed `store.set` keeps the dirty flag, retries on the next change or flush, and logs one line per distinct error kind until a write succeeds. Read-only store (`Store::read_only()`): the owner serves from memory and never writes.

## D-13: boot and reconcile

Order: (1) at facade install, open `steam_library` through `StoreHost`, parse `games` into ordered `Json`, run the idempotent art-URL rewrite (`capsule_616x353.jpg` to `library_600x900.jpg`, in `steam_metadata` and the library), serve. (2) the sidecar pulls `steamlib_snapshot` (5 s bound). (3) After sidecar READY, one bounded reconcile (10 s overall, per-root sequential, holds a Shutdown Registrant, cancels on the token): first the **resume surface** (today's `init()`: breadcrumb self-heal via `breadcrumbAppIsFullyInstalledOnDisk`, `scanDownloadingAppIds`, mark `steamResumePending`, one `steam.resumeAvailable.notify` per surfaced app, skipping appIds in flight), then the install-state diff (`refreshInstallState` semantics). Emit only corrections, as normal ops, so they coalesce into one persist.
- Roots: pass them per call from TS exactly as `pollRootsFor` does today (`defaultSteamPath`, bottle and bridge steamapps roots); Rust cannot yet resolve the TS-owned bottle config. A resolver shim row (86 shape) computes them.
- **Flag:** D-13 says a game "removed outside GameLib → removed" is part of boot reconcile, but today's boot does **not** run `refreshInstallState`; it runs on the first window focus (`steamFlowRegistration.ts:537-570`) and after Refresh. Recommend one shared reconcile function triggered at READY and on focus, and record the boot-time diff as an intentional, filed delta (D-20); the golden for the boot sequence records only the `init()` parity subset.

## Deletions, shims and what stays

| Path | Fate in 89 |
|------|-----------|
| `sidecar/steamPollEventRegistration.ts`, its 2 tests, `steamPollStateEventParity.test.ts`, `registerSteamPollEventFlows` in `handlers.ts`, `steamPollStateEvent` in `sidecarInternal.ts` (schema, caller map, type), `meta/gameInfoNarrowingBaseline.json` rows, `testContainment.test.ts` refs | **delete** |
| Rust: `src/outbox.rs`, `tests/outbox.rs`, `Outbox` in the facade, `PollHost::state_event`, `AckReply`, `seq` on `StateEvent`, `RETRY_FLUSH_INTERVAL_MS`, `ACK_TIMEOUT_MS`, `registry.next_event_seq`, `steampoll_native_in_flight` op, fixture `state-events.json` and its `contracts.rs` test, timelines `ack-timeout-emits-anyway` and `sidecar-not-ready-latest-wins` plus their DV-80-01 divergence rows | **delete** |
| Shell: `SIDECAR_READY`, `mark_sidecar_ready`, `on_sidecar_ready_steampoll`/`on_sidecar_eof_steampoll` bodies, `run_outbox_retry_loop`, `start_outbox_retry`, `RETRY_STOP`, `STEAMPOLL_SIDECAR`, `STATE_EVENT_INVOKE_BOUND`, `STATE_EVENT_MIN_WRITE_LEFT`, `ShellPollHost::state_event`, source-text gates in `tauriShellSource.test.ts` pinning them | **delete / rewrite** |
| `gameSessionState.ts` `MirroredInFlightMap`, `RUST_STEAMPOLL_NATIVE_IN_FLIGHT` (sidecarTransport, rustInvoke zod, generated `ipc_contract.rs`, `nativeChannels`/`tauriShellSource` lists) | **delete / replace** with `steamlib_session_native` |
| `library/resumeBreadcrumbs.ts` `breadcrumbAppIsFullyInstalledOnDisk` and `RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK` (only caller is init self-heal, which moves to Rust) | **delete** |
| `library/macArch.ts` `macArchCheckNeeded`, `applyMacArchVerdict`, `verifyMacArchGroundTruth` | **move to Rust**; keep `promptI386Recovery` + a `steamMacArchVerdict` listener (row, deleted 90) |
| `library/localLibrary.ts`, `findGameInfo` cache fill, `migrateStaleArtUrls`, `scanDownloadingAppIds` (init only), `overlayLiveInstallState`/`installFieldsFor`/`breadcrumbsOf` in `rustRefresh.ts` | **delete** |
| `library/installPolling.ts`, `uninstallPolling.ts` start/stop, `runningPoll.ts`, `installStop.ts`, `pollRust/rustSteamPoll.ts`, `acfState.ts` readers, `acfUpdateState.ts`, `installRoot.ts`, `manifestFlags.ts` | **stay as thin scheduled shims/resolvers** (callers are 90 TS: `gameInstall*`, `gameUninstall`, `removeAllCopies`, `steamLaunchedDeps`). They are poll *control* shims, not event machinery; CONTEXT's own qualifier ("as far as they only serve the event path") supports this. `pollUninstallOnce` becomes the `steamlib_uninstall_observe` shim |
| `state.ts` `pendingFetches`, slot limiter | stay (D-05), split out of `SteamLibraryState` |
| `gameSessionState.ts` promise/identity maps, `loggedEmptyGameInfoMisses`, `markForcedWindowsViaBottle` | stay TS (scheduled) |
| `updateDetection.ts` classify/orchestration | stays TS (needs `findBridgeInstallBottle`, `listSteamClientPids`, `anonymousClient`); pure decision + cache move |

**`polls=ts` / `GAMELIB_STEAM_POLLS`:** no live code reference remains. Remaining text hits: `src-tauri/crates/gamelib-steampoll/src/lib.rs:25` (the R3 paragraph of the design record, stale), `src-tauri/crates/README.md:19` (a true statement), and the `FORBIDDEN` list in `steamPollsPortComplete.test.ts:39` (the gate, keep). `.claude/worktrees/*` copies are other worktrees. The `lib.rs` design record R1, R2, R3, R5, R6, R7 all describe deleted machinery and must be rewritten as part of the phase. [VERIFIED: repo-wide grep this session]

## Update-state cache (group 3)

`updateStates` (+ `picsAt`, estimate) is read by `updateInfo.ts`, `autoUpdateAttempts.ts`, `updateBridge.ts:50,140`, `updateNative.ts:80`, written by `detectSteamUpdates`, invalidated at `updateBridge.ts:258`, `updateNative.ts:93` and the `updateDone` event, `setEstimate` at `depotRust/updateEstimate.ts:190`. Recommended cut: Rust owns the cache and the **pure decision** (`decide(prior, candidate fields, pics outcome, builds, steam_not_running, now, force, ttl)` over the decision tree at `updateDetection.ts:232-330`, constants `STEAM_UPDATE_PICS_TTL_MS = 600_000`); TS keeps `classify`, the anonymous PICS call with its 20 s timeout, `listSteamClientPids`, and submits one `steamlib_update_observe` per detection pass (already async). Reads (`getLast...`) go through the mirror (`updates` map in the same frames). Invalidate and set-estimate are shims. `bridgeFailed...` and estimates carry their own golden family.

## Sub-slice order (recommended)

1. **Wave 0 / 89-A: goldens first.** TS recorder harness and the corpora (below), recorded from the real TS before any port (D-25). Gate files: `steamLibPortComplete.test.ts` (RED first), `steamLibShimSchedule.test.ts`.
2. **89-B: owner + mirror.** Crate skeleton, ordered-Json entries, group ops, persist/coalesce, rev/mirror frames, snapshot, TS `SteamLibraryMirror`, boot step, delete `steam_library`/`steam_sync` mirrors, schedule rows, `82-STATE-OWNERSHIP.md` amendment (D-24).
3. **89-C: polls feed in-process.** `StateSink`, delete outbox/ack/seq/handler/`polls` leftovers, the two one-way frames, native in-flight token shim, run ledger for poll statuses, rewrite `lib.rs` record, shell cleanup, IPC contract regen.
4. **89-D: TS writers to shims** (sites 4-9, 12-15), Refresh apply, enrichment apply, reconcile/boot, resume breadcrumbs.
5. **89-E: update cache + Mac arch** (decision fn, `steamlib_update_*`, `steamlib_mac_arch`, event listener).
6. **89-F: delete and amend.** Remaining TS, D-09 todos, ROADMAP flag, README, `storeMirrorSchedule` amendments (`steam_metadata` 97, `macArchStore` 92, `steam_library`/`steam_sync` deleted), the last plan leaves only the mirror and scheduled shims (D-25).

## D-17: golden design

Reuse the 88.3 shape: a TS recorder drives the **real TS** on `createFakeHomeProfile()` with `createTestManagerDeps`, `diskStoreSink` (the shell's writer in miniature), a recording `sendFrontendMessage`, a fake clock and `TZ=UTC`; cases write `src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/<slice>/<case>.json` with `MANIFEST.json {count, floor}` under `GAMELIB_WRITE_STEAMLIB_GOLDEN=1`; the default run compares (copy `testUtils/humbleOracle/harness.ts`'s `writeOrCompareGolden`/`assertManifest`/`expectEmptyCasesToFail`). Rust replays in `tests/golden_*.rs` with a count floor beside the replay. Each case records, per step: the op/event, the entry (or null) after it, the ordered emits (`pushGameToLibrary`, `gameStatusUpdate`, notifications), and, after a flush, the file bytes of `steam_library`/`steam_sync`. Assert entries and emits, never an `applied` flag (80 IN-05). Anti-vacuity: each family has a case that must fail when planted wrong (82 D-05).

Case families (floors set by measure-then-pin):
1. **Poll events over the existing corpus.** The 31 frozen `expected-ts/*.json` streams already contain the `state` records the poll sends (e.g. `installed`, `macArchVerdict`), and 13 edge events in `state-events.json` (long path 4200 chars, empty and non-numeric `SizeOnDisk`, 64-char buildid, survivor present/absent, `4294967295` appId). Seed the library per scenario, run the TS handler (`applyEvent` still exists), record entries and emits. All eight kinds.
2. **Refresh apply**: new entry, existing entry with changed install state during the op, removed entry, breadcrumb carried, `mac_arch` verdict applied during a Refresh, a delisted game, a 409-entry file (one write).
3. **Each of the 15 write sites** (table above), at least an existing and an absent-entry case (never fabricate an entry).
4. **Resume**: `markStarted` (immediate persist), `clear`, `markIncomplete`, `resumeInterruptedSteamInstall` clear (no persist), init surface with breadcrumb self-heal.
5. **Reconcile**: flipped, version stale, path stale, bridge-authoritative, bottle/bridge sources.
6. **Mac arch**: verdict 32/64, known-fix seeded, wasKnownFix32 contradicted, `macArchCheckNeeded` truth table, event emitted.
7. **Update cache**: every branch of the decision tree, TTL reuse, PICS timeout/failure keeping prior state, estimate carry-over, invalidate.
8. **Session**: native begin/end/aborted with tokens out of order (the C-WR-06 shape), bridge-failed mark/clear, run ledger forward-only and stale-token drop, "late launching after playing".
9. **Persist bytes**: key order (breadcrumb order), `__timestamp.games`, envelope, strip dropping invalid optional, the 4096-char bound.
10. **Ordering**: `pushGameToLibrary` before `gameStatusUpdate` before notification; the mirror frame rev order; a crossing frame and reply.

Because 90.2's gate may trace to 89, tag every case with the 90-CONTEXT D-12 item it localises (Refresh-during-install, update badge, crash/boot reconcile, Mac Steam-managed).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Ordered JSON with JS number text and key order | a serde struct or `serde_json::Value` | `gamelib_store::json::{Json, Obj::insert_js}` | `preserve_order` must stay off; breadcrumb order is not alphabetical |
| Atomic write, envelope, version stamp | own file I/O | `StoreHost`/`Store` (+ `CacheView`) | The host is the one disk writer (85) |
| `__timestamp` text | own date formatting | `gamelib_info::cache_view::js_date_string` | Local-zone `Date()` string, second resolution |
| stripToSchema | a new field list | `gamelib_store::migrate::strip::strip` with `schemas.json` | Generated from the zod schema; drift test exists |
| `getFileSize` | own size formatter | `gamelib_steampoll::...::format_file_size` (`filesize` base 2) | Already pinned by `file_size_matches_filesize_base2` |
| Rev-ordering and tombstones | ad hoc counters | the `MirrorCell` rule ("rev only rises") | Model-checked in 85-SPIKES S1 |
| Exit drain | own wait | `gamelib_core::shutdown::global()` Registrant + `ExitBudget::DEFAULT` | Shutdown contract |
| ACF parsing/path guards | new readers | `gamelib-steamfiles`, `steampoll::acf_state`, `acf_copies::top_level_segment` | Already adversarially tested |

## Runtime State Inventory (a state-ownership migration)

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `<userData>/store_cache/steam_library.json` (UserState, schema v3, key `games` + `__timestamp` + `__internal__`); `steam_sync.json` (`syncedAt`); `steam_metadata.json` (cache). Rollback to a released build must read what Rust wrote (87 D-07 shape) | byte-compat goldens; no data migration; the art-URL rewrite is idempotent |
| Live service config | None. Steam client files (`steam-client-files`, `ext`) are read, not owned | none, verified by the 82 table row |
| OS-registered state | None | none |
| Secrets/env vars | None; no keyring key renamed | none |
| Build artifacts | `src-tauri/Cargo.lock` + `EXPECTED_LOCKFILE_CRATE_NAMES`, generated `src-tauri/src/ipc_contract.rs` (`pnpm gen:ipc-contract`, checked by `pnpm check:ipc-contract`), `rust-test.yml` `-p` list, `storeMirrorSchedule` SCHEDULE | regenerate/update in the plan that adds each channel/crate |

## Common Pitfalls

### Pitfall 1: Awaiting Rust inside the single-flight guard
**What goes wrong:** a second Play/Install during the claim round trip starts a second `downloadSteamDepots` (the Gate 1 progress flip-flop) or `stop()` sees nothing registered (D-UAT-05).
**How to avoid:** keep the synchronous TS join table; the Rust call is awaited **after** the table is set, with a token so ordering cannot invert.
**Warning signs:** any diff moving `nativeInstallsInFlight.set` after an `await`.

### Pitfall 2: Key order changes the file
**What goes wrong:** an entry rebuilt through `Value`/struct reorders keys; the file differs from what a rolled-back build wrote.
**How to avoid:** `Json` + `insert_js`; goldens compare bytes.

### Pitfall 3: Stale-snapshot write-back via a "whole entry" API
**What goes wrong:** enrichment (`steamcm_store_enrich` returns a whole `game` built from the `current` snapshot) overwrites install state set during the fetch; `enrichOnce` guards only the metadata store snapshot, not the library entry.
**How to avoid:** field-group merge; enrichment apply touches owner_meta only.

### Pitfall 4: Frame/reply crossing
**What goes wrong:** a mirror frame (stdin) and a shim reply (stdout) for the same entry arrive out of order and the mirror regresses.
**How to avoid:** per-entry rev guard with tombstones.

### Pitfall 5: Coalescing eats the breadcrumb
**How to avoid:** `Immediate` class for `markStarted`; test with a killed owner (drop without flush) that the breadcrumb is on disk.

### Pitfall 6: Dual writers on `steam_metadata`
See D-06 risk; dot-path sub-key writes and an ordering golden.

### Pitfall 7: Blocking the sidecar pipe under the lock
Use the writer queue; bound it; on overflow resync.

### Pitfall 8: Boot work unbounded
Snapshot pull 5 s, reconcile 10 s with a Registrant; `smoke:sidecar` only catches total failure to exit, not slow exit (conventions), so add a unit test asserting both bounds.

### Pitfall 9: Three different string bounds
Wire `sizeOnDisk`/`buildid` 256, wire `installPath` 65536, entry schema `str()` 4096 (counted in UTF-16 units). Truncate to the entry bound (4096, count UTF-16 units not chars) and log once per (appId, kind). [VERIFIED: sidecarInternal.ts:104-107; gameInfoSchema.ts `str()`]

### Pitfall 10: A reconcile that emits before the webview listens
Rust boot emits can precede the renderer's listener (the TS init has the same race). The renderer hydrates from the `steam_library` store snapshot, so only corrections matter; do not re-push the whole library at boot.

## Code Examples

### The in-process sink replacing the ack (steampoll side)
```rust
// Source: gamelib-steampoll effects.rs / outbox.rs (existing shape), adapted
Effect::Transition { event, then } => {
    let outcome = sink.apply(event).await;          // returns after pushGameToLibrary was emitted
    let resolved = then.resolve(&outcome);          // gameStatusUpdate, notify, mac-arch follow-up
    for e in resolved.into_iter().rev() { work.push_front(e); }
}
```

### Ordered entry edit (steamlib side)
```rust
// Source: gamelib_store::json::Obj::insert_js (json.rs) — an existing key keeps its place
fn set_resume_started(install: &mut Obj, dir: &str, name: &str, installed_at_start: bool) {
    install.insert_js("steamResumePending", Json::Bool(true));
    install.insert_js("steamResumeTargetSteamappsDir", Json::Str(dir.into()));
    install.insert_js("steamResumeInstalldir", Json::Str(name.into()));
    install.insert_js("steamResumeInstalledAtStart", Json::Bool(installed_at_start));
}
```

### Mirror guard (TS)
```ts
// Source: pattern of src/backend/stores/mirrorCell.ts ("rev only ever rises")
applyFrame({ rev, upserts, removed }: Frame): void {
  for (const g of upserts) if ((this.revs.get(g.app_name) ?? 0) < rev) { this.map.set(g.app_name, g); this.revs.set(g.app_name, rev) }
  for (const id of removed) if ((this.revs.get(id) ?? 0) < rev) { this.map.delete(id); this.revs.set(id, rev) }
}
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| TS handler applies Rust poll events with ack/outbox/seq | In-process `StateSink` | this phase | removes retry/poison/log-growth classes |
| TS pushes in-flight set to Rust | TS-generated tokens into a Rust-owned flag set | this phase | order-insensitive, no serialised chain |
| Refresh returns whole entries, TS overlays live install state | Field-group merge in the owner | this phase | closes 79 WR-01/WR-04 shape structurally |

**Deprecated/outdated in the tree:** the `gamelib-steampoll/src/lib.rs` design record R1-R7; `README.md` section 1's "Phase 80 is complete" wording should add 89.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | The promise-bearing maps stay TS survivors and `bridgeFailedThisSession` + native flags move to Rust (departure from D-03's letter) | Headline 1, D-01 | If the user wants Rust to own the in-flight set including single-flight, the guard and `installDepotDownload` need a redesign (extra plans, risk to D-UAT-05) |
| A2 | Two ack-less frames (`steamAdoptionState`, `steamMacArchVerdict`) replace the handler's TS-landing arms; loss before READY is acceptable | Headline 2 | Adoption record stuck if an event fires before the sidecar listens; mitigated because the Rust watch only exists after TS registers it post-READY |
| A3 | `steam_metadata` mirror to 97 and `macArchStore` mirror to 92 | D-06 | If the bridge/GOG/Epic TS is rewritten earlier, rows could move sooner; later is always safe |
| A4 | 300 ms trailing / 2 s cap persist window and Immediate class only for `markStarted` | D-12 | If another op turns out to need crash survival, add it to Immediate; the `F_FULLFSYNC` cost is an inference from std source behaviour, not measured in Rust |
| A5 | Mutex-guarded owner rather than an actor task | Pattern 1 | Low; both satisfy ordering, the choice affects test shape only |
| A6 | Boot reconcile = `init()` parity subset plus the focus-time `refreshInstallState` function triggered at READY | D-13 | If the user wants boot to be byte-for-byte today's boot, drop the READY trigger and rely on first focus |
| A7 | SC1 "live badges" needs no new renderer push (D-18) | Headline 8 | If a push is wanted, a new event and a renderer listener are scope additions |
| A8 | `steam_library` UserState persists with `F_FULLFSYNC` on macOS via `sync_all` | D-12 | Window could be shorter; cited from a PR, not read from the installed toolchain (rust-src absent) |
| A9 | No `-cli` crate | Standard Stack | A `meta/` tool might want headless replay later |

## Open Questions

1. **D-03 vs the single-flight guard (A1).** What we know: promises and identity compares cannot move. What's unclear: whether the user accepts "Rust owns flags, TS owns join handles" as satisfying "Rust owns nativeInstallsInFlight". Recommendation: accept; record in the 82 table note.
2. **Does SC2 allow the two surviving one-way frames (A2)?** The handler file and channel are gone, but two frame names remain until 90. Recommendation: yes, schedule rows.
3. **Who routes TS `gameStatusUpdate` through the ledger?** Only Rust polls in 89; TS emitters in 90. Confirm that D-11's "for the state the actor owns" is read this way.
4. **Does Phase 90 want `Immediate` as an API option for its own ops?** Expose it.
5. **Roots at boot.** Passing TS-resolved roots keeps Rust off the TS bottle config; revisit when 90 ports the bottle helpers.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc | all Rust crates and tests | ✓ | cargo 1.99.1 (toolchains 1.99.1, 1.100.0) | — |
| Node | jest, recorders, gen scripts | ✓ | v22.23.4 | — |
| pnpm | `gen:ipc-contract`, `check:ipc-contract`, `codecheck`, `planning-gates` | ✓ | 10.28.0 | — |
| jest | TS goldens and gates | ✓ | `npx jest` ran 46 tests in 0.6 s | — |
| rust-src (std source) | verifying `sync_all` behaviour | ✗ | — | measure in a Wave 0 Rust micro-test |
| Windows/Linux hosts | D-23 | ✗ locally | — | three-OS CI matrix |

**Missing with no fallback:** none. **Missing with fallback:** std source (measure instead); non-macOS hosts (CI).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | jest 29 (backend project) for TS; `cargo test` (Rust 2021, `#[tokio::test(start_paused = true)]` for polls) |
| Config file | repo `jest.config` (project "Backend"); per-crate `Cargo.toml` |
| Quick run (TS) | `npx jest src/backend/__tests__/steamPollsPortComplete.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` (measured: 46 passed, 0.6 s) |
| Quick run (Rust) | `cd src-tauri && cargo test -p gamelib-steamlib -p gamelib-steampoll` |
| Full suite | `pnpm test:ci` (jest) and the explicit `-p` list in `rust-test.yml` (workspace crates are not default members, a bare `cargo test` skips them) plus `cargo test --bin gamelib-shell` |

### Phase Requirements to Test Map
| Req / Criterion | Behavior | Test Type | Automated Command | File Exists? |
|-----------------|----------|-----------|-------------------|-------------|
| STM-01 / SC1 | owner holds library, install, session, updates; mirror serves sync readers | golden replay + unit | `cargo test -p gamelib-steamlib` ; `npx jest src/backend/storeManagers/steam/mirror` | ❌ Wave 0 |
| SC2 | handler, outbox/ack/seq, `polls=ts` gone | source-text gate | `npx jest src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamPollsPortComplete.test.ts` | ❌ new / ✅ existing |
| SC3 | install/update/launch state with no stale write-back | field-group property tests + goldens (families 1-10) | `cargo test -p gamelib-steamlib golden_` | ❌ Wave 0 |
| SC4 | `steamPollEventRegistration.ts` + remnants + registrations deleted | PortComplete deleted-paths and forbidden identifiers | same as SC2 | ❌ |
| D-24/D-06 | ownership table and schedule agree | `storeMirrorSchedule.test.ts` | `npx jest src/backend/__tests__/storeMirrorSchedule.test.ts` | ✅ (amend) |
| D-01 | mirror and shims are scheduled rows | `steamLibShimSchedule.test.ts` | `npx jest src/backend/__tests__/steamLibShimSchedule.test.ts` | ❌ Wave 0 |
| D-19 | IPC contract and snapshot regenerated | `pnpm check:ipc-contract` | as stated | ✅ |
| D-07 | A-WR-01/02 closed with added cases | `cargo test -p gamelib-steampoll --test acf_copies_security --test running` | ✅ (add cases) |
| D-12 | bytes of `steam_library.json` equal the TS bytes after flush; breadcrumb on disk without flush | Rust golden over fixtures | `cargo test -p gamelib-steamlib golden_persist` | ❌ |
| D-13 | boot serves store first; snapshot 5 s and reconcile 10 s bounds | Rust test with a stalled ACF root and a stalled sidecar | `cargo test -p gamelib-steamlib boot_` | ❌ |
| D-21 | owner holds a Registrant; exit flush fits budget | Rust unit + `cargo test --bin gamelib-shell` source gates | as stated | ❌ |

### Sampling Rate
- **Per task commit:** the touched crate's quick command plus the two TS gate tests.
- **Per sub-slice merge:** `cargo test -p gamelib-steamlib -p gamelib-steampoll -p gamelib-steampoll-cli`, `npx jest src/backend/__tests__ src/backend/sidecar src/backend/storeManagers/steam`, `pnpm check:ipc-contract`, `pnpm codecheck`.
- **Phase gate:** `pnpm test:ci`, `pnpm lint`, `pnpm planning-gates`, `pnpm smoke:sidecar`, the full `rust-test.yml` crate list on three OS legs, `clippy --workspace` (Windows and macOS legs), `cargo test --bin gamelib-shell`.

### Delete gates and goldens by sub-slice
- 89-A: recorder harness + `MANIFEST` floors; gates added RED.
- 89-B: `steam_library`, `steam_sync` rows leave `SCHEDULE` and `registeredStores.json`; `steamLibShimSchedule` rows created.
- 89-C: `FORBIDDEN` identifiers: `steamPollStateEvent`, `registerSteamPollEventFlows`, `PollAckReply`, `MirroredInFlightMap`, `RUST_STEAMPOLL_NATIVE_IN_FLIGHT`, `AckReply`, `Outbox`, `ACK_TIMEOUT_MS`; deleted paths above.
- 89-D/E/F: `macArchCheckNeeded`, `applyRustRefreshResult`'s overlay helpers, `markSteamInstallIncomplete` direct writers, `pollUninstallOnce` body; the last plan asserts no module of the ported set remains except the mirror and scheduled shims. Floors on every walk (never lowered).

### Wave 0 Gaps
- [ ] `src/backend/testUtils/steamLibOracle/harness.ts` and recorder tests for the ten families
- [ ] `src-tauri/crates/gamelib-steamlib` skeleton, Cargo entry, `-p` in `rust-test.yml`, lockfile name list
- [ ] `src/backend/__tests__/steamLibPortComplete.test.ts`, `steamLibShimSchedule.test.ts`
- [ ] Missing A-WR-01 test cases and the NFC/NFD todo
- [ ] A Rust micro-benchmark of one persist at 546 KB (A4, A8)
- [ ] A TS test helper replacing `library.set` seeding for the 67 tests

## Security Domain

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2/V3 Authentication, Session | no (sign-in stays TS until 90) | — |
| V4 Access Control | yes (frames and channels reachable only by the shell; `sidecarInternalCallers`) | shell-only caller map; frames excluded from the renderer allow-list |
| V5 Input Validation | yes | `deny_unknown_fields` generated Args from rustInvoke zod; appId `^\d{1,10}$` (`valid_app_id`); string clamps to 4096; strict zod on internal frames |
| V6 Cryptography | no | — |
| V7 Logging | yes | appId, kind and counts only, never paths/titles/args (T-28-04); once-per-(appId, kind) |
| V12 Files | yes | `StoreHost` atomic writes only; destructive paths stay behind `gamelib-safety` and `acf_copies` guards |

### Known Threat Patterns
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Corrupt/oversized ACF value | Tampering/DoS | clamp, never reject; one log per (appId, kind) |
| Co-installed manifest deletes shared folder (A-WR-01) | Tampering | `top_level_segment` both sides, unparseable = conflict (add the missing cases) |
| Stale write-back of install state | Tampering | field-group merge |
| Poison event retry loop | DoS | no retry loop exists after the outbox is gone |
| Unbounded boot work holds the process open | DoS | 5 s snapshot, 10 s reconcile, Registrant |
| Mirror frame spoof from the renderer | Spoofing | frames are shell-originated only; validated again in the listener (as `engineSelectionChanged`) |
| Path/PII in logs | Info disclosure | counts and ids only |

## Sources

### Primary (HIGH confidence, read or run this session)
- `.planning/phases/89-steam-library-state/89-CONTEXT.md`, `82-STATE-OWNERSHIP.md`, `90-CONTEXT.md` (D-07, D-12, D-13, D-17), `80-REVIEW.md` (Parts A, B, C), `ROADMAP.md` Phase 89, `REQUIREMENTS-v0.11.md`
- `src-tauri/crates/gamelib-steampoll/src/{lib,events,host,effects,outbox,install_once,running,acf_copies,install_loop,registry,dispatch}.rs` and `tests/{running,acf_copies_security}.rs`; `src-tauri/src/steampoll_dispatch.rs`, `engine_dispatch.rs`
- `src-tauri/crates/gamelib-store/src/{host,json,schema,ops}.rs`, `migrate/{libraries,strip}.rs`; `gamelib-info/src/cache_view.rs`; `gamelib-steamcm/src/refresh/assemble.rs`; `gamelib-knownfix/Cargo.toml`, `report.rs`
- TS: `steam/{state,gameSessionState,updateDetection,games,gameMetadata,bridgeInstallState,macArchKnownFix,gameInstallDepot,verifyBridge}.ts`, `steam/library/*`, `sidecar/steamPollEventRegistration.ts`, `common/types/steam.ts`, `common/types/ipc/{sidecarInternal,gameInfoSchema}.ts`, `backend/macArch/recovery.ts`, `backend/stores/mirrorCell.ts`, `enginewine/selectionView.ts`, test gates (`steamPollsPortComplete`, `storeMirrorSchedule`, `engineWineShimSchedule`, `launchPortComplete`), `testUtils/humbleOracle/harness.ts`
- Commands run: `cargo test -p gamelib-steampoll --test running --test acf_copies_security` (exit 0); `npx jest` on two gate tests (46 passed); fsync timing script (0.3 ms vs 7.0 ms); structure-only read of the local `steam_library.json` and `steam_sync.json`; repo-wide `GAMELIB_STEAM_POLLS` grep
- Skill `gamelib-conventions` (read in full)

### Secondary (MEDIUM confidence)
- [rust-lang/rust PR #60121 (sync_all F_FULLFSYNC on macOS)](https://fuchsia.googlesource.com/third_party/rust/+/3bee49f42b6dfb039d2a8e59e5181e26531c3c11%5E1..3bee49f42b6dfb039d2a8e59e5181e26531c3c11/) via web search; one result disagreed, so measure in Rust.
- [Apple developer forums on F_FULLFSYNC cost](https://developer.apple.com/forums/thread/800906)

### Tertiary (LOW)
- none relied upon

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH, all in-repo or locked
- Architecture: MEDIUM-HIGH, ordering and mirror follow existing in-repo precedents; window and shape not benchmarked
- Pitfalls: HIGH, each traced to code or review text
- Field ownership and write-site inventory: HIGH (greps plus function reads); the exact per-field list for `owner_meta` should be re-derived from `assemble_library` and `steamcm_store_enrich` when the Rust struct is written

**Research date:** 2026-11-28
**Valid until:** 2026-12-28 (the tree moves quickly; re-run the write-site greps at plan time)
