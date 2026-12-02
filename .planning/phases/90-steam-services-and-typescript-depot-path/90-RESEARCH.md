# Phase 90: Steam session, sign-in and redeem (first of three sub-phases) - Research

**Researched:** 2026-12-02
**Domain:** Moving the sidecar's TypeScript Steam session policy, sign-in, redeem, Refresh orchestration, token store, anonymous client and configure gate into in-process Rust (a new Steam services crate over the existing `gamelib-steamcm` CM session), while the TS that 90.1, 90.2 and 95-97 delete keeps working through scheduled shims.
**Confidence:** HIGH for the code inventory, the deletion list, the consumers that survive past 90 and the existing Rust surface (all read this session). MEDIUM for the crate layout, the sign-in-probe sink and the metadata race (reasoned from in-repo precedent, not built). Five CONTEXT premises are contradicted or underspecified by the code (see "Headline findings"); each has a recommendation, and the starred ones need a planner or user decision.

<user_constraints>
## User Constraints (from CONTEXT.md)

Copied verbatim from `90-CONTEXT.md` (decisions D-01..D-22 govern all three sub-phases; this research covers sub-phase 90 only, STM-02 part 1 of 3).

### Locked Decisions

**Phase shape**
- **D-01:** **Three sub-phases: 90 (session, sign-in, redeem) → 90.1 (install, update, uninstall, depot) → 90.2 (launch, adoption, router, `games.ts` deletion).** The order is fixed: every install, depot-key and redeem call rides on the in-process session, and `games.ts` goes last, once nothing non-bridge needs it. Each sub-phase records its own goldens from the TS before porting and deletes its own TS and registrations. Non-bridge Steam TS is about 22k lines across these areas (install/depot about 8.2k, launch/watch/directLaunch about 4.6k, update/uninstall/verify about 3.4k, sign-in/redeem/CM/token about 3.1k, `games.ts`+metadata about 1.6k, adoption/Mac Steam about 1.5k), plus shared helpers.
- **D-02:** **The ROADMAP is amended in this discussion.** The Phase 90 entry is rewritten and 90.1 and 90.2 are inserted, with SC1–SC4 divided between them and SC4's deletion list split by slice. Phases 91 and 95 now depend on 90.2. Each sub-phase goes straight to `/gsd-plan-phase`, with no separate discuss.
- **D-03:** **Gates: goldens only for 90 and 90.1; one live gate at the end of 90.2 (D-12).** 90 and 90.1 close on goldens and three-OS CI with no signed build checkpoint and no operator session. A live failure in 90.2's gate may trace back to any of the three, so research should make the goldens of 90 and 90.1 dense enough to localise it.

**Bridge seam**
- **D-04:** **`games.ts` is deleted and a thin TS router replaces it until 97.** For install, update, uninstall, launch and stop, the router asks Rust for the route (D-05). It sends bridge routes to the bridge TS and every other route to typed Rust shims. Its body is only that branch: no state, no orchestration. Bridge modules use `SteamGame` 28 times, almost all as a type parameter. They take a narrow `SteamGameHandle` interface (appId, the reads they need through the D-07 mirror, writes through shims) in place of `SteamGame`. Each bridge branch of the router is a schedule-test row deleted with its bridge slice: install in 95, launch and stop in 96, DRM in 97. TS calls Rust and Rust never calls TS, following 87 D-03 and 88 D-01 and ARCHITECTURE anti-pattern 2. — **Reversibility:** costly — every bridge module's signature moves from `SteamGame` to `SteamGameHandle`, and 95–97 each remove a branch.
- **D-05:** **Rust owns the route verdict from 90.2.** `bridgeRouteVerdict`, `isBridgeEligible` (`gameEligibility.ts`) and the launch-route choice in `launchDispatch.ts` are ported in 90.2 and pinned by goldens. The router only branches on the answer, so "which path" has one owner. The verdict reads the bridge's on-disk facts (for example `findBridgeInstallBottle`) in Rust, without calling the bridge TS. If research finds a verdict input that only the bridge TS can compute, it surfaces that before planning 90.2, with no reverse call.
- **D-06:** **Operations with no bridge branch go on native channels.** Sign-in, sign-out, redeem, Refresh, the Mac Steam adoption ops and any other Steam channel with no bridge route become native Rust handlers, with no sidecar fallback, the zod entry deleted and the IPC snapshot regenerated (83 D-04/D-06/D-07, 89 D-19). Only install, update, uninstall, launch and stop pass through the D-04 router. The TS download manager calls the router until 93.
- **D-07:** **The 89 D-01 mirror and write shims are re-scheduled per user.** Each mirror reader and write shim gets the phase that ports its last TS user. Rows used only by non-bridge code are deleted in 90, 90.1 or 90.2. Rows the bridge TS still uses move to 95, 96 or 97. `82-STATE-OWNERSHIP.md` and the schedule tests (`storeMirrorSchedule.test.ts` and the shim schedule test) are amended together, in the sub-phase that changes each row. 90.2's last plan leaves no mirror row or shim whose only callers are non-bridge. The same per-user rule applies to the 90-scheduled store mirrors: `steamConfigStore` stays until 96 per R2, and any of `steam_pending_adoption`, `steam_update_prompt_ack` and `steam_direct_launch_verdict` that bridge code reads moves likewise.
- **D-08:** **SC4 holds by name.** `games.ts`, `depot/`, `depotRust/`, `gameLaunch`, `steamLaunchWatch` and `macSteam*` are deleted with their registrations. The router is a new, scheduled file, not a renamed `games.ts`.

**Shared redistributables**
- **D-09:** **The 228980 download is ported in 90.1, and the lock moves to `bridge/`.** `depot/sharedRedist.ts` (511 lines) downloads the Steamworks Common Redistributables with the same plan, depot-key and content-server code 90.1 ports. It becomes a Rust depot job, and its bridge callers (`bridge/sharedRedistInstall.ts`, `gameInstallBridge.ts`, `gameBridgeWineLaunch.ts`, `bridge/bridgeRuntime.ts`) reach it through a shim deleted in 95. `depot/sharedRedistLocks.ts` (44 lines) moves unchanged to `bridge/` and flips to Rust in 95, as the `steam-install-runtime:shared-redist-lock` row says. `depot/` is fully deleted in 90.1.

**Sign-in and redeem**
- **D-10:** **Sign-in state, the token store and the anonymous client become Rust state in 90.** This is the `steam-session-state:signIn` half that 89 left in TS (82 R4). The token stays in the OS keyring through the existing Rust dispatch with no new Keychain prompt (85 SC3). The auth-unlock latch, sign-in UI events and their payloads are unchanged (89 D-18).
- **D-11:** **Redeem is proven live only on its error paths.** No key is spent. Success is pinned by goldens from the TS (D-14).

**Live gate (90.2 only)**
- **D-12:** **The one operator gate is a signed 90.2 build installed over a signed Phase 88 build**, because 89, 90 and 90.1 produce no gated signed build (D-03, D-13). It is authored as `90.2-HUMAN-UAT.md` before 90.2's coding, in the UAT item shape (gamelib-conventions), and any offline step follows the offline-UAT memory. Six items: (1) Refresh mid-install, launch, uninstall; (2) Update badge; (3) Upgrade and crash survival; (4) Mac Steam adoption and restart-on-Play; (5) Sign-in (sign out, QR sign-in; sign out, credentials plus a SteamGuard code; neither raises a Keychain prompt, and the token survives a restart); (6) Redeem errors (an already-owned key and an invalid key each give the right message, D-11).
- **D-13:** **Phase 89's live gate moves here.** At the user's direction, 89 closes on goldens and three-OS CI only. Its three gate items (89 D-14) are merged into items 1–3 above, and 89 D-15's Mac Steam-managed title is merged into item 4. `89-CONTEXT.md` D-14/D-15 are amended in the same commit as this file, and no `89-HUMAN-UAT.md` is authored. Bridge-bottle library-state live proof still waits for 95–97.

**Carried forward (already decided, not re-asked)**
- **D-14:** Goldens are recorded from the TS before porting, in the 88 D-11 shape with the Phase 82 D-05 vacuous-pass guards. They assert entries and emits, not `applied` flags (89 D-17). Each sub-phase deletes a sub-slice's TS once its goldens pass. There is no flag, and a failure is fixed in Rust, never revived (87 D-06, 88 D-18, 89 D-16).
- **D-15:** Event names and payloads stay the same, so the renderer is untouched (86 D-08, 89 D-18).
- **D-16:** The launch single-flight has one Rust owner (88 D-04). The ported Steam dispatch joins it in-process. The router's launch branch for the bridge joins it through the existing shim.
- **D-17:** Rust writes library and session state only through the 89 actor's field-group write API (89 D-10) and run tokens (89 D-11). The ported services are callers of that API, not new writers.
- **D-18:** Quirks are copied for parity and each is filed as a todo with the three triage keys. A golden diff never mixes a port with a fix (86 D-03, 88 D-20).
- **D-19:** The Rust shutdown contract applies: spawns go through `gamelib-proc` (Steam relaunch and helpers as `SpawnClass::Helper`), in-flight work (depot jobs, the CM session, adoption watches) holds a Shutdown Registrant, exit work fits `ExitBudget::DEFAULT`, and boot work is bounded. Load `Skill("gamelib-conventions")` before planning.
- **D-20:** Two-profile rule: the TS golden harness is isolated with `createFakeHomeProfile()`, and any real-profile arm (a real Steam root or a real Mac Steam install) is named and justified.
- **D-21:** Windows and Linux are proven by golden replay on the three-OS CI matrix, and any real-title live check moves to Phase 99 (86 D-16, 88 D-16).
- **D-22:** v0.11 rules: the gate is authored before coding, and each sub-phase's last plan leaves no TS or registration for the modules it ported, except the D-04 router and the D-07 rows that are scheduled past it.

### Claude's Discretion
- The crate layout: a Steam services crate as `82-STATE-OWNERSHIP.md` names it, or modules in `gamelib-steamcm`/`gamelib-depot`/`gamelib-steampoll`, keeping dependencies one-way (services call the 89 actor, never the reverse).
- How `ShellJobHost` is replaced in-process: a `JobHost` that emits to the frontend directly and answers CDN-token asks in Rust.
- The `SteamGameHandle` shape and the router's file name and location.
- Plan and wave breakdown inside each sub-phase.
- How SC1–SC4 are worded in the inserted 90.1/90.2 roadmap entries, within D-01/D-02.

### Deferred Ideas (OUT OF SCOPE)
- Redeem success live: never spends a key. Goldens only (D-11).
- Bridge branches of the router → 95/96/97 (D-04). Bridge-used mirror rows → 95–97 (D-07).
- The shared-redist lock and install → 95 (D-09).
- Any quirk the port copies → individual todos (D-18).
- Reviewed and not folded: `2026-11-20-implement-steam-move-install.md` (Phase 101), `2026-11-22-play-here-on-the-other-device-prompt.md` (a new capability), `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md` (88's). The remaining 17 matched todos were all generic-keyword matches, none a Phase 90 port.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STM-02 (part 1 of 3) | Steam install, uninstall, update, launch, sign-in, redeem and Mac Steam adoption work with no TypeScript Steam services left. Part 1 = the CM session, anonymous client, token store, configure gate, sign-in (QR, credentials, SteamGuard), sign-out, redeem and Refresh. [VERIFIED: .planning/REQUIREMENTS-v0.11.md:34] | The port inventory and the design (Architecture Patterns), the surviving-consumer problem (Headline findings 1-3), the golden families (Validation Architecture), the shim and schedule rows (Architecture Patterns, Pattern 5) |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- GameLib is an independent project; do not raise deviation from upstream Heroic as a concern. [CITED: CLAUDE.md "Constraints"]
- The Steam CM session, sign-in, Refresh, enrichment and depot keys are Rust (`gamelib-steamcm` on steam-vent). Do not re-propose `steamworks.js`, `greenworks`, `electron-steam-openid`, browser login, or the steamroom / steam-client-lib crates without reading `.planning/research/STEAM-STACK.md`. [CITED: CLAUDE.md "Technology Stack (Steam)"]
- Six conventions, loaded this session via `Skill("gamelib-conventions")`: (1) todos filed in `.planning/todos/pending/` carry `severity:`, `platform:`, `ready:` bare, lowercase, in that order (D-18 files one per copied quirk); (2) two-profile rule, `createFakeHomeProfile()` for every TS golden harness spawn (D-20); (3) sidecar exit contract: `unref()` every handle and no unbounded boot work (applies to the surviving shims and the new sidecar frame listener); (4) the Rust shutdown contract: spawn through `gamelib-proc`, hold a `gamelib_core::shutdown::global()` Registrant for in-flight work (sign-in finalisation, Refresh, the CM session), fit `ExitBudget::DEFAULT` (5 s, 3.5 s drains), bound boot work, never `PR_SET_PDEATHSIG`; (5) UAT item shape (not applicable to 90, which has no UAT, D-03); (6) every task `<verify>` runs `npx prettier --check` over the exact `.ts` paths written, checked first with `--file-info`; `.planning/**` and `public/locales/**` are prettier-ignored, so omit the check there. [VERIFIED: Skill gamelib-conventions, read this session]
- GSD commands use hyphens (`/gsd-execute-phase`). `gsd-tools commit "msg" path` sweeps all dirty `.planning`; only `--files` scopes it. `phase.complete` clobbers live STATE. Three machines run `@opengsd/gsd-core`. [CITED: user memory index in the system context]
- A new Rust crate needs its own `-p` entry in `.github/workflows/rust-test.yml` and an `EXPECTED_LOCKFILE_CRATE_NAMES` update in `cargoFeatures.test.ts` in the same commit. [CITED: src-tauri/crates/README.md section 1, read this session]
- `pnpm tauri:dev` does not rebuild the sidecar (memory): any live-testing of a TS change needs a rebuild. Launch with `pnpm tauri:dev`, never `tauri:dev:run`, so the dev-vault flag is set and the Keychain does not prompt. [CITED: user memory index]
- Graph tooling: CLAUDE.md mandates `graphify query` before grepping code and `gsd-graph` for planning questions. `graphify query` was run this session (it returns a truncated subgraph; direct reads of the named files followed). [VERIFIED: ran `graphify query` twice]

## Headline findings (the planner must read these first)

These contradict, sharpen or fill gaps in CONTEXT. Starred items touch a locked decision and need a planner or user ruling (see Assumptions Log and Open Questions).

1. **\* SC3 as written cannot hold without a session shim.** SC3 deletes `cm/`, `user*`, `rustSession`, `tokenStore`, `authTrigger`, `anonymousClient` and `clientSetup` in 90. But TS that 90 does NOT delete still calls the session API and the lease client. [VERIFIED: grep of `steamUser.*` and `SteamUserSliceDeps` outside the 90 files, this session]

   | Surviving caller | Deleted by | Uses |
   |---|---|---|
   | `depot/plan.ts`, `depot/sharedRedist.ts`, `depotRust/{install,secondary,verify,updateEstimate}.ts`, `gameInstall.ts`, `gameInstallDepot.ts`, `installLocation.ts`, `optInDlc.ts` | 90.1 | `acquireAuthenticated`, `acquireOpenAuthenticated`, `getClient`, `getPersistedSteamId64`, the `SteamCmClient` face (`getProductInfo`, `getDepotDecryptionKey`, `getContentServers`, `getManifestRequestCode`, `licenses`) |
   | `games.ts`, `gameLaunch.ts`, `updateDetection.ts`, `directLaunch/directLaunchProbes.ts` | 90.2 | `anonymousClient.get`, `authTrigger.noteSteamAuthTrigger`, `ensureSteamClientReady` |
   | `bridge/launchTarget.ts`, `bridge/sharedRedistInstall.ts`, `bridge/drm/*`, `bridge/originalRestore.ts` | 95-97 | `acquireOpenAuthenticated`, `anonymousClient.get`, `DownloadSteamDepotsOpts['steamUser']` |
   | `signInProbe/pass.ts` | 94 (the `sign-in-probe-state` row flips at 94) | `steamUser.isLoggedIn`, `steamUser.probeCredentialPresence` |
   | `humble/index.ts`, `humble/library.ts` | 94 | `steamUser.isLoggedIn` |

   **Recommendation:** SC3 is satisfied by the *names* it lists (D-08 reading: "by name"), not by having zero TS session surface. Add one new, scheduled TS shim layer (not a rename of `user.ts` or `cm/`) that exposes exactly what these callers use as typed async `requestRustInvoke` calls: `acquireAuthenticated`/`acquireOpenAuthenticated` returning a lease-bound client built from the `RustCmClient` mapping, `getPersistedSteamId64`, `isLoggedIn`, `getLogonFailure`, `probeCredentialPresence`, the anonymous PICS view, `noteSteamAuthTrigger`, and `ensureSteamClientReady`. Each is a schedule row (the `steamLibShimSchedule.test.ts` shape) with the `deletedBy` of its last caller (90.1, 90.2, 94, 95-97). The `cm/` directory itself is deleted by name; the lease-client mapping it holds moves into the shim file. Sign-in reads (`isLoggedIn`, `getUserDetails`) read the `steamConfigStore` mirror, which stays by R2.

2. **\* `refreshLibrary` is not a Steam channel, so "Refresh runs on a native channel" needs a ruling.** The renderer calls the cross-store `refreshLibrary(runner, origin)`, handled by TS `handleRefreshLibrary` in `steamFlowRegistration.ts`, which fans out to every manager's `refresh()` and runs the Humble ownership tail. [VERIFIED: sidecar/steamFlowRegistration.ts:499 and the handler body above it] Epic/GOG/Amazon/Humble are still TS managers until 91-94, so this channel cannot go native in 90. **Recommendation:** the Steam manager's `refresh()` becomes a shim over one Rust op (`steamsvc_refresh`, in the long-timeout channel list), and the `noteRefreshTrigger(rawRunner, rawOrigin)` call that arms the one-shot logon grant becomes one more op sent *before* the fan-out (order matters: the grant is consumed by the first statement of the refresh it armed). The shim is a schedule row with `deletedBy` 98 (the generic fan-out leaves with the shell cutover). SC1's "native Rust channels" then holds for sign-in, sign-out, redeem and the other channels in the list below, and for Refresh in the sense "executes entirely in Rust". Ask the user to confirm that reading.

3. **The Refresh orchestration is TS today and is not on CONTEXT's 90 deletion list.** `library/refresh.ts` (116 lines) and `library/rustRefresh.ts` (362) are the Phase 79 split: TS builds the inputs Rust cannot reach, makes one `steamcm_refresh` call, then applies. 89's research recorded "Refresh orchestration (lease, CM, metadata fetch lock) | Sidecar TS until 90". [VERIFIED: 89-RESEARCH.md:109; library/rustRefresh.ts read in full] Porting it is the largest piece of 90 after sign-in. What the TS builds that Rust must now build itself:
   - the installed maps: `buildInstalledMap`, `buildBottleInstalledMap`, `buildBridgeInstalledMap`, `buildIncompleteInstallSet` (TS ACF scans in `library/installedMap.ts`); the Rust equivalents are in `gamelib-steampoll` (`acf_state.rs`, `PollRoots`) and the owner's `reconcile`. The golden is `library.refresh.rust.test.ts` and `library.installedMap.test.ts` behaviour.
   - `bridgeAllowlist.seedIds()` and `listKnownFixMac32AppIds` (TS data the Refresh passes as `bridgeAllowlist` and `knownFixMac32`). **Verify before planning:** whether both sets are readable from Rust without calling TS (the allowlist is a `src/common` JSON seed or a TS module; the Mac32 list is a known-fix catalogue read; `gamelib-knownfix` exists). If either is TS-only computed, surface it (D-05's no-reverse-call rule).
   - `backfillBridgeLaunchTargets` (bridge TS, run on the Refresh's held lease for bridge app ids). This is bridge TS (`bridge/launchTarget.ts`, 95-97). Rust cannot call it. **Recommendation:** make the backfill a separate TS-side step the shim runs after `steamsvc_refresh` returns, over `acquireOpenAuthenticated`, with the same fail-soft `.catch` (it runs on the Refresh's lease today; an open-session lease after the Refresh is equivalent while the session is still held open by the 60 s idle grace). Record the changed timing as a D-18 delta. If the user wants byte-equal timing, the Rust op must return `bridgeAppIds` and hold the lease until a `steamsvc_refresh_release` call; that is more fragile.
   - the `steam_metadata` writes under `withPlatformCaptureLock`: see Headline 5.

4. **\* The sign-in outcome state is TS until 94, and Rust cannot call it.** Sign-in success and sign-out call `signIn.outcomes.noteSignInSucceeded('steam')` / `noteSignedOut('steam')` (bump the epoch, record `healthy` or clear, publish `signInProbeOutcomes`); a CM credential refusal calls `applySignInVerdict` fenced by `epochs.capture('steam')` taken at logon start. [VERIFIED: signInProbe/outcomes.ts, sessionEpoch.ts, logonVerdict.ts, userSignIn.ts:187-221, read this session] The `sign-in-probe-state` row is `SC` for 12 columns then `R*`, which is column 94 (owner-today, then 83 through 93). [VERIFIED: 82-STATE-OWNERSHIP.md:148 and the header at the in-memory-owners table]. So `outcomes`, `epochs`, `verdict.ts` and `pass.ts` stay TS through 93. **Recommendation (matches 89's mirror-frame direction):** Rust owns its own Steam sign-in epoch (bumped on sign-in success and sign-out, captured at logon start) and fences credential-refusal verdicts itself. After each of the three events Rust sends one ack-less shell frame `steamSignInChanged { kind: 'signedIn' | 'signedOut' | 'verdict', outcome? }` (the 89 `oneWayFrames.ts` shape: ordered, no ack). A scheduled TS listener (`deletedBy: 94`) applies it with `noteSignInSucceeded` / `noteSignedOut` / `applySignInVerdict` (the latter with `epochs.capture('steam')` taken at receipt, safe because Rust already fenced it). `pass.ts`'s two Steam probes call small shim ops (`isLoggedIn` from the store mirror, `probeCredentialPresence` as a Rust op `steamsvc_probe_credential`). Humble (in flight in a parallel lane, Phase 94) also reads `steamUser.isLoggedIn` through `Pick<SteamUser,'isLoggedIn'>`; the shim must keep that member until the Humble port ships. [VERIFIED: humble/index.ts:27, humble/library.ts:54,138]

5. **\* The `steam_metadata` Refresh write loses its TS lock.** `applyRustRefreshResult` writes `result.metadataUpdates` under `withPlatformCaptureLock`, skipping an entry whose current value is not deep-equal to what Refresh sent (T-79-127: "a concurrent writer (lazy enrichment, per-game capture) wins"). [VERIFIED: library/rustRefresh.ts applyRustRefreshResult, read this session] `steam_metadata` stays a TS-mirrored, TS-read-modify-write store until 97 (89 D-28 moved it 89 to 97). [VERIFIED: storeMirrorSchedule.test.ts header "Amended 2026-11-28 (Phase 89, D-28)"] Moving the apply into Rust removes the TS lock while TS writers (`gameMetadata.ts`, `platformCapture`, both 90.2) still do whole-entry writes through the mirror. **Recommendation:** do the compare-and-set inside one `StoreHost` critical section (check the store crate's API for an atomic read-compare-write; if none, add one and unit-test it), skip-and-count stale entries exactly as today, and golden the three cases (unchanged, changed by a TS write before apply, changed by a frame still queued). The residual window (a TS frame queued but not yet applied by the host) is the pre-existing 89 class (its golden is `mac_arch--ts-metadata-rmw-read-before-verdict-loses-verdict`); file it as a D-18 todo rather than widening 90. [VERIFIED: gamelib-steamlib/src/metadata.rs header, read this session]

6. **Straggler conflicts on the deletion list.** (a) `clientSetup.ts` (guided Steam-client install, 299 lines) is on 90's list but its callers are `gameInstall.ts` and `gameInstallDepot.ts` (90.1) and `steamAuthFlowRegistration.ts`; it imports `setupDownloads.ts` (on 90.1's list) and `SpawnDeps` from `provisionBottle.ts`, and `setupDownloads.ts` is also imported by `provisionBottle.ts` (bottle, 96). [VERIFIED: import census, this session] Port `clientSetup` to Rust in 90 (the two IPC channels `steamClientSetupStart`/`steamClientSetupRecheck` go native; `ensureSteamClientReady` becomes a shim row `deletedBy: 90.1`), and **move `setupDownloads.ts` off 90.1's list to the bottle's phase (96)** unless the planner ports its 61 lines into Rust for both users. (b) `tokenStore.ts` exports the `TokenStore`, `TokenReadOutcome`, `TokenUnreadableReason` types and `readTokenOutcome`, imported by `humble/secretStore.ts`, `sidecar/humbleSecretStore.ts`, `sidecar/devSecretVault.ts`, `sidecar/keyringTokenStore.ts`, `testUtils/testTokenStore.ts`, `services/types.ts`. [VERIFIED: import census] Deleting the file by name needs those types relocated first (to `sidecar/` beside `keyringTokenStore.ts`, deleted with the Humble stores at 94). (c) `userTypes.ts` (the lease types `AuthSessionReason`, `AuthenticatedLease`, `OpenAuthenticatedLease`) is imported by `depot/planModel.ts` and `gameInstallDepot.ts` (90.1): it moves into the shim file. (d) `keyringTokenStore.ts` (578 lines) is slot-parameterised and also serves the Humble, SteamGridDB and ITAD slots; only its Steam instance goes. The file stays until its last slot user.

7. **Native async handlers must not call the steamcm sync facade on a tokio thread.** The crate's facade `block_on`s its own runtime and `block_on_guarded` returns `Err("steamcm:nested-runtime")` from "inside any tokio runtime". [VERIFIED: gamelib-steamcm/src/runtime.rs, read in full] The native router's handlers are `NativeFuture`s, and "a handler that blocks moves its own work onto `spawn_blocking`". [VERIFIED: native_router.rs:112] A tokio `spawn_blocking` thread still has the runtime context entered, so `Handle::try_current()` there is `Ok` and the guard would refuse every call [ASSUMED: tokio behaviour, not probed this session; Wave 0 probe, see Open Questions]. 89's `steamlib_*` ops and the existing `steamcm_*` dispatch run on the rustInvoke worker thread (a plain thread), which is why they work. **Recommendation:** the new services crate exposes `async` entry points that `spawn` onto the steamcm runtime (make a `pub(crate)`-to-`pub` `runtime()` handle) and return a `JoinHandle` the native handler awaits; native handlers never `block_on`.

8. **The keyring read has three load-bearing behaviours that must be ported, not just the call.** `SidecarKeyringSlotStore` (TS) holds a process-lifetime cache of a successful read, an in-flight dedupe, a 120 s negative-result memo (`const KEYRING_FAILURE_MEMO_MS = 120_000`) and a `cacheEpoch` that `invalidateCache()` bumps; they were added to stop 20+ Keychain prompts per boot and repeat prompts 101 s apart. [VERIFIED: sidecar/keyringTokenStore.ts:19-140, read this session] "No new Keychain prompt" (D-10, 85 SC3) is a statement about those behaviours as much as about the slot name. **Recommendation:** a `SteamTokenSource` trait in the services crate (the `HumbleSecretSource` / `SecretSource` precedent), with the shell implementing it over the same `keyring_*_account` core (`info_secrets.rs`, `humble_secrets.rs`), the `steam-refresh-token` slot resolved through `keyring_account`'s allowlist, the dev-vault arm gated on `GAMELIB_DEV_SECRET_VAULT` exactly `1` AND `tauri::is_dev()`, and the cache, in-flight dedupe, 120 s memo and epoch implemented once in the crate with unit tests (call-count assertions, a fake source). [VERIFIED: humble_secrets.rs header, info_secrets.rs symbols, keyring_dispatch.rs:530-549, read this session]

9. **Dead code worth recording, not porting silently.** `SteamAuthTriggerState.isSteamAuthUnlocked()` has no production reader: every non-test hit is the definition. [VERIFIED: grep across `src/` this session] Only `currentTriggerLabel()` (log label) and the one-shot `consumeSteamRefreshLogonGrant()` have production readers. D-18 says copy for parity: port the latch (cheap, `steamStartupKeyringDeferral.test.ts` pins it and the goldens will too), and file a minor todo "Steam keyring-unlock latch has no reader". Do not delete it in 90.

10. **The 89 schedule rows are not yet reassigned.** `steamLibShimSchedule.test.ts` carries about 30 rows with `deletedBy: 90` (grep counts 34 lines including test fixtures) and 2 with `deletedBy: 96`; none carries 90.1, 90.2 or 95. [VERIFIED: grep this session] D-07 requires the reassignment in the sub-phase that changes each row. 90 must work out, per row, whether its last TS caller is in 90's slice. From the `usedBy` fields: `steamlibApplyRefresh` (caller `library/rustRefresh.ts`) is deleted in 90; `steamlibReconcile` (callers `library/index.ts`, `installReconcile.ts`, `rustRefresh.ts`) loses `rustRefresh` in 90 but keeps `index.ts`/`installReconcile.ts` (manager `init` and the focus reconcile) until the manager class goes; `steamlibApplyEnrichment` (`gameMetadata.ts`) is 90.2; `steamlibInstallClear` (`games.ts`) is 90.2; the update-cache rows (`updateDetection.ts`) are 90.1; `steamlibResume` (`library/resume.ts`, `resumeBreadcrumbs.ts`, called from `gameInstall.ts`) is 90.1; `steamlibMacArch` (`library/macArch.ts`, `macArchKnownFix.ts`) is 90.1/90.2; the poll controls (`startInstallPolling`, `startUninstallPolling`, `readRunningAppId`, `invokeSteamPoll`) follow `games.ts`/`gameInstall.ts` to 90.1/90.2; `SteamLibraryMirror` and its listeners follow the last mirror reader. So **almost none of the 34 rows is actually deleted in 90**; the realistic 90 deletions are `steamlibApplyRefresh` and the `rustRefresh.ts` leg of `steamlibReconcile`. The planner must produce this table (a Wave 0 task) and amend `steamLibShimSchedule.test.ts`, `storeMirrorSchedule.test.ts` and `82-STATE-OWNERSHIP.md` together. Note also `storeMirrorSchedule.test.ts` still reads `steamConfigStore: 90` against `steamBottleConfigStore: 96`, which contradicts R2 and D-07 ("stays until 96"): amend that cell to 96. [VERIFIED: storeMirrorSchedule.test.ts:105-106; 82-STATE-OWNERSHIP.md:171]

## Summary

Phase 90 moves the *policy* around the Steam CM session into Rust. The CM session itself, sign-in Web API flows, PICS, depot keys, redeem and the Refresh pipeline already run in `gamelib-steamcm` and are reached from the sidecar by `rustInvoke` (Phase 79). What is still TS (3,129 lines in the files SC3 names, plus the Refresh orchestration, the configure gate and the sign-in/sign-out glue) is: the sign-in state machine that finalises a flow (token store write, `isLoggedIn`, `userData`, persona lookup, outcome notes, the supersede and sign-out fences), the lease and session-acquire policy (token read, refusals, logon verdict), the auth trigger label and one-shot refresh logon grant, the redeem classification and ambiguous-result verification, the anonymous client view, the configure gate, the Refresh input building and apply, and the guided Steam-client install.

The right shape is one new Tauri-free crate (recommended name `gamelib-steamsvc`) that sits above `gamelib-steamcm`, `gamelib-steamlib` (the 89 actor, called only through its write API), `gamelib-steampoll` (ACF scans) and `gamelib-store`, with a thin shell module for the keyring source, the native handlers and the sign-in sink frame. TS keeps a small, scheduled shim layer for the callers that 90.1, 90.2, 94 and 95-97 delete. The hard parts are not the flows (they exist) but: (1) the surviving-consumer seam (Headline 1), (2) the Refresh port and its metadata race (Headline 3, 5), (3) the sign-in-probe sink across the Rust-to-TS boundary (Headline 4), (4) the keyring cache semantics (Headline 8), and (5) getting goldens dense enough to localise a 90.2 live failure (D-03).

**Primary recommendation:** Build `gamelib-steamsvc` (rust-version 1.89, like `gamelib-steamcm`) holding the token source trait and cache, trigger/grant state, session policy, sign-in flow state, redeem, Refresh orchestration and client setup; record TS goldens for nine families first (Validation Architecture), then port in the order token source and trigger, session policy, sign-in and sign-out, redeem, Refresh, then the shim layer, boot-step removal and deletions. Close on `steamServicesPortComplete.test.ts`, the amended schedule tests and the three-OS CI list.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| QR / credentials / SteamGuard sign-in UI and polling | Browser / Client (renderer, unchanged) | — | Payloads and poll cadence unchanged (D-15); the renderer keeps polling `steamPollQR`/`steamPollCredential` |
| Sign-in flow state, finalisation, sign-out | Rust shell services crate (native channels) | Rust `gamelib-steamcm` (Web API flows) | The state machine, fences and `userData` writes move into one in-process owner (D-10) |
| Refresh token storage and read cache | OS keyring via the shell's `SteamTokenSource` | Rust services crate (cache, dedupe, memo) | The keyring is already Rust; the crate owns the semantics that prevent extra prompts |
| CM session, leases, PICS, depot keys | Rust `gamelib-steamcm` (existing) | TS shim for 90.1/90.2/95-97 callers | Already Rust; shim exists only because TS callers survive |
| Redeem classification and ambiguous-result verification | Rust services crate | — | Pure policy over `steamcm_redeem_key` and the licence list |
| Refresh orchestration (inputs, apply, status emits) | Rust services crate | TS manager shim (`refreshLibrary` fan-out until 98) | The fan-out is cross-store TS; the work is Rust |
| Library and install state writes | Rust `gamelib-steamlib` actor (89) | — | D-17: services are callers of the field-group write API, never new writers |
| Persisted `isLoggedIn`/`userData`/`credentialsMissing` | Rust `StoreHost` (`steamConfigStore`) | TS mirror cell (read by `pass.ts`/`verdict.ts` until 94) | `changed` events carry Rust-origin writes to the sidecar mirror [VERIFIED: store_dispatch.rs:14-22] |
| Sign-in outcome map, epochs, probe pass | Sidecar TS (until 94) | Rust frame feeds it | Cannot flip before 94; Rust never calls TS, so a one-way frame feeds a scheduled listener |
| Guided Steam-client install | Rust services crate (spawns via `gamelib-proc`) | Renderer prompt events (unchanged) | OS installer spawn belongs under the shutdown contract |

## Standard Stack

No new third-party packages are recommended for this phase. Everything below is already in the workspace. [VERIFIED: Cargo.toml of gamelib-steamcm, read this session]

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `gamelib-steamcm` (in-repo) | 0.1.0, rust-version 1.89 | CM session actor, anonymous actor, Web API sign-in `Flows`, PICS, depot keys, redeem, `refresh_library` | Phase 79; the CM stack is decided and frozen |
| `steam-vent` | git rev `767481ad4eb91dd73f1c70bea6b15f8123a0a040` (codeberg) | Rust CM client | Pinned by rev; main carries the anonymous-logon fix crates.io lacks. Do not move it in this phase |
| `gamelib-steamlib` (in-repo) | 0.1.0, rust-version 1.77.2 | Library and session owner; the write API Refresh apply calls | Phase 89 (D-17) |
| `gamelib-steampoll` (in-repo) | rust-version 1.77.2 | ACF scans (`acf_state.rs`), `PollRoots` for Refresh's installed maps | Phase 80 |
| `gamelib-store` (in-repo) | — | `StoreHost` for `steamConfigStore`, `steam_metadata` | Phase 85, sole disk writer |
| `gamelib-core` (in-repo) | — | `FrontendEmitter`, `shutdown::global()`, `Clock` | Phase 83 |
| `gamelib-proc` (in-repo) | — | `SpawnClass::Helper` for the guided installer spawn | Phase 83 |
| `keyring` (shell only) | already a shell dependency | Keychain access | Stays in `src-tauri`; the crate never depends on it (the `gamelib-humble` precedent) |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `serde` / `serde_json` | 1 | Args structs with `deny_unknown_fields`, golden JSON | Everywhere |
| `reqwest` | 0.13, `rustls-no-provider` | Store HTTP already used by `refresh/store_http.rs` | Only through the existing crate paths; install one rustls provider in `main()` (already done, 82) |
| `tokio` | 1 | The steamcm crate runtime; `test-util` for `start_paused` timer tests | The 120 s memo, the 1 s sign-in wait and the 60 s idle grace test with paused time |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| New crate `gamelib-steamsvc` | Modules inside `gamelib-steamcm` | `gamelib-steamcm` has no dependency on the 89 actor; adding one makes the CM crate depend on the library owner, against D-17's "services call the actor, never the reverse". A new crate also keeps the golden fixtures and the `-p` CI entry separate. `82-STATE-OWNERSHIP.md` names a "Steam services crate". Recommended: new crate |
| Rust owns the sign-in epoch and sends a frame | Rust calls TS `outcomes.*` | Rust never calls TS (D-04). The frame is the 89 `oneWayFrames` shape |
| Async crate entry points on the steamcm runtime | `spawn_blocking` + the sync facade | The facade refuses a tokio context (Headline 7) |

**Installation:** none (workspace crate added; `Cargo.lock` gains `gamelib-steamsvc` only, so add that name to `EXPECTED_LOCKFILE_CRATE_NAMES` in `src/backend/__tests__/cargoFeatures.test.ts` and `-p gamelib-steamsvc` to the `cargo test` line in `.github/workflows/rust-test.yml`).

**Version verification:** no external package is added, so no registry check applies. The recommended crate's `rust-version` must be `1.89` (the `gamelib-steamcm`/`gamelib-depot` exception), because it depends on `gamelib-steamcm`; the README rule is `1.77.2` for crates that do not. [VERIFIED: gamelib-steamcm/Cargo.toml `rust-version = "1.89"`; gamelib-steamlib and gamelib-steampoll `1.77.2`] Local toolchain: cargo/rustc 1.99.1, node v22.23.4, pnpm 10.28.0. [VERIFIED: ran, this session]

## Package Legitimacy Audit

No external packages are installed by this phase. The audit table is therefore empty: nothing to run through `package-legitimacy check`.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

If planning later finds a crate or npm package is needed, it enters as `[ASSUMED]` with a `checkpoint:human-verify` before install.

## Architecture Patterns

### System Architecture Diagram

```
 Renderer (unchanged payloads)
   │ steamStartQR / steamPollQR / steamPollCredential / steamStartCredentials / steamSubmitGuard
   │ getSteamUserInfo / checkSteamInstalled / logoutSteam(send) / redeemSteamKey
   │ steamClientSetupStart / steamClientSetupRecheck
   ▼
 native_router.rs  ── Args struct is the schema (nativeChannels.json vectors) ── no sidecar fallback
   │ async handlers (NativeFuture), never block_on
   ▼
 gamelib-steamsvc (NEW, Tauri-free, runs on the steamcm runtime)
   ├─ TokenSource ──trait──► shell: KeyringSteamTokenSource / DevVault arm (slot "steam-refresh-token")
   │     └─ cache + in-flight dedupe + 120 s failure memo + epoch (ported from keyringTokenStore.ts)
   ├─ AuthTrigger  (label, one-shot logon grant, latch kept for parity)
   ├─ SessionPolicy: acquire / acquire_open / ensure_connected / logout
   │     └─ reads token via TokenSource ─► gamelib-steamcm facade (session actor, leases, PICS, depot keys)
   ├─ SignIn: QR/credential flow slot, finalise (token → isLoggedIn → persona), sign-out fence
   │     └─ writes steamConfigStore via StoreHost (origin Rust) ──changed──► TS mirror cell (read by pass.ts / verdict.ts)
   ├─ Redeem: classify EPurchaseResult, ambiguous → licence-diff verify
   ├─ Refresh: build inputs (steampoll ACF maps, steamlib previous games, allowlist, known fix)
   │     ├─► steamcm refresh_library (Mac Steam source first when granted, else CM lease)
   │     ├─► steam_metadata compare-and-set in one StoreHost section
   │     └─► steamlib actor write API (apply_refresh, reconcile afterRefresh)
   ├─ ClientSetup: ensureSteamClientReady + guided install (gamelib-proc Helper spawn)
   └─ emits: steamSyncStatus, steamClientSetupRequired via FrontendEmitter; frame steamSignInChanged ─► sidecar
   │
   ▼  one-way frames (Rust → sidecar, ordered, no ack) and rustInvoke (sidecar → Rust)
 Sidecar TS  (shrinks; every survivor is a schedule row with deletedBy)
   ├─ session shim: acquire*/getClient/getPersistedSteamId64/isLoggedIn  (90.1, 90.2, 94, 95-97 callers)
   ├─ anonymous PICS view, ensureSteamClientReady shim, noteSteamAuthTrigger shim
   ├─ steamSignInChanged listener → signIn.outcomes / applySignInVerdict   (deletedBy 94)
   └─ SteamLibraryManager.refresh() → steamsvc_refresh shim + backfillBridgeLaunchTargets   (refreshLibrary fan-out, deletedBy 98)
```

### Recommended Project Structure
```
src-tauri/crates/gamelib-steamsvc/        # NEW; rust-version 1.89; no tauri, no keyring
├── src/
│   ├── lib.rs            # OPS, dispatch (catch_unwind), async entry points
│   ├── token.rs          # TokenSource trait, cache, dedupe, 120 s memo, epoch
│   ├── trigger.rs        # SteamAuthTrigger, origin allowlist, grant, label, latch
│   ├── session.rs        # acquire / acquire_open / ensure_connected / logout policy, logon verdict
│   ├── signin.rs         # flow slot, status poll shapes, finalise, supersede + sign-out fences
│   ├── redeem.rs         # EPurchaseResult table, classify, ambiguous verify
│   ├── refresh.rs        # inputs, mac-source-first, apply, status emits
│   ├── client_setup.rs   # ensure_steam_client_ready, guided install
│   └── sink.rs           # traits: StateSink (steamlib actor), SignInSink (frame), Emitter
├── tests/
│   ├── golden_*.rs       # one per family, each prints "compared N floor N"
│   └── fixtures/golden/<family>/{case.json, MANIFEST.json, deltas.json}
src-tauri/src/
├── steamsvc_dispatch.rs   # native handlers + rustInvoke shim channels (replaces steamcm_dispatch.rs session arms)
└── steam_secrets.rs       # KeyringSteamTokenSource + dev-vault arm (the humble_secrets.rs shape)
src/backend/storeManagers/steam/
└── sessionShim/           # scheduled TS shim layer (NOT cm/, NOT user*); one file per survivor group
src/backend/testUtils/steamServicesOracle/harness.ts   # copy of steamLibOracle/harness.ts shape
src/backend/__tests__/steamServicesPortComplete.test.ts, steamServicesShimSchedule.test.ts
```

### Pattern 1: Token source trait with the cache in the crate
**What:** The crate defines `trait SteamTokenSource { fn read(&self, trigger:&str)->Result<Option<String>,TokenFailure>; fn write(&self,&str)->Result<(),..>; fn clear(&self)->Result<(),..>; }`. The shell implements it over `keyring_read_account` / `keyring_write_account` / `keyring_delete_account` (one bounded read, `KEYRING_READ_TIMEOUT`) and the dev-vault arm. The crate wraps any source in `CachedToken` carrying the three TS behaviours.
**When to use:** every token read (acquire, probe, `getCredentials`).
**Example (the three-way outcome the TS `readTokenOutcome` returns, to be matched):**
```ts
// Source: src/backend/storeManagers/steam/tokenStore.ts (read this session)
export type TokenReadOutcome =
  | { status: 'present'; token: string }
  | { status: 'absent' }
  | { status: 'unreadable'; reason: TokenUnreadableReason }
// type TokenUnreadableReason = 'timeout' | 'unavailable'
```
`unreadable` is never a signed-out signal; `absent` while `isLoggedIn` sets `credentialsMissing` and refuses with `token-absent`.

### Pattern 2: Async crate entry, awaited from the native handler
**What:** `pub async fn steamsvc_x(args) -> Result<Value,String>` does `runtime().spawn(async move { ... }).await`. The shell handler is `Box::pin(async move { steamsvc::x(args).await })`.
**When to use:** every native handler in this phase. Never `block_on`, never the sync facade from a handler.

### Pattern 3: One-way sign-in frame to the sidecar
**What:** copy `mirror/oneWayFrames.ts` (89-15): an ordered, ack-less shell frame and a `register*` listener in `handlers.ts`. Payload carries labels only (no token, account name or id).
**When to use:** sign-in success, sign-out, credential-refusal verdict.

### Pattern 4: Golden recording from the TS, replay in Rust
**What:** copy `src/backend/testUtils/steamLibOracle/harness.ts` (write mode `GAMELIB_WRITE_<NAME>_GOLDEN=1`, fresh `createFakeHomeProfile()` per case, `TZ=UTC`, pinned clock, scripted `requestRustInvoke`) to a `steamServicesOracle` harness; each family writes `golden/<family>/<case>.json`, `MANIFEST.json {count,floor}`, `deltas.json`. Oracle tests are write-once recorders deleted in the same plan that deletes their TS; Rust `golden_*.rs` replays and prints `compared N floor N`. [VERIFIED: harness.ts header and 89-VALIDATION.md lines 37-50]

### Pattern 5: Shim rows
**What:** every surviving TS shim is a row in a new `steamServicesShimSchedule.test.ts` (the `steamLibShimSchedule.test.ts` shape: `shape` shim / apply-shim / push-shim / listener / survivor, `channel`, `usedBy`, `deletedBy` integer or the decimal phases the roadmap declares). One returned typed `requestRustInvoke` per shim (the 86 shape rule).

### Anti-Patterns to Avoid
- **A Rust op that calls into TS** (for example to reach `outcomes.noteSignInSucceeded`). Use the frame (Headline 4).
- **A zod entry or sidecar fallback for a channel that went native** (D-06). Delete the zod entry, regenerate the snapshot.
- **Re-creating `SteamUser` as a "thin" class.** Shim functions only; the class name and `ManagerDeps.steamUser` go (the `testSteamUser.ts`, `managerDeps.ts`, `services/types.ts` slices change with it).
- **Reading the token on every acquire** without the cache and memo.
- **A hand-rolled Keychain path or a new slot name.** Use the allowlisted `steam-refresh-token`.
- **Mixing a fix into the port.** Quirks copied, one todo each (D-18).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Keychain access, bounded read, dev vault | A new keyring wrapper | `keyring_read_account` / `keyring_write_account` / `keyring_delete_account` and `DevVaultSecretSource` in `info_secrets.rs`, via a `SteamTokenSource` impl in `steam_secrets.rs` | Same `Entry` calls and ACL as today, so no new prompt (FND-07 precedent in `humble_secrets.rs`) |
| Web API sign-in (QR, credentials, guard, ~22 s challenge rotation) | Any sign-in transport code | `gamelib-steamcm` `webauth::Flows` (`signin_qr_start`, `signin_credentials_start`, `signin_guard_submit`, `signin_status`, `signin_cancel`) | Done and golden-pinned in 79 |
| CM session, leases, wrap, restore, liveness | Session management in the services crate | `gamelib-steamcm` facade (`session_acquire`, `session_acquire_open`, `session_release`, `session_logout`, `wrap_restore_if_owed`, `shutdown_all`) | Rust owns it since 79; the services crate adds policy only |
| Redeem wire call | A second CM redeem path | `steamcm_redeem_key` / `redeem_key(lease, key)` | Only the classification and verification move |
| Library, install and session state writes | Direct store writes of library entries | `gamelib-steamlib` write API (`steamlib_apply_refresh`, `steamlib_reconcile`) | D-17 |
| Argument validation | Hand parsing | Generated `*Args::from_args` with `deny_unknown_fields` and `nativeChannels.json` vectors | Schema authority is the Rust struct (83 D-07) |
| Child spawns | `Command::spawn` | `gamelib-proc` `SpawnClass::Helper` | Convention 4 |
| File bytes for `steamConfigStore` | A new serialiser | `gamelib_store::json` ordered JSON via `StoreHost::apply` | `serde_json` without `preserve_order` reorders keys; the store crate forbids enabling it [VERIFIED: 89-RESEARCH.md line 87] |

**Key insight:** this phase is mostly *relocating policy*, not building capability. The failure mode is subtle behaviour loss (fences, ordering, prompt counts, emit order), which is why the golden density matters more than the amount of new Rust.

## Runtime State Inventory

This is a port with deletions of TS state owners, so the five categories are answered explicitly.

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `steam_store/config.json` (`steamConfigStore`) keys `isLoggedIn`, `userData` (`{username, steamId}`), `credentialsMissing`; a dead legacy `TOKEN_STORE_KEY` removed at boot by `clearOrphanedElectronToken`; the Keychain slot `steam-refresh-token`; the dev vault key `steam-refresh-token`. [VERIFIED: grep of `configStore.*('…')` calls and tokenStore.ts] | Code edit only: Rust reads/writes the same keys through `StoreHost` with identical key order (`isLoggedIn`, `userData`, `credentialsMissing`) so bytes match. No data migration. `clearOrphanedElectronToken` is a boot step to keep or port (it is on `tokenStore.ts`, deleted): move it to a Rust boot cleanup or relocate it with the shim |
| Live service config | No external UI-held config carries a renamed string. The Steam account itself (server side) is unchanged; the logon uses a per-install `logonId` chosen by Rust (`logonId: 0` passes through) | None |
| OS-registered state | The owed Mac Steam go-online record (read by `wrap_restore_if_owed`) and the Keychain item and its ACL. The `mac-steam-online-restore` boot step calls the restore from TS | Keep the Keychain item byte-for-byte (same service, account, slot). Replace the TS boot call with an in-process call at shell boot. No re-registration |
| Secrets and env vars | `GAMELIB_DEV_SECRET_VAULT=1` (dev only, gated on `tauri::is_dev()`), `GAMELIB_STEAM_MAC_PATH=off` (Mac Steam owned-apps opt-out, read by `macSteamPathFlag.ts`) | The Rust Refresh must read `GAMELIB_STEAM_MAC_PATH` with the same `off` rule; the vault arm keeps its double gate. [VERIFIED: CLAUDE.md for the opt-out; info_secrets.rs `DEV_SECRET_VAULT_ENV`] |
| Build artifacts / installed packages | `src/common/types/ipc/ipcSchemaSnapshot.json`, `src-tauri/src/ipc_contract.rs` (generated), `nativeChannels.json`; the SEA sidecar bundle (`sidecar.js`) | Regenerate with `pnpm gen:ipc-contract` and commit; rebuild the sidecar (`pnpm build:sidecar`) before any live check, since `tauri:dev` does not (memory) |

## Common Pitfalls

### Pitfall 1: The nested-runtime refusal
**What goes wrong:** a native handler that calls the sync steamcm facade from a tokio blocking thread gets `steamcm:nested-runtime` for every call.
**Why it happens:** `block_on_guarded` refuses whenever `Handle::try_current()` is `Ok`, and a blocking-pool thread has the runtime context [ASSUMED].
**How to avoid:** async crate entry points spawned on the steamcm runtime (Pattern 2). Add a Wave 0 test that calls the entry from inside a Tauri-style runtime.
**Warning signs:** every native Steam call answering `steamcm:nested-runtime`.

### Pitfall 2: The one-shot refresh logon grant race
**What goes wrong:** the grant armed by dispatch N is consumed by refresh N+1 or by none.
**Why it happens:** `consumeSteamRefreshLogonGrant()` must be the first synchronous statement of `refresh()`; moving the arm and the consume to two async ops reorders them.
**How to avoid:** the arm op completes before the fan-out starts (await it in `handleRefreshLibrary`), and the consume happens at the start of the Rust refresh op. Golden both orders, including a named non-Steam runner, which must never arm a Steam grant (T-d61-03).
**Warning signs:** a Refresh from the button that shows "deferred" and no logon.

### Pitfall 3: Token read count regression
**What goes wrong:** a Keychain prompt per acquire (the 20+ prompts per boot incident) or a repeat prompt inside 120 s of a failed read.
**Why it happens:** the cache, dedupe and negative memo are in the TS store, not in the keyring call.
**How to avoid:** Headline 8; count source reads in tests (N concurrent callers produce one read; a failure is not re-read for 120 s; a success is cached for the process; `invalidate` bumps the epoch so an in-flight read from before a sign-out cannot repopulate).

### Pitfall 4: Fences lost across the async boundary
**What goes wrong:** a sign-out during an in-flight finalise leaves a token stored and `isLoggedIn` true; an overlapping poll finalises twice.
**Why it happens:** the TS uses `getSignOutCount()`, `getSession() === slot`, a memoised `slot.finalize` promise and a `STATUS_READ_FAILURE_LIMIT = 3` failure counter; each is easy to drop in a rewrite.
**How to avoid:** the sign-in goldens (Validation Architecture) assert the token write order (store the token BEFORE the persona logon, D-06 of 79), the `clearToken` on a superseded finalise, a single finalise under overlapping polls and the `done` poll that returns without a username.

### Pitfall 5: Redeem ambiguous result re-sent
**What goes wrong:** a key is spent twice or a success is reported as failure.
**Why it happens:** the ambiguous path (socket died after send) must verify by licence diff and NEVER resend; a null licence list means "unknown", not "owns nothing" (C1/WR-05).
**How to avoid:** port `verifyAmbiguousRedeem` with its `before: Set<number> | null` semantics and golden: no pre-list returns `redeem-failed` without resending; a new package id in the after-list returns `success` with `packageList` of `{ "<id>": "" }`.

### Pitfall 6: Boot work becomes unbounded
**What goes wrong:** a Rust boot step (configure, `wrap_restore_if_owed`, the keyring probe) waits without a limit and holds exit.
**How to avoid:** bound each (the TS `steamcm_configure` was "one rustInvoke bounded by the transport's own timeout", now it needs its own bound); hold a Shutdown Registrant only while work is in flight. The configure gate's retry-on-next-op disappears because configure is in-process at boot: **confirm with a test that a failed configure does not strand later ops** (the C2/WR-04 incident the gate was written for).

### Pitfall 7: Secrets in logs
**What goes wrong:** a Debug print or an error string carries a token, password, guard code or key.
**How to avoid:** the generated Args structs already redact (`<redacted>`, tested in `steamcm_dispatch.rs`); the new structs for sign-in and redeem need the same, with the same test; log lines name channel, reason and counts only. The redeem `invalid-request` boundary and the "never log the key" rule are golden cases.

### Pitfall 8: The Humble lane
**What goes wrong:** 90 deletes `SteamUser` while Phase 94's Humble worktree (merged into main in part, replanned) still imports `Pick<SteamUser,'isLoggedIn'>`.
**How to avoid:** keep an `isLoggedIn` member on the shim and tell the 94 lane; check `git log` for Humble merges before each 90 plan.

## Code Examples

### The redeem outcome table to port (verbatim from the TS)
```ts
// Source: src/backend/storeManagers/steam/userRedeem.ts (read this session)
const EPurchaseResult = {
  Unknown: -1,
  OK: 0,
  AlreadyOwned: 9,
  RegionLockedKey: 13,
  InvalidKey: 14,
  DuplicatedKey: 15,
  BaseGameRequired: 24,
  OnCooldown: 53
} as const
// OK -> 'success'; AlreadyOwned -> 'already-owned'; OnCooldown -> 'rate-limited';
// InvalidKey, DuplicatedKey, RegionLockedKey, BaseGameRequired, Unknown and any other -> 'invalid'.
// A rejection with no numeric purchaseResultDetails -> { outcome: 'error', message: 'redeem-failed' };
// no lease -> { outcome: 'error', message: 'not-connected' }; a malformed payload at the boundary
// -> { store: 'steam', outcome: 'error', message: 'invalid-request' } (never reaching redeem).
```

### The trigger allowlist and grant (verbatim)
```ts
// Source: src/backend/storeManagers/steam/authTrigger.ts (read this session)
export type SteamAuthTrigger = 'startup' | 'user-refresh' | 'game-page' | 'user-install' | 'user-play' | 'login' | 'boot-probe'
const ORIGIN_TO_TRIGGER = {
  'action-icons-refresh-button': 'user-refresh', 'redeem-steam-key': 'user-refresh',
  'steam-sync-notice-retry': 'user-refresh', 'clear-cache': 'user-refresh',
  'steam-store-exit': 'user-refresh', 'login-success': 'login', 'steam-login': 'login'
}
// grants: 'user-refresh' | 'login' | 'store-exit' ('store-exit' = origin 'steam-store-exit', inferred, never escalates)
// own-property guard on the origin lookup ('__proto__' / 'constructor' map to 'startup')
```

### The acquire reply Rust returns today (the shim keeps this wire shape)
```ts
// Source: src/backend/storeManagers/steam/rustSession.ts (read this session)
type RustAcquireResult =
  | { ok: true; leaseId: number; steamId: string }
  | { ok: false; refusal?: AuthSessionRefusal; logonFailure?: { kind: string; eresult?: number | null } }
// request today: [{ refreshToken: token, reason, logonId: 0 }]   (the token argument goes away in 90;
// Rust reads its own token source. The sign-in finalise needs an explicit-token variant, `login`.)
```

### Sign-in constants to copy (verbatim)
```ts
// Source: src/backend/storeManagers/steam/userSignIn.ts (read this session)
const RUST_WAIT_INTERVAL_MS = 1000
const RUST_WAIT_MAX_ITERATIONS = 200
const STATUS_READ_FAILURE_LIMIT = 3
const WRONG_GUARD_CODE_ERESULTS: readonly number[] = [65, 88]
// guard failure reasons: 'wrongCode' | 'failed' | 'expired'
// guard code normalised: code.trim().toUpperCase()
// persona name falls back to accountName || 'Steam User'; SIGN_IN_PERSONA_TIMEOUT_MS bounds getPersonas
```

### Native channel set for this phase
`checkSteamInstalled`, `steamStartQR`, `steamPollQR`, `steamPollCredential`, `steamStartCredentials`, `steamSubmitGuard`, `getSteamUserInfo`, `logoutSteam` (a **send**, the G-30-01 rule: a send registered as a handle fails silently), `redeemSteamKey`, `steamClientSetupStart`, `steamClientSetupRecheck`, and `getSteamSyncedAt` (owner-held since 89, reads `steam_sync`). [VERIFIED: sidecar/steamAuthFlowRegistration.ts, read in full] The remaining channels in that file (bottle, bridge route, `getSteamInstallSize`, `steamRemoveAllCopies`, `persistBottleWineVersion`, `isSteamBottleEligible`, `setSteamBridgeUserRoute`) are 90.1/90.2/96 and stay registered. Each native channel needs a `nativeChannels.json` entry (`kind`, `slice`, `args`, `returns`, `valid`, `invalid`) and the zod entry in `src/common/types/ipc/steamAuth.ts` deleted. [CITED: 83-CONTEXT D-04/D-06/D-07 via 90-CONTEXT D-06]

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| TS `SteamUser` class owning policy, lease table and the CM client facade | Rust CM session (79) + TS policy shim | Phase 79 | 90 moves the policy; the shim shrinks as 90.1/90.2/95-97 delete callers |
| Sidecar-registered Steam auth flow channels | Native router channels with Rust args as schema | Phase 83 onward | Zod entries deleted, snapshot regenerated |
| TS poll-event handler / outbox for library state | Rust owner + mirror frames | Phase 89 | Services call the owner's write API |
| steam-user retired; Rust logon needs no go-offline wrap | Rust CM + `RestoreOnlyWrap` | Phase 79-81 | Only the owed-record restore remains |

**Deprecated/outdated:**
- `steamCmConfigGate.ts`: existed because configure was one boot RPC that could fail; in-process configure at shell boot removes the need. Delete with a test proving a failed configure retries or boots cleanly.
- `steamStartupKeyringDeferral.test.ts`'s `isSteamAuthUnlocked` assertions: port as goldens or note them as the pinned latch behaviour (Headline 9).

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | A tokio `spawn_blocking` thread has the runtime context entered, so `Handle::try_current()` is `Ok` and `block_on_guarded` refuses it | Headline 7, Pitfall 1 | Low: the async-entry design is correct either way; only the stated reason changes |
| A2 | `refreshLibrary` cannot go native in 90 because other managers are TS until 91-94, so the Steam manager keeps a thin `refresh()` shim to a Rust op until 98 | Headline 2 | If the user wants SC1 literally ("Refresh on a native channel"), a Steam-specific renderer channel plus a changed renderer call would be needed, which touches D-15 (renderer untouched) |
| A3 | Rust can read `bridgeAllowlist.seedIds()` and `listKnownFixMac32AppIds` without calling TS | Headline 3 | If TS-only, D-05's no-reverse-call rule forces passing them as args from the shim, which keeps a TS leg in Refresh |
| A4 | The `backfillBridgeLaunchTargets` step can run after the Refresh on an open-session lease with the same effect | Headline 3 | Timing delta; if the bridge titles need the Refresh's own lease, a hold-and-release op is required |
| A5 | `StoreHost` can do an atomic read-compare-write for `steam_metadata`, or gain one cheaply | Headline 5 | Without it the stale-skip is racy; a small host API addition becomes part of the phase |
| A6 | Phase 94's Humble lane keeps `steamUser.isLoggedIn` as its only Steam dependency | Headline 4, Pitfall 8 | A second Steam member would need a shim row |
| A7 | The `sign-in-probe-state` row flips at 94 (derived from column counting in the ownership table) | Headline 4 | If it flips earlier, the frame sink is unnecessary |
| A8 | Native channels carrying a long op (a 150 s Refresh does not apply, as Refresh stays on rustInvoke) have an adequate renderer timeout for QR/credential polls | Open Questions | Sign-in polls are short; only the guard-submit wait and `startCredentialLogin` settle (up to the Rust flow's 120 s/180 s deadline) are long |
| A9 | No new third-party crate or npm package is needed | Standard Stack | A plan that adds one must go through the legitimacy checkpoint |

## Open Questions (RESOLVED)

> Resolved at planning: Q1 by user approval (90-CONTEXT D-24); Q2-Q4, Q6, Q7 by the planner's decisions P-04, P-05, P-06, P-08, P-09; Q5 (setupDownloads.ts owner) deferred to 90.1/96 (P-07).

1. **Does the user accept "Refresh runs in Rust, reached through the `refreshLibrary` fan-out shim" as meeting SC1 for Refresh?** (A2)
   - What we know: `refreshLibrary` is cross-store, TS-registered, runs the Humble tail, and Epic/GOG/Amazon/Humble managers are TS until 91-94.
   - What's unclear: whether SC1's "native Rust channels" was meant to include Refresh literally.
   - Recommendation: take the shim reading, schedule the row to 98, record it in the 90 plan's design record, and have the user confirm at plan review.

2. **Are `bridgeAllowlist` seeds and the Mac32 known-fix list readable from Rust?** (A3)
   - What we know: Rust passes them as `bridgeAllowlist` and `knownFixMac32` strings today; TS builds them.
   - What's unclear: whether the allowlist is a static `src/common` JSON (readable like `enginePins.json`) or computed from TS state.
   - Recommendation: Wave 0 task: grep the two sources; if static, read them in Rust like `gamelib-knownfix` reads its overlay catalogue; if computed, pass them as shim args and say so before planning.

3. **What is the owner of `steam_metadata` compare-and-set?** (A5) Check `gamelib-store`'s host API for an atomic compare-and-write; if absent, add it as the first Refresh plan.

4. **Where does the nested-runtime guard bite?** (A1) Wave 0 probe: call a facade entry from a `spawn_blocking` closure and from a `tauri::async_runtime` task. Record the result in the design record.

5. **Who deletes `setupDownloads.ts` and `provisionBottle.ts`'s `SpawnDeps` dependency?** `setupDownloads` is on 90.1's list but `provisionBottle` (96) still imports it (Headline 6a). Ruling needed before 90.1 is planned; for 90, the `clientSetup` port is unaffected.

6. **Does a native renderer channel have a shorter timeout than `RUST_LONG_INVOKE_TIMEOUT_MS`?** Check the native router and `INVOKE_TIMEOUT` (`src-tauri/src/main.rs:49`) before choosing which sign-in calls run native; `startCredentialLogin` can wait up to the flow deadline when the account needs no guard.

7. **The `signInProbe` Steam probes under 90.** `pass.ts` calls `steamUser.probeCredentialPresence()`, which notes the `boot-probe` trigger (sticky unlock) and reads the keyring once; the replacement Rust op must read through the same cached token source so the boot probe and the first Refresh do not double-prompt.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| node | Jest, goldens, ipc contract generator | yes | v22.23.4 | — |
| pnpm | `pnpm test:ci`, `gen:ipc-contract`, `check:ipc-contract`, `lint`, `codecheck`, `planning-gates` | yes | 10.28.0 | — |
| cargo / rustc | `cargo test -p …`, `cargo test --bin gamelib-shell` | yes | 1.99.1 | — |
| gsd-tools.cjs | research tooling | yes (`~/.claude/gsd-core/bin/gsd-tools.cjs`) | — | — |
| A real Steam account, Mac Steam, a Keychain | live proof | not needed in 90 (D-03); 90.2 gate | — | Goldens, scripted `requestRustInvoke` and a fake `SteamTokenSource` |
| Windows and Linux runners | CI legs | CI only (D-21) | — | Golden replay on the three-OS matrix |

`cargo test` and `jest` were not run this session (read-only research); the toolchain probes above were. No missing dependency blocks planning.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | jest 29 (Backend project) for TS; `cargo test` for Rust (`#[tokio::test(start_paused = true)]` for the 1 s sign-in wait, the 60 s idle grace and the 120 s memo) [VERIFIED: 89-VALIDATION.md "Test Infrastructure"] |
| Config file | repo `jest.config` (project "Backend"); per-crate `Cargo.toml` |
| Quick run command | `npx jest src/backend/__tests__/steamServicesPortComplete.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` and `cd src-tauri && cargo test -p gamelib-steamsvc -p gamelib-steamcm` |
| Full suite command | `pnpm test:ci`; the explicit `-p` list in `.github/workflows/rust-test.yml` (now including `gamelib-steamsvc`); `cargo test --bin gamelib-shell`; `pnpm check:ipc-contract`; `pnpm codecheck`; `pnpm lint`; `pnpm planning-gates`; `pnpm smoke:sidecar` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| STM-02 / SC1 | QR, credentials, SteamGuard, sign-out, redeem and Refresh match TS goldens | golden replay (Rust) | `cargo test -p gamelib-steamsvc --test golden_signin --test golden_signout --test golden_redeem --test golden_refresh` | no, Wave 0 |
| STM-02 / SC2 | Token stays in the keyring, no extra prompt: one read per N concurrent callers, cached success, 120 s failure memo, epoch invalidation | unit with a fake `SteamTokenSource` | `cargo test -p gamelib-steamsvc --test token_source` | no, Wave 0 |
| STM-02 / SC2 | Configure at boot is bounded and a failure does not strand later ops | unit | `cargo test -p gamelib-steamsvc --test configure` | no, Wave 0 |
| STM-02 / SC2 | Shell token source resolves only the allowlisted slot, dev vault only for `1` and dev build, log lines carry channel/account/outcome only | shell unit | `cd src-tauri && cargo test --bin gamelib-shell steam_secrets` | no, Wave 0 |
| STM-02 / SC3 | The named TS and registrations are gone; shim rows scheduled; mirror and shim schedule tests amended | TS gate | `npx jest src/backend/__tests__/steamServicesPortComplete.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts` | no, Wave 0 |
| STM-02 / SC3 | Native channels: Rust args are the schema, zod entries deleted, snapshot regenerated | contract | `pnpm check:ipc-contract` and the native channel parity tests | exists (extend) |
| STM-02 / SC4 | Three-OS CI list includes the new crate | CI config test | `npx jest src/backend/__tests__/cargoFeatures.test.ts` | exists (amend) |
| D-03 | Goldens dense enough to localise a 90.2 failure | tagging | each golden case is tagged with the `90-CONTEXT` D-12 item it localises (items 3, 5, 6, and the Refresh half of 1 and 2) | no, Wave 0 |

### Golden families to record from the TS before porting (Wave 0)
Record in the `steamServicesOracle` harness, one family per directory under `src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/`. The existing TS tests that already assert these behaviours are the starting oracle: `user.test.ts`, `userSignIn.rustEngine.test.ts`, `user.rustEngine.test.ts`, `userRedeem.rustEngine.test.ts`, `authTrigger.test.ts`, `tokenStore.test.ts`, `steamStartupKeyringDeferral.test.ts`, `probeCredentialPresence.test.ts`, `credentialsMissing.test.ts`, `clientSetup.test.ts`, `library.refresh.test.ts`, `library.refresh.rust.test.ts`, `library.rustRefresh.test.ts`, `library.macSteamRefresh.test.ts`, `anonymousClient.rustEngine.test.ts`, `cm/__tests__/RustCmClient.test.ts`, plus the sidecar `keyringTokenStore.test.ts` and `steamAuthFlows.test.ts`.

| Family | Cases that must be recorded (each asserts entries and emits, not `applied` flags, D-14) | Localises (D-12 item) |
|---|---|---|
| `token` | read outcomes (present, absent, unreadable timeout/unavailable); N concurrent readers = 1 source read; success cached; failure memo window; epoch invalidate; write then clear order | 5 |
| `trigger` | origin to trigger allowlist, own-property guard, grant per origin, `store-exit` non-escalation, runner gate (named non-Steam runner never arms), consume-once, reset on sign-out, `boot-probe` sticky latch | 5, Refresh half of 1 |
| `session` | acquire refusals (`shutting-down`, `not-signed-in`, `token-unreadable`, `token-absent` sets `credentialsMissing`, `logon-rejected` records a failure and a credential-refusal verdict, `client-not-ready`); generation fence on a sign-out mid-logon; `healthy` verdict on success; `ensureConnected`; `acquireOpen`; lease table `getClient` returning the most recent lease and a lease-less call failing `leaseUnknown` (79 C1/CR-01) | 1, 5 |
| `signin_qr` | start (flow ok / no flow), poll sequences (waiting, challenge-URL rotation reported once, done then finalise in background returning no username first), 3 consecutive status-read failures then cancel and error, supersede by a newer attempt, sign-out during finalise clears the stored token | 5 |
| `signin_credentials` | start outcomes (error, `guard_required` email / device / approve-only, waiting then settle), guard submit (`wrongCode` for 65 and 88, `failed`, `expired`, `unknownFlow`, done), overlapping polls finalise once, token written before persona logon, persona fallback `'Steam User'`, `userData` written only while not signed out | 5 |
| `signout` | exact order: generation bump, drop leases, anon close `'logout'`, sign-in reset, trigger reset, Rust logout, token clear, `isLoggedIn`/`userData`/`credentialsMissing` deleted, `noteSignedOut` | 5 |
| `redeem` | every `EPurchaseResult` bucket, ambiguous with and without a pre-list, transport failure, not-connected, malformed payload `invalid-request`, no key in any log | 6 |
| `refresh` | deferred (no grant, no open session: restore-local reconcile and `idle`), Mac Steam source success, Mac Steam fallback reasons, apply failure on the Mac path is NOT a fallback, CM lease refusal reasons and `failed` emits, no `steamID`, `syncing` before call, inputs built, `failOwned`, metadata stale-skip counts, `afterRefresh` reconcile for new appIds, final `idle` and `"<n> games synced"` | 1, 2, 3 |
| `client_setup` | `ensureSteamClientReady` statuses (`ready`, `needs-install`, `needs-launch`, non-numeric appId rejected), `steamClientSetupRequired` payloads, per-OS guided-install argv (golden argv per platform, never run) | Install path of 1 |
| `probe` | `probeCredentialPresence` outcomes (`unknown`, `healthy`, `expired`) and that a signed-out account never notes the trigger | 3, 5 |

Vacuous-pass guards (82 D-05): every golden family has a `MANIFEST.json {count, floor}` and a Rust replay that prints `compared N floor N` and fails if N is below the floor; every census-style TS gate has a floor and a planted-empty-input test that must fail. The new `steamServicesPortComplete.test.ts` asserts the deleted paths stay deleted, forbidden symbols are absent (comments stripped) and the walk saw at least a pinned number of files, like `steamCmPortComplete.test.ts`.

### Sampling Rate
- **Per task commit:** the touched crate's quick command plus the two TS gate tests
- **Per wave merge:** `cargo test -p gamelib-steamsvc -p gamelib-steamcm -p gamelib-steamlib -p gamelib-steampoll`, `npx jest src/backend/__tests__ src/backend/sidecar src/backend/storeManagers/steam src/backend/signInProbe`, `pnpm check:ipc-contract`, `pnpm codecheck`
- **Phase gate:** `pnpm test:ci`, `pnpm lint`, `pnpm planning-gates`, `pnpm smoke:sidecar`, `pnpm find-deadcode`, the full `rust-test.yml` crate list on three OS legs, `cargo test --bin gamelib-shell`; the ceilings (`backend-di-ceilings`, jest-mock baselines, tests-scope lint ceiling) lowered in the same commit as each deletion. [CITED: PITFALLS.md evidence at line 64]

### Wave 0 Gaps
- [ ] `src/backend/testUtils/steamServicesOracle/harness.ts` and the ten recorder tests (write-once; deleted in the plan that deletes their TS)
- [ ] `src-tauri/crates/gamelib-steamsvc/` scaffold, `golden_*.rs`, fixtures, `MANIFEST.json` files
- [ ] the nested-runtime probe (Open Question 4) and the `StoreHost` compare-and-set check (Open Question 3)
- [ ] the shim schedule table and the amended `steamLibShimSchedule.test.ts`, `storeMirrorSchedule.test.ts`, `82-STATE-OWNERSHIP.md` (one commit)
- [ ] `cargoFeatures.test.ts` lockfile name list and `rust-test.yml` `-p gamelib-steamsvc`

## Security Domain

Security enforcement is enabled (absent in config means enabled). `.planning/config.json` carries no `security_enforcement: false`. [VERIFIED: config.json read this session]

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes | Steam Web API `IAuthenticationService` flows in `gamelib-steamcm`; the services crate only stores the refresh token and finalises |
| V3 Session Management | yes | One refresh token in the OS keyring, sign-out fence and generation counter, `clearToken` on a superseded finalise |
| V4 Access Control | yes | Keyring slot resolved through the compile-time allowlist `keyring_account` (T-28-03); native channels reachable only from the renderer allow-list |
| V5 Input Validation | yes | Generated `*Args::from_args` with `deny_unknown_fields`; `nativeChannels.json` accept/reject vectors; the redeem payload trust boundary (`store !== 'steam'`, non-string or empty key answers `invalid-request`) |
| V6 Cryptography | yes (no hand-rolling) | Keychain via `keyring`; the Web API RSA password encryption stays in `gamelib-steamcm` (`rsa`); the services crate holds no crypto |
| V7 Error handling and logging | yes | No token, password, guard code, key, account name or SteamID in any log or error; `Debug` redaction tests on every secret-bearing Args struct (T-28-04) |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Renderer addressing an arbitrary Keychain entry | Elevation of privilege | Slot allowlist in `keyring_account`; the Steam source names no account of its own (T-28-03) |
| Secret reaching `gamelib.log`, which users attach to bug reports | Information disclosure | Redacted `Debug`, channel/reason/count-only log lines, fixed error categories (`timeout`, `unavailable`) (T-28-04, T-94-38 precedent) |
| Spawning a renderer-named executable (the Mac Steam owned-apps helper) | Tampering / Elevation | `helper_path_ok` must resolve to the bundled `steam-bridge-helper` (T-79-104); the Refresh port keeps it |
| Dev vault used in a packaged build | Information disclosure | Gate on `GAMELIB_DEV_SECRET_VAULT` exactly `1` AND `tauri::is_dev()` |
| A stale sign-in finalising after sign-out leaving a live token | Spoofing / Repudiation | Sign-out count and slot-identity fences; `clearToken` on supersede; golden both orders |
| A guided installer fetched over HTTP or run with a silent flag | Tampering | Keep T-21-20: HTTPS only, non-silent run (Windows `Start-Process -Verb RunAs`, macOS `open` the dmg, Linux link-out); golden the argv |
| Key replay by resending an ambiguous redeem | Tampering | Never resend; verify by licence diff only |
| Untrusted renderer `origin` string unlocking the keyring or granting a logon | Elevation | Allowlist (never denylist), own-property guard, `boot-probe` never mappable from a renderer origin (T-49-16) |

## Sources

### Primary (HIGH confidence, read this session)
- `.planning/phases/90-steam-services-and-typescript-depot-path/90-CONTEXT.md`, `.planning/ROADMAP.md` (Phase 90 / 90.1 / 90.2 entries), `.planning/REQUIREMENTS-v0.11.md` (STM-02), `.planning/phases/89-steam-library-state/{89-RESEARCH.md,89-VALIDATION.md,89-CONTEXT.md}`, `.planning/phases/82-…/82-STATE-OWNERSHIP.md`, `.planning/research/v0.11/{SUMMARY,PITFALLS}.md`
- TS read in full or in the cited ranges: `storeManagers/steam/{user,rustSession,userSignIn,userSignInState,userRedeem,authTrigger,tokenStore,logonVerdict,anonymousClient}.ts`, `cm/{SteamCmClient,liveLeaseClient,rustSteamCm}.ts`, `clientSetup.ts` (head), `library/{refresh,rustRefresh}.ts`, `sidecar/{steamAuthFlowRegistration,steamFlowRegistration (refresh handler),steamCmConfigGate,keyringTokenStore (head),sidecarRpc (timeouts),bootstrap (step names)}.ts`, `signInProbe/{outcomes,sessionEpoch}.ts`, `stores/mirrorCell.ts` (head), `__tests__/{steamLibShimSchedule,storeMirrorSchedule,steamCmPortComplete}.test.ts`, `testUtils/steamLibOracle/harness.ts`
- Rust read: `src-tauri/src/{steamcm_dispatch,keyring_dispatch (head and account allowlist),humble_secrets (head),native_router (head),native_handlers (head),store_dispatch (head),steamlib_dispatch (head)}.rs`, `crates/gamelib-steamcm/{Cargo.toml,src/runtime.rs,src/facade.rs (entry points)}`, `crates/gamelib-steamlib/src/metadata.rs (head)`, `src-tauri/crates/README.md`
- `Skill("gamelib-conventions")`, `Skill("spike-findings-gamelib")` (Rust migration of the Steam stack section: logonID coexistence is moot once steam-user is retired; install one rustls provider; GameLib owns steam-vent liveness; wrap is insurance, restore-only)
- Tooling probes: `node --version`, `pnpm --version`, `cargo --version`, `rustc --version`

### Secondary (MEDIUM confidence)
- `graphify query` results (truncated subgraphs used for orientation only; every cited fact was confirmed by a direct file read)

### Tertiary (LOW confidence, marked [ASSUMED])
- Tokio blocking-thread runtime-context behaviour (A1); native-router timeouts for long channels (A8); Phase 94 lane scope (A6)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH, all in-repo crates, no new packages
- Architecture: MEDIUM, the crate layout and the sign-in frame sink are reasoned from the 89 and 94 precedents, not built
- Pitfalls: HIGH for the TS behaviours (read from source), MEDIUM for the Rust runtime interaction (A1)
- Deletion and shim inventory: HIGH (import census and call-site grep this session), but the per-row `deletedBy` reassignment is the planner's Wave 0 task

**Research date:** 2026-12-02
**Valid until:** 2026-12-16 (fast-moving: Phase 94 is merging Humble work into main in parallel and may change `steamUser.isLoggedIn` consumers, the `sign-in-probe-state` owner or the secrets crate)
