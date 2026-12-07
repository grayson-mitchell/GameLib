# Phase 90: Steam services and TypeScript depot path - Context

**Gathered:** 2026-11-24
**Status:** Ready for planning (Phase 90 first; 90.1 and 90.2 plan from this same file)

<domain>
## Phase Boundary

Every non-bridge Steam operation is served by Rust and its TypeScript is deleted (STM-02). That
covers sign-in (QR, credentials, SteamGuard), redeem, install, update, uninstall, launch
dispatch, `steamLaunchWatch`, Mac Steam adoption with the pending-adoption record and
restart-on-Play, `depot/` and `depotRust/`, and the Steam-services state rows that
`82-STATE-OWNERSHIP.md` flips in 90: `steam-session-state:signIn`, `steam-user`,
`steam-anonymous-client`, `steam-token-store`, `steamcm-config-gate`, `steam-install-runtime`,
and the store mirrors `steamConfigStore` (see its R2 note), `steam_pending_adoption`,
`steam_update_prompt_ack` and `steam_direct_launch_verdict`. The CM session and depot calls become
in-process Rust calls and `ShellJobHost` goes (SC3).

**This work is split into three sub-phases (D-01)** that run in order and share this CONTEXT:

- **90: Steam session, sign-in and redeem.** The CM session, anonymous client, token store and
  configure gate run in-process. Sign-in (QR, credentials, SteamGuard), sign-out, redeem and
  Refresh run on native channels.
- **90.1: Install, update, uninstall and the depot path.** `depot/`, `depotRust/`, the depot job
  registry and progress run in-process with no `ShellJobHost`. Install, update (with the badge and
  update prompt), uninstall, verify and the shared-redist download (D-09) move too.
- **90.2: Launch, adoption and the router.** The launch route, `gameLaunch`, `steamLaunchWatch`,
  `directLaunch`, Mac Steam adoption and restart-on-Play move. `games.ts` is deleted and replaced by
  the thin TS router (D-04). Runs the one live gate (D-12).

Out of scope: the bridge install, launch, bottle, DRM, overlay and known fixes (95–97). Their TS
stays and is reached through the D-04 router. Also out: the download manager queue (93, which
calls the router until then), Steam Move install (Phase 101, todo
`2026-11-20-implement-steam-move-install.md`), and Phase 89's library state (already Rust when 90
starts).

</domain>

<decisions>
## Implementation Decisions

### Phase shape
- **D-01:** **Three sub-phases: 90 (session, sign-in, redeem) → 90.1 (install, update, uninstall,
  depot) → 90.2 (launch, adoption, router, `games.ts` deletion).** The order is fixed: every
  install, depot-key and redeem call rides on the in-process session, and `games.ts` goes last,
  once nothing non-bridge needs it. Each sub-phase records its own goldens from the TS before
  porting and deletes its own TS and registrations. Non-bridge Steam TS is about 22k lines across
  these areas (install/depot about 8.2k, launch/watch/directLaunch about 4.6k, update/uninstall/verify
  about 3.4k, sign-in/redeem/CM/token about 3.1k, `games.ts`+metadata about 1.6k, adoption/Mac
  Steam about 1.5k), plus shared helpers.
- **D-02:** **The ROADMAP is amended in this discussion.** The Phase 90 entry is rewritten and 90.1
  and 90.2 are inserted, with SC1–SC4 divided between them and SC4's deletion list split by slice.
  Phases 91 and 95 now depend on 90.2. Each sub-phase goes straight to `/gsd-plan-phase`, with no
  separate discuss.
- **D-03:** **Gates: goldens only for 90 and 90.1; one live gate at the end of 90.2 (D-12).** 90
  and 90.1 close on goldens and three-OS CI with no signed build checkpoint and no operator
  session. A live failure in 90.2's gate may trace back to any of the three, so research should
  make the goldens of 90 and 90.1 dense enough to localise it.

### Bridge seam
- **D-04:** **`games.ts` is deleted and a thin TS router replaces it until 97.** For install,
  update, uninstall, launch and stop, the router asks Rust for the route (D-05). It sends bridge
  routes to the bridge TS and every other route to typed Rust shims. Its body is only that branch:
  no state, no orchestration. Bridge modules use `SteamGame` 28 times, almost all as a type
  parameter. They take a narrow `SteamGameHandle` interface (appId, the reads they need through
  the D-07 mirror, writes through shims) in place of `SteamGame`. Each bridge branch of the router
  is a schedule-test row deleted with its bridge slice: install in 95, launch and stop in 96, DRM
  in 97. TS calls Rust and Rust never calls TS, following 87 D-03 and 88 D-01 and ARCHITECTURE
  anti-pattern 2. — **Reversibility:** costly — every bridge module's signature moves from
  `SteamGame` to `SteamGameHandle`, and 95–97 each remove a branch.
- **D-05:** **Rust owns the route verdict from 90.2.** `bridgeRouteVerdict`, `isBridgeEligible`
  (`gameEligibility.ts`) and the launch-route choice in `launchDispatch.ts` are ported in 90.2 and
  pinned by goldens. The router only branches on the answer, so "which path" has one owner. The
  verdict reads the bridge's on-disk facts (for example `findBridgeInstallBottle`) in Rust, without
  calling the bridge TS. If research finds a verdict input that only the bridge TS can compute,
  it surfaces that before planning 90.2, with no reverse call.
- **D-06:** **Operations with no bridge branch go on native channels.** Sign-in, sign-out, redeem,
  Refresh, the Mac Steam adoption ops and any other Steam channel with no bridge route become
  native Rust handlers, with no sidecar fallback, the zod entry deleted and the IPC snapshot
  regenerated (83 D-04/D-06/D-07, 89 D-19). Only install, update, uninstall, launch and stop pass
  through the D-04 router. The TS download manager calls the router until 93.
- **D-07:** **The 89 D-01 mirror and write shims are re-scheduled per user.** Each mirror reader
  and write shim gets the phase that ports its last TS user. Rows used only by non-bridge code are
  deleted in 90, 90.1 or 90.2. Rows the bridge TS still uses move to 95, 96 or 97.
  `82-STATE-OWNERSHIP.md` and the schedule tests (`storeMirrorSchedule.test.ts` and the shim
  schedule test) are amended together, in the sub-phase that changes each row. 90.2's last plan
  leaves no mirror row or shim whose only callers are non-bridge. The same per-user rule applies to
  the 90-scheduled store mirrors: `steamConfigStore` stays until 96 per R2, and any of
  `steam_pending_adoption`, `steam_update_prompt_ack` and `steam_direct_launch_verdict` that bridge
  code reads moves likewise.
- **D-08:** **SC4 holds by name.** `games.ts`, `depot/`, `depotRust/`, `gameLaunch`,
  `steamLaunchWatch` and `macSteam*` are deleted with their registrations. The router is a new,
  scheduled file, not a renamed `games.ts`.

### Shared redistributables
- **D-09:** **The 228980 download is ported in 90.1, and the lock moves to `bridge/`.**
  `depot/sharedRedist.ts` (511 lines) downloads the Steamworks Common Redistributables with the same
  plan, depot-key and content-server code 90.1 ports. It becomes a Rust depot job, and its bridge
  callers (`bridge/sharedRedistInstall.ts`, `gameInstallBridge.ts`, `gameBridgeWineLaunch.ts`,
  `bridge/bridgeRuntime.ts`) reach it through a shim deleted in 95. `depot/sharedRedistLocks.ts`
  (44 lines) moves unchanged to `bridge/` and flips to Rust in 95, as the
  `steam-install-runtime:shared-redist-lock` row says. `depot/` is fully deleted in 90.1.

### Sign-in and redeem
- **D-10:** **Sign-in state, the token store and the anonymous client become Rust state in 90.**
  This is the `steam-session-state:signIn` half that 89 left in TS (82 R4). The token stays in the
  OS keyring through the existing Rust dispatch with no new Keychain prompt (85 SC3). The
  auth-unlock latch, sign-in UI events and their payloads are unchanged (89 D-18).
- **D-11:** **Redeem is proven live only on its error paths.** No key is spent. Success is pinned
  by goldens from the TS (D-14).

### Live gate (90.2 only)
- **D-12:** **The one operator gate is a signed 90.2 build installed over a signed Phase 88
  build**, because 89, 90 and 90.1 produce no gated signed build (D-03, D-13). It is authored as
  `90.2-HUMAN-UAT.md` before 90.2's coding, in the UAT item shape (gamelib-conventions), and any
  offline step follows the offline-UAT memory. Six items:
  1. **Refresh mid-install, launch, uninstall.** Start a native depot install of a Steam game and
     run an explicit Refresh mid-download. The install state survives, the install finishes and
     shows as installed with its size, and one launch moves launching → playing → done with
     playtime recorded and no stale status. Then uninstall: the files are gone and the entry
     returns to not installed. This is the live uninstall proof 89 deferred.
  2. **Update badge.** A game with a pending update shows the badge. Updating clears it, and the
     badge stays cleared after a Refresh and after a restart.
  3. **Upgrade and crash survival.** The 88 → 90.2 upgrade keeps the library, installed state,
     badges, the sign-in (no Keychain prompt), update-prompt acks and pending-adoption records. A
     `kill -9` of GameLib mid-install followed by reopening shows the game incomplete and
     resumable. A game removed outside GameLib disappears after the boot reconcile.
  4. **Mac Steam adoption and restart-on-Play.** With Mac Steam running, a GameLib install leaves a
     pending-adoption record. Play restarts Steam, Steam adopts the install and the game launches
     through `steam://`. One Mac Steam-managed title also moves through the poll path in item 1 or
     2 (carried from 89 D-15).
  5. **Sign-in.** Sign out, then sign in with QR. Sign out again, then sign in with credentials
     plus a SteamGuard code. Neither raises a Keychain prompt, and the token survives a restart.
  6. **Redeem errors.** An already-owned key and an invalid key each give the right message
     (D-11).
- **D-13:** **Phase 89's live gate moves here.** At the user's direction, 89 closes on goldens and
  three-OS CI only. Its three gate items (89 D-14) are merged into items 1–3 above, and 89 D-15's
  Mac Steam-managed title is merged into item 4. `89-CONTEXT.md` D-14/D-15 are amended in the same
  commit as this file, and no `89-HUMAN-UAT.md` is authored. Bridge-bottle library-state live
  proof still waits for 95–97.

### Carried forward (already decided, not re-asked)
- **D-14:** Goldens are recorded from the TS before porting, in the 88 D-11 shape with the Phase 82
  D-05 vacuous-pass guards. They assert entries and emits, not `applied` flags (89 D-17). Each
  sub-phase deletes a sub-slice's TS once its goldens pass. There is no flag, and a failure is
  fixed in Rust, never revived (87 D-06, 88 D-18, 89 D-16).
- **D-15:** Event names and payloads stay the same, so the renderer is untouched (86 D-08, 89 D-18).
- **D-16:** The launch single-flight has one Rust owner (88 D-04). The ported Steam dispatch joins
  it in-process. The router's launch branch for the bridge joins it through the existing shim.
- **D-17:** Rust writes library and session state only through the 89 actor's field-group write API
  (89 D-10) and run tokens (89 D-11). The ported services are callers of that API, not new writers.
- **D-18:** A quirk found while porting is copied for parity so its golden passes, then fixed
  right away in its own commit after that golden has landed, so a golden diff still never mixes
  a port with a fix. A todo (with the three triage keys) is filed only when the fix is large,
  risky, or needs a human or live check (superseded origin: 86 D-03, 88 D-20).
  *(Amended 2026-12-06, quick 261206-cz5: was "each quirk is filed as a todo"; fix-as-you-go
  per user decision. Phase 90 itself is complete, so this governs the unfinished 90.1 and 90.2
  only; the todos 90.2 filed before this date (see "D-18: what the port kept and where it
  diverged") stand.)*
- **D-19:** The Rust shutdown contract applies: spawns go through `gamelib-proc` (Steam relaunch and
  helpers as `SpawnClass::Helper`), in-flight work (depot jobs, the CM session, adoption watches)
  holds a Shutdown Registrant, exit work fits `ExitBudget::DEFAULT`, and boot work is bounded.
  Load `Skill("gamelib-conventions")` before planning.
- **D-20:** Two-profile rule: the TS golden harness is isolated with `createFakeHomeProfile()`, and
  any real-profile arm (a real Steam root or a real Mac Steam install) is named and justified.
- **D-21:** Windows and Linux are proven by golden replay on the three-OS CI matrix, and any
  real-title live check moves to Phase 99 (86 D-16, 88 D-16).
- **D-22:** v0.11 rules: the gate is authored before coding, and each sub-phase's last plan leaves
  no TS or registration for the modules it ported, except the D-04 router and the D-07 rows that
  are scheduled past it.

### Claude's Discretion
- The crate layout: a Steam services crate as `82-STATE-OWNERSHIP.md` names it, or modules in
  `gamelib-steamcm`/`gamelib-depot`/`gamelib-steampoll`, keeping dependencies one-way (services
  call the 89 actor, never the reverse).
- How `ShellJobHost` is replaced in-process: a `JobHost` that emits to the frontend directly and
  answers CDN-token asks in Rust.
- The `SteamGameHandle` shape and the router's file name and location.
- Plan and wave breakdown inside each sub-phase.
- How SC1–SC4 are worded in the inserted 90.1/90.2 roadmap entries, within D-01/D-02.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Milestone scope and requirements
- `.planning/ROADMAP.md` § "Phase 90", "Phase 90.1", "Phase 90.2" (amended per D-02)
- `.planning/REQUIREMENTS-v0.11.md`: STM-02 (and STM-03..05 for the bridge boundary)
- `.planning/research/v0.11/SUMMARY.md`: item 90 ("`games.ts` surface … `ShellJobHost` in-process; Steam shims deleted") and ruling 4 (bridge last)
- `.planning/research/v0.11/PITFALLS.md`: the stale-snapshot write-back list and the concurrency-model requirement

### Ownership and prior contracts
- `.planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md`: the 90 rows (persisted mirrors, in-memory `steam-session-state:signIn`, `steam-user`, `steam-anonymous-client`, `steam-token-store`, `steamcm-config-gate`, `steam-install-runtime`, `steam-install-runtime:shared-redist-lock` at 95), risks R2 and R4; amend per D-07
- `.planning/phases/89-steam-library-state/89-CONTEXT.md`: D-01/D-02 (mirror and shims re-scheduled by D-07), D-10/D-11 (the write API the services call), D-14/D-15 (amended by D-13)
- `.planning/phases/88-launch-pipeline/88-CONTEXT.md`: D-01 (managers stay TS and call Rust), D-03 (bridge reaches Rust through shims), D-04 (single-flight), D-11 (golden shape), D-17 (the signed 88 build this gate installs over)
- `.planning/phases/87-engine-wine-and-tools/87-CONTEXT.md`: D-03/D-24 (bridge shims and the sync pure twin), D-06 (no flag)
- `.planning/phases/86-pure-leaf-services/86-CONTEXT.md`: shim/resolver pattern and schedule test (D-05, D-06), TS golden harness (D-11)
- `.planning/phases/85-store-host-config-and-versioned-migrations/85-CONTEXT.md`: StoreHost, mirror deletion schedule, no new Keychain prompt (SC3)
- `.planning/phases/83-native-seam-gamelib-core-and-process-shutdown-contract/83-CONTEXT.md`: router, no-fallback, schema authority
- `.planning/research/STEAM-STACK.md`: the Rust CM stack, Web-API sign-in and the Mac Steam path (read for sign-in, depot or launch plumbing)
- Phase 79 / 80 / 81 records under `.planning/milestones/v0.10-phases/`: the CM client, the install/uninstall/update state machines, and restart-on-Play (81)

### Patterns to copy
- `src/backend/__tests__/storeMirrorSchedule.test.ts`, `engineWineShimSchedule.test.ts`, `*PortComplete.test.ts`: schedule rows and delete gates
- `src-tauri/crates/README.md`: per-domain crate recipe, §7 verification and deletion, §8 CI
- `CLAUDE.md` Conventions table + `Skill("gamelib-conventions")`; `Skill("spike-findings-gamelib")` for Mac Steam integration, depot pipeline and Web-API sign-in

</canonical_refs>

<code_context>
## Existing Code Insights

### TS that is deleted (under `src/backend/storeManagers/steam/`)
- 90: `user*.ts` (`userSignIn`, `userSignInState`, `userRedeem`, `userTypes`, `user`), `authTrigger`, `tokenStore`, `rustSession`, `logonVerdict`, `anonymousClient`, `clientSetup`, `cm/`
- 90.1: `depot/` (2.4k lines), `depotRust/` (2.1k: `jobRegistry`, `progressBridge`, `updateEstimate`, …), `gameInstall`, `gameInstallDepot`, `installFormIpc`, `installLocation`, `steamInstallRuntime`, `steamInstallApp`, `depot*.ts`, `acfInstalldir`/`acfInstalledDepots`, `queueHeadRevalidation`, `update*.ts` except `updateBridge`, `autoUpdateAttempts`, `gameUninstall`, `nativeDelete`, `safeSteamRemove`, `removeAllCopies`, `cancelDelete`, `validateNative`, `optInDlc`, `setupDownloads`
- 90.2: `games.ts` (753), `gameLaunch` (923), `gameLaunchOverlay` (433), `launchDispatch`, `steamLaunchWatch` (462), `steamLaunchRuntime`, `steamLaunchedDeps`, `stopSteamLaunchedGame`, `steamProcesses`, `steamClientProcess`, `gameProtocolUrl`, `runningFromFolder`, `directLaunch/` (1.1k), `gameEligibility`, `bridgeRouteVerdict` (D-05), `macSteamAdoption` (496), `macSteamClient`, `adoptionStatus`, `adoptionWatch`, `playAdoption`, `gameMetadata`, `metadataCapture`, `state.ts` remnants
- The planner assigns stragglers (`gameMaintenance`, `moveNative` stub, `titleSettings`, `gameConstants`, …) by their last caller.

### Rust already in place
- `gamelib-steamcm` (+cli): CM session, sign-in, Refresh, enrichment, depot keys, redeem. Today these are reached through `rustInvoke` from TS.
- `gamelib-depot` plus `src-tauri/src/depot_dispatch.rs` `ShellJobHost` (streams progress to Node as `send` frames and asks Node for CDN tokens). This is the round trip SC3 removes.
- `gamelib-steampoll` (polls, restart hold, `adoption.rs`) and the 89 `gamelib-steamlib` actor
- `gamelib-steamfiles` (ACF/VDF), `gamelib-store`, `gamelib-safety`, `gamelib-proc`

### Bridge coupling (D-04)
- About 15 bridge modules import `SteamGame` (24 type-only and 4 value imports): `gameBridgeLaunch`, `gameBridgeLaunchGate`, `gameBridgeWineLaunch`, `gameInstallBridge`, `verifyBridge`, `updateBridge`, `bridgeInstallState`, `bridgeWaitNotice`, `gameEngineDialogs`, `noticeSeq`, …
- `games.ts` routes to the bridge: `updateBridgeGame` (opt-in DLC and update), `bridgeBottle.findBridgeInstallBottle`, `stopPerGameBridgeBottle`, `gameSession.bridgeLaunchBottles` in stop
- `storeManagers/index.ts` `steam:` entry and `ManagerDeps` (`steamSession`, `steamUser`, `steamInstallRuntime`, `steamLaunchRuntime`, `steamProcesses`, `steamBottle`) are wired to the router and shims

### Integration points
- Renderer Steam channels: native per D-06, or through the router for the five routed ops
- Download manager (TS until 93) calls the router for Steam installs and updates
- `sidecar/bootstrap.ts` boot steps `steam-user`, `steam-anonymous-client`, `steam-token-store`, `steam-install-runtime` and `host-services` (the configure gate) shrink or go

</code_context>

<specifics>
## Specific Ideas

- Gate titles: a small native depot install large enough to Refresh mid-download, a game with a
  pending update, and a Mac Steam-managed title. The operator picks the exact titles.
- The crash item uses `kill -9` on the GameLib app process mid-install, not on Steam.
- Redeem keys for the gate: one already-owned key and one syntactically invalid key.

</specifics>

<deferred>
## Deferred Ideas

- Redeem success live: never spends a key. Goldens only (D-11).
- Bridge branches of the router → 95/96/97 (D-04). Bridge-used mirror rows → 95–97 (D-07).
- The shared-redist lock and install → 95 (D-09).
- A quirk the port copies whose fix is large, risky, or needs a human or live check → an
  individual todo (D-18, amended 2026-12-06); every other quirk is fixed in its own commit after
  its golden lands.

### Reviewed Todos (not folded)
`todo.match-phase 90` matched 20 pending todos, all on generic keywords. None is a Phase 90 port.
The closest were reviewed and left: `2026-11-20-implement-steam-move-install.md` (Phase 101),
`2026-11-22-play-here-on-the-other-device-prompt.md` (a new capability), and
`2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md` (88's; Steam launches go through
`steam://`). The rest were x86 flat API parity, the winebus PowerA wedge, the gamelib-log
Windows golden, the ITAD tie-break, recent games with an empty appName, the Rust wiki title, the
umu cached-null refetch, packaged-app blank render, GOG Windows elevation, the GOG offline library
cache, PCGW cargoquery, the runtime-cache allow-list, the bottle port quirks, unsigned Windows
releases, the protonfixes import tool and the dead imagecache branch.

</deferred>

<plan_review_decisions>

## Plan-review decisions (2026-12-02, user-approved)

- **D-23 (SC3, planner P-01):** the named TS files are deleted by name (D-08). TS that 90.1, 90.2 or Phases 94-97 still call reaches Rust through a scheduled shim layer in `src/backend/storeManagers/steam/session/`, one schedule row per survivor, `deletedBy` set to its last caller's phase (90.1 to 98).
- **D-24 (SC1, planner P-02):** Refresh runs entirely in Rust as one rustInvoke op (`steamsvc_refresh`), reached through the `refreshLibrary` manager shim scheduled for deletion in Phase 98, plus a trigger-arming op awaited before the cross-store fan-out. The other stores' managers stay TS until 91-94, so a Steam-only native renderer channel is not used (D-15).

</plan_review_decisions>

<execution_amendments_90_1>

## 90.1 execution amendments (dated 2026-12-04)

Recorded at Phase 90.1's close (90.1-28) so 90.2's planner reads them here. The locked decisions above are not edited;
where 90.1 executed something a decision does not literally say, it is recorded below as an exception with its
reason. Rulings 1 and 2 are plan-time rulings the user approved; the rest are deviations the planner or an executor
surfaced. The same list is the decisions table in `src-tauri/crates/README.md` section 15.

### Ruling 1 (user-approved): the interim route shells

- `install()`'s routing (bridge, bottle or native; the bridge prescreen and notice; the native-install setting) and
  the Mac Steam adoption tail were lifted unchanged into `installRouteShell.ts`; `uninstall()`'s routing and its
  adoption-dependent native branch (the unadopted direct removal that reads the pending-adoption record) into
  `uninstallRouteShell.ts`. Both are new scheduled files with `deletedBy: 90.2`, not a renamed `games.ts` (D-08). The
  native terminals they call are Rust through shims.
- **Exception to D-22:** 90.1's last plan leaves TS for modules it ported, namely these two route shells, scheduled
  past it to 90.2. D-22's own exception names only the D-04 router and the D-07 rows; this is a third, user-ruled one.
- **Exception to D-04:** until 90.2 deletes `games.ts`, the install and uninstall branch between bridge, bottle and
  native is still made in TS (the route shells) and carries orchestration (the adoption tail), not only the router's
  bare branch. The D-04 router that replaces `games.ts` is still 90.2's.
- **Exception to D-05:** the route verdict for install and uninstall stays TS in the route shells through 90.1; Rust
  takes it in 90.2 as D-05 says. Nothing in 90.1 makes Rust call TS.
- The bridge half of uninstall moved unchanged into `uninstallBridge.ts` (`deletedBy: 95`), the bottle half and the
  shared failure notice into `uninstallBottle.ts` (`deletedBy: 96`), and the native depot install in flight into
  `installFlight.ts` (`deletedBy: 95`, the bridge install's depot leg is its last caller).
- The ROADMAP Phase 90.1 SC4 says this, and the Phase 90.2 SC4 sentence names the two route shells among what 90.2
  deletes.

### Ruling 2 (user-approved): the update-prompt split

- Rust decides the pre-launch update prompt (`steaminstall_update_prompt_plan`: abort notice, launch, or ask with the
  target build) from the queue facts the TS caller passes in (in flight, queued update, queue running), and records
  the answer (`steaminstall_update_prompt_answer`, the ack written only for "don't ask again"). The dialog and the
  queue add stay TS. Rust never calls the download queue (D-04).
- The TS half is `launchUpdateGate.ts`, not inline in `gameLaunch.ts`: `gameLaunch.ts` sits at the steam/ 1,000-line
  ceiling (it would have gone to 1,041 lines). Its one caller is `gameLaunch.ts`, so it is deleted with it in 90.2.
- `steam_update_prompt_ack`'s TS mirror was deleted in 90.1, not 90.2 (D-07): its only readers went with the prompt.

### The deletion list as executed

Deleted by name with their sidecar registrations (pinned by `steamInstallPortComplete.test.ts`, measured from the
phase's deletion commits):

- `depot/` (`appinfoOrder`, `betaBranch`, `contentServers`, `index`, `outcome`, `plan`, `planModel`, `select`,
  `sharedRedist`) and `depotRust/` (`errorMap`, `install`, `jobBuilder`, `jobRegistry`, `progress`,
  `progressBridge`, `retire`, `rustDepot`, `secondary`, `types`, `updateEstimate`, `verify`).
- The flows: `gameInstall`, `gameInstallDepot`, `gameUninstall`, `removeAllCopies`, `nativeDelete`, `updateNative`,
  `library/resume`, `clientReadyReply`.
- The named files: `installLocation`, `optInDlc`, `steamInstallApp`, `acfInstalldir`, `acfInstalledDepots`,
  `queueHeadRevalidation`, `depotErrors`, `depotDecodeErrors`, `depotPaths`, `updateDetection`, `updateInfo`,
  `updateLaunchPrompt`, `updatePromptAck`, `cancelDelete`, `validateNative`, `library/resumeBreadcrumbs`.
- `sidecar/depotHostRegistration.ts` (the Node half of the depot callback round trip), the three callback channels,
  the four `depot_*` job rustInvoke channels, and the shell's `ShellJobHost` with its four `rpc_depot_*` handlers.

### The stragglers, scheduled by last caller (D-07)

| File | `deletedBy` | Why it outlives 90.1 |
| --- | --- | --- |
| `installRouteShell.ts`, `uninstallRouteShell.ts` | 90.2 | ruling 1 |
| `launchUpdateGate.ts` | 90.2 | ruling 2, `gameLaunch.ts`'s one-caller helper |
| `installFormIpc.ts` | 90.2 | reads the bottle route verdict (D-05) |
| `installFlight.ts`, `uninstallBridge.ts` | 95 | the bridge install and the bridge uninstall |
| `uninstallBottle.ts` | 96 | the bottle uninstall and `removeAllSteamInstallCopies` (below) |
| `setupDownloads.ts` | 96 | `provisionBottle.ts` (90 P-07) |
| `safeSteamRemove.ts` | 96 | `library/acfState.ts`, `bridgeBottleLifecycle.ts` |
| `autoUpdateAttempts.ts` | 98 | a sync per-boot map `library/index.ts` reads; no Steam service logic |
| `steamInstallRuntime.ts` | its highest field user | shrunk to the shared-redist locks, the auto-update marker, the notice seq and the adoption push state |

The 23 `steaminstall*` shims and their reply narrowers are rows in `steamServicesShimSchedule.test.ts`, each at the
phase of its last caller (90.2 to 101).

### Surfaced deviations

- **`CmPort` not extended.** `gamelib-steamsvc`'s `CmPort` was left as it was; `gamelib-steaminstall` owns a narrow
  `InstallCm` port (leases through the services' session policy, reads through `gamelib_steamcm::asyncapi`), so the
  four existing `CmPort` impls are untouched.
- **The verdict-coupled reads and `steamRemoveAllCopies` kept TS (D-06 exception).** `listSteamLibraryTargets`,
  `getSteamInstallAppTargets` and `getSteamDeleteRoute` read the bottle verdict that 90.2 ports (D-05), so they stay
  sidecar-registered until 90.2. `steamRemoveAllCopies` stays TS, relocated unchanged into `uninstallBottle.ts` (96),
  because its sweep removes the per-game bridge bottle. Only `getSteamUpdateInfo` and `getSteamOptInDlc` became
  native channels in 90.1.
- **The D-09 lock kept TS around one call.** The 228980 download is a Rust op (`steaminstall_shared_redist`) reached
  through a shim, and `bridge/sharedRedistLocks.ts` moved unchanged; the TS `withSharedRedistLock` (keyed on the
  resolved cache dir) still wraps that one Rust call until 95. The crate takes no cross-call lock (todo filed).
- **The sync installdir twin.** `sanitizeInstalldir`, `fallbackInstalldirFor` and `UnsafeInstalldirError` are sync,
  pure and throwing, and `bridge/launchTarget.ts` (95) and `steamLaunchedDeps.ts` (90.2) call them synchronously, so
  they stay a TS twin in `installdirShape.ts` (the 87 D-24 precedent), parity-tested against every `install_location`
  sanitize and fallback golden.
- **The `isNative` second copy.** `getSteamOptInDlc`'s registered copy needs `isNative` (bottle eligibility, still
  TS); the shell computes it from the steamlib metadata entry with the TS rule until 90.2 ports the verdict (todo
  filed).
- **The helper allowlist widened by exact argv.** Beside the guarded bundled helper, the shell's helper port admits
  only exact fixed probe argvs: `/bin/ps` (empty environment), the two `pgrep` probes, `tasklist`, the PowerShell
  free-space read and `df -P -k <one absolute dir>`.
- **The cancellable-op registry.** `ops.rs` tracks the long non-install ops (validate, helper requests, bridge depot
  jobs, verify, select files, prescreen, estimate, shared redist), so `steaminstall_cancel`, sidecar EOF and exit
  reach every one, not only the install run (D-19).
- **Deferred sweep items** (90.1-26, 90.1-27, in `deferred-items.md`): the four steamlib rustInvoke channels whose
  shims left in 90.1-26 (`steamlib_resume`, `steamlib_update_needs_pics`, `steamlib_update_observe`,
  `steamlib_update_set_estimate`), `steamsvcEnsureClientReady` with no caller, `getClient` re-scheduled to 97, and the
  dead `no-depot-parent-back-edge` dependency-cruiser rule. 90.2 or 97 picks them up.

### Untouched by 90.1

D-10 and D-11 (sign-in and redeem) are 90's; D-13 and D-16 (the merged 89 items, the launch single-flight) and the
D-12 live gate are 90.2's; D-24 (Refresh) is 90's shim. 90.1 closed on goldens and the full local gate with no signed
build, no live gate and no `90.1-HUMAN-UAT.md` (D-03, D-21). The `gamelib-steaminstall` crate doc maps 90.2 gate items
1 to 4 to its golden families and case ids; items 5 and 6 are 90's (`gamelib-steamsvc`).

</execution_amendments_90_1>

<plan_time_rulings_90_2>

## 90.2 plan-time rulings (dated 2026-12-04)

Approved by the user at `/gsd-plan-phase 90.2`, after `90.2-RESEARCH.md` surfaced them (its findings H1, H3, H4, H5,
H7). Numbering continues from the 90.1 rulings. The locked decisions above are not edited; each ruling below says
which decision it qualifies.

### Ruling 3 (user-approved): the scan-coverage input is twinned in Rust (D-05)

`isScanVerdictNowCovered` (`bridge/shimCoverage.ts`) is the one route-verdict input only TS could compute: it reads
the shim export tables, which had no Rust copy. Rust gets a generated twin of those tables from the same
`meta/gen_vtables` generator, held by a parity test against the TS tables. The whole route verdict, including the
scan-miss row and `clearStaleBridgeVerdict`, is Rust, and TS does not pass `scanCovered` in. D-05 holds literally.

### Ruling 4 (user-approved): the non-routed `Game` members become Rust shims, deleted in 98 (D-04)

`LibraryManager.getGame` stays TS until 98 and about 30 backend files call `getGame` generically, so the router must
still satisfy the cross-store `Game` interface. Its non-routed members (`isNative`, settings reads and the like)
become one-call Rust shims or D-07 mirror reads with `deletedBy: 98`. The router file stays branch-only for the
routed ops; these members carry no state or orchestration. This is an exception to D-04's "body is only that branch"
for the interface members outside the routed ops.

### Ruling 5 (user-approved): a steamlib `bridge_running` owner flag (D-17)

Restart-on-Play must refuse to quit Mac Steam while a bridged game runs, and that fact lives in the bridge TS tables
(96). The steamlib owner gains a `bridge_running` field, written by bridge TS through one set/clear shim pair
(`deletedBy: 96`) via the owner API, and read directly by Rust's restart check. No reverse Rust→TS call.

### Ruling 6 (user-approved): `directLaunch/` splits; the bridge arm moves to 97 (D-08)

Only the Mac-native arm of the direct-launch verdict and its v4 cache are ported in 90.2. The bridge arm
(`computeBridge` and its probes) moves unchanged into `bridge/directLaunchBridge.ts` (`deletedBy: 97`), and the
`steam_direct_launch_verdict` mirror row moves to 97 (D-07). `directLaunch/` itself is deleted in 90.2 as SC4 says.

### Ruling 7 (user-approved): Move is rescheduled to Phase 101 (D-07)

`moveNative.ts` and its rows are not ported in 90.2. They move to 101, which owns Move. `gameMaintenance.moveInstall`
stays a router member calling `moveNative.ts`, both `deletedBy: 101`.

### Ruling 8 (user-approved): the update prompt plan rides the Rust plan op (amends ruling 2)

The Rust launch-plan op returns the update-prompt plan for the native route. The TS dialog, with
`steaminstallUpdatePromptPlan`/`Answer`, survives only for the bridge launch branch, rescheduled to 96.

</plan_time_rulings_90_2>

<execution_amendments_90_2>

## 90.2 execution amendments (dated 2026-12-05)

Recorded at Phase 90.2's close (90.2-27) so the Phase 95 to 101 planners read them here. The locked decisions and the
plan-time rulings above are not edited; where 90.2 executed something they do not literally say, it is recorded
below with its reason. The same list is the decisions table in `src-tauri/crates/README.md` section 16. Each
reschedule names its dated row in `82-STATE-OWNERSHIP.md` (the "2026-12-04 (Phase 90.2 plan-time, D-07)" and
"2026-12-05 (Phase 90.2 execution, 90.2-19, D-07)" tables), and the schedule tests hold the values.

### The reschedules under D-07's per-last-caller rule (H2, H6, H7)

A row whose callers all died in 90.2 was deleted in 90.2-25; every other row took the phase of its last surviving
caller, and a row with a dying and a surviving caller took the survivor's phase (probe STM-02-p3c). Where the census
disagreed with RESEARCH's H7 proposal, the census won:

| Row (schedule test) | 90.2 plan said | Executed | Why | Ownership row |
| --- | --- | --- | --- | --- |
| `steamlibReconcile` (`steamLibShimSchedule`) | 98 (H7) | **101** | `installReconcile.ts`'s `refreshInstallState` is `moveNative.ts`'s reconcile collaborator (ruling 7); deleting it at 98 would strand Move | 2026-12-04 table |
| `launchFlightEnd` (`engineWineShimSchedule`) | 96 (H7) | **97** | the bridge launch branch (96) and the without-Steam bridge arm in `bridge/directLaunchBridge.ts` (97) both end the adopted flight; `launchBridgeRouteInFlight` is one end point for both, so 97 | 2026-12-04 table |
| `steaminstallValidate`, `parseExecReply` | not named | **101** | `gameMaintenance.ts`'s `repair`, behind the router's `repair` member until Phase 101 (H2) | 2026-12-04 table |
| `invokeSteamCm` (relocated) | not named | **98** | `gameRequirements.getSteamInstallSize` survives, read by the download queue (93) and a sidecar channel Phase 98 removes | 2026-12-04 table |
| `steaminstallHelperRequest`, `parseMoveAppOutcome`, `steaminstallLibraryTargets`, `parseLibraryTargets`, `readRunningAppId` (the Move rows) | 90.2 | **101** | ruling 7: `moveNative.ts`, reached through `gameMaintenance.moveInstall` | 2026-12-04 table |
| `steaminstallUpdatePromptPlan` / `Answer` and their narrowers | 90.2 | **96** | ruling 8: the bridge launch branch keeps the TS dialog (`bridge/bridgeLaunchUpdateGate.ts`) | 2026-12-04 table |
| `steaminstallPrescreen`, `parsePrescreenReply` | 90.2 | **95** | H7: lifted into `bridge/bridgeInstallPrescreen.ts`; that file was later deleted in 90.2-25 once Rust's `install_route` prescreened for the router, and the rows went with their callers | 2026-12-04 table |
| `registerSteamMacArchVerdictListener`, `steamlibMacArch` | 90.2 | **96** | H7: the i386 recovery re-enters install through the router, which can route to the bottle | 2026-12-04 table |
| `steamlibInstallClear` | 90.2 | **98** | ruling 4: the router's non-routed `forceUninstall` calls it | 2026-12-04 table |
| `startInstallPolling` / `isDelegatedInstallPolling` (split) | 90.2 | 90.2 / **98** | H7: the start died with the route shell (deleted 90.2-25); the polling read is the cross-store dispatcher's (98) | 2026-12-04 table |
| `steam_direct_launch_verdict` mirror | 90.2 | **97** | ruling 6: the bridge arm reads it | 2026-12-04 table |
| `steam-oneway-listeners` | 90.2 | 90.2 / **96** | `steamAdoptionState` deleted in 90.2-25 (the Rust cutover); `steamMacArchVerdict` lives to 96 | 2026-12-04 table |
| `installDepotDownload` (`installFlight.ts`) | 95 | **96** | 90.2-19 moved the bottled depot install into `bottleInstallRoute.ts` (96), which outlives the bridge install (95) | 2026-12-05 table |
| `steamlaunchRoute` (`steamLaunchShimSchedule`, `wiredIn`) | wiredIn 90.2-25 | wiredIn **95** | 90.2-25: its planned first caller `installFormIpc.ts` was deleted and its reads went native in 90.2-22. A `wiredIn` date, not a deletion cell, so it has no ownership row | none (schedule test only) |

H2 (more routed ops than D-04 names): each bridge or bottle branch the router calls is a `ROUTER_BRANCHES` row whose
`deletedBy` must equal its schedule row: `getBottleGameSettings` 96, `launchBridgeRouteInFlight` 97,
`bridgeDirectLaunchVerdict` 97, `stopBridgeSession` 96, `updateBridgeAnswer` 95, `installBottleOrBridge` 96. Repair
and Move are not bridge branches: the router calls `gameMaintenance.ts` (101). H6 (bridge state in "non-bridge"
files): 90.2-16 lifted it unchanged into `bridge/bridgeLaunchNotices.ts`, `bridge/bridgeLaunchRoute.ts`,
`bridge/drm/drmModeLaunch.ts`, `bridge/directLaunchBridge.ts`, `bridge/bridgeStopProbe.ts`, and git-moved
`bridge/bridgeLaunchUpdateGate.ts` and `bridge/overlay/launchOverlay.ts`, each scheduled with its bridge phase.

### Ruling 8's parity note

The native route never prompted for an update before launch: `launch--native-update-pending-no-prompt` seeds a stale
update with the plan channel scripted to ask, and the recording holds neither the plan call nor a dialog. The Rust
Play op therefore answers no update prompt for the native route (`play.rs`, D-18: nothing added). The bridge keeps
the TS dialog in `bridge/bridgeLaunchUpdateGate.ts` (96) with the prompt plan and answer shims (96).

### The TS sync mirror reads and their Rust parity test (Pitfall 6)

Sync `isNative`-style members did not become async: `router/memberReads.ts` serves `isNativeFromMirror` and
`isBottleEligibleFromMirror` (97) and `findSteamGameInfo`, `steamExtraInfo`, `isSteamGameAvailable` (98) from the
mirrors with the same rule as Rust's single `route::is_native` copy. `memberReads.test.ts` replays every recorded
`route` case with an `is-native` or `bottle-eligible` step (nine) against the mirror read, and the answers match.

### The stop split at the bridge point

Stop is Rust, TS, Rust: `steamlaunch_stop`'s before-bridge phase (the delegated-install cancel, the native install in
flight, the tracked run), then the TS `stopBridgeSession` (96: the bridge record and the live bottle or bridge launch
monitor; it answers whether it handled the stop), then the after-bridge phase (the process scan, the stamped kill and
the watch cancel). The router's `stop` is the one member allowed two Rust calls. `cancelDelegatedInstall` was dropped:
the before-bridge phase sends `steampoll_install_cancel_delegated` itself.

### The update leg's Rust port

`update_route.rs` (90.2-18) recorded the update leg from the TS (`update_route`, 19 cases, floor 10) and ported it:
the native update and the route are Rust; a bridge answer carries `unattended` and the opt-in DLC ids to the TS
`updateBridgeGame` (95). The router clears the auto-update attempt marker on a user update and notes an unattended
attempt before a bridge run; that marker stays TS (`autoUpdateAttempts.ts`, 98).

### Executor deviations, with their reasons

- **Ports frozen, narrow traits and per-boot hosts** (90.2-05, 09, 10, 11, 12, 13, 17). `ports.rs` gained five ports
  beyond the plan (`PollOps`, `EngineOps`, `AuthTrigger`, `SteamWindow`, `NetworkState`) because the goldens record
  those channels, then froze; later modules declared narrow traits and take per-boot hosts. 90.2-20 builds all eight
  once in `ctx::production` and a shell test proves each share.
- **`gamelib-steamsvc` became a path dependency** (90.2-05) for `steamsvc_note_auth_trigger`, the one services call
  the launch path makes.
- **`StoreEnrich` dispatches on its own thread with a timeout** (90.2-05), not through `asyncapi::call_blocking`: the
  steamcm facade refuses inside a runtime and the store read needs steamcm's crate-private HTTP client.
- **Helper spawns hide their window** (90.2-05, Rule 2): PowerShell, `taskkill` and `reg` would flash a console on
  Windows; the detached `open -g` helper is bounded at 30 s and holds a registrant while it runs.
- **Stamped-kill symmetry on Windows** (90.2-06): the caller sends the polite `taskkill` first and the kill waits the
  grace before TerminateProcess. `stamped_kill_terminates_on_windows` has never run (CI windows leg, 90.2-28).
- **`syncBridgeRunning` serialises its set/clear pushes** per session (90.2-07, T-90.2-16), so a launch that fails at
  once cannot land reversed and refuse Restart Steam for the boot.
- **The in-flight enrich map is keyed by the appId string** (90.2-09), to keep quirk 14.
- **The process scan returns stamped pids and joins the win32 folder with `/`** (90.2-11), for the stamped kill and a
  host-independent replay; a pid with no readable stamp is dropped. 90.2-10 gave the scan an optional bound (`ps`,
  `lsof` and the CIM listing), because the watch records a 5000 ms `ps` timeout where Stop records 2000 ms.
- **The direct launch spawns through the funnel's game spawner** (90.2-12), not `ProcSpawn::spawn_game`: the frozen
  port cannot register the run in the tracked table or report `killedByUs`.
- **Restart Steam now, the 1026 edge and Open Steam reopen Steam through the opener** (90.2-13); only the macOS
  `steam://exit` and the Play gate's `steam://rungameid` are `open -g` Helper spawns, as recorded. Registrants cover
  each adoption op's own work, never the steampoll watch's lifetime.
- **Census over named phase** (90.2-14): the four moves in the table above that differ from the plan.
- **`isOffline` moved as `isSteamGameOffline`** (90.2-16), so the schedule's exact `usedBy` check does not match
  unrelated frontend files.
- **`LaunchFlights::owned_key`** (90.2-17), one read-only accessor in `gamelib-launch`, so an adopted flight id is
  checked against its app. A failed adopt settles the flight rejected.
- **`routeAnswer` is a thunk and the bottled depot install passes no `afterRun`** (90.2-19): the shell's `afterRun`
  was the adoption tail, which returns at once without a hand-off, and `steaminstall_install` never answers a
  hand-off for a `pollerSource` install.
- **Ops run on a per-sidecar-session Shutdown** (90.2-20, T-90.2-45), so EOF cancels in-flight ops without
  cancelling the app; `steamlaunch_play` and the one-shot are unbounded and `route` / `direct_launch_verdict` take
  the long ceiling; `flightId` is a 32-hex string.
- **The steampoll adoption event cut over in 90.2-25, not 90.2-20**, together with retiring the TS listener (doing
  either alone would answer every adoption twice or never).
- **Floors lowered by deletions, never raised by additions** (90.2-22, 25): `ipcSchemaCoverage` 140 -> 125,
  `flowRegistrationCensus` 151 -> 140, and the port-complete and store-census floors 90.2-25 lists.
- **The router's monitor check lives in the bridge helper** (90.2-24), before every handed route, because Rust's
  `NoLiveBottleMonitors` never sees the sidecar's monitors.
- **`adoption::boot_migrate` runs in Rust boot** (90.2-25, Rule 2): deleting `adoptionWatch.ts` removed the TS
  `steam-adoption-resume` step.
- **Coverage moved, not lost** (90.2-25): `games.test.ts` (about 17.5k lines), `updateDispatch.test.ts` and
  `macArchKnownFixRouting.test.ts` went with their sources; what they drove is held by the `gamelib-steamlaunch` and
  `gamelib-steaminstall` goldens.
- **Four steamlib channels and the steamsvc ensure-ready shim retired** (90.2-26), the 90.1 deferred sweep; the
  crate ops stay for their in-process callers. `getClient` stays 97.
- **`launch_flight_begin` / `launch_flight_wait` not retired** (90.2-27): their last TS caller died in 90.2-25, but
  an IPC contract change in the close-out plan would land untested code right before 90.2-28's signed build. Filed as
  `todos/pending/2026-12-05-retire-the-launch-flight-begin-and-wait-rustinvoke-channels.md` (a quick task after 90.2,
  or with `launch_flight_end` in 97).
- **The close-out gate's two fixes** (90.2-27, Rule 1): `RUSTDOCFLAGS='-D warnings' cargo doc -p
  gamelib-steamlaunch` failed on two links (`enrich.rs`, `watch.rs`), fixed in `db2565916`. The full gate then ran at
  `db2565916`. The shell's `logout_steam_starts_the_sign_out_and_clears_the_stored_account` failed once under load:
  sign-out deletes `isLoggedIn` before `userData`, and the test waited on the first key only. That race dates from
  Phase 90. `42dbb937a` makes the test wait on both keys. `gamelib-depot`'s `delta_cancel_before_commit_keeps_old`
  timed out under the same load and passes alone; 90.2 never touched that crate, so it is filed as a todo, not fixed.

### D-18: what the port kept and where it diverged

The 54 quirks the golden SUMMARYs listed (90.2-01: 11, 90.2-02: 11, 90.2-03: 13, 90.2-04: 19) are kept and filed,
one todo each, in `todos/pending/2026-12-05-steam-*.md`; none was fixed in this phase. 90.2-10 found one more TS
observation (the win32 Searching phase's failed-scan count was reset by the success that ends Searching, so it was
dead); the Rust does not count there and the behaviour is the same, so there is nothing to file. The divergences the
port made, none of them in a golden unless noted:

- An appId in a launch URL must parse as a u32 (90.2-17, T-90.2-38); an all-digit id past u32 answers false.
- Opt-in DLC ids are ASCII digits fitting a u32, deduplicated in order (90.2-18); a digit id past u32 is dropped and a
  non-list setting answers the generic error, where the TS kept and threw. Filed as a todo to record both.
- The direct-launch cache answers only the verdict's own members, and a non-numeric appId skips the PICS read
  (90.2-12; the TS would have asked for `NaN`).
- `getSteamDeleteRoute` reads the install root through Rust `resolve_install_root` and the library entry from the
  owner (90.2-22); the decision order and the replies are unchanged.
- `steaminstall_cancel` also cancels the app's tracked bridge depot ops, which the TS in-flight check did not look
  at, and a shutdown during the stop grace skips the force step (the game is the user's) (90.2-11).
- A rejected Play reaches the renderer as `{ status: 'error' }`, like every other runner's failed launch, not as a
  rejected invoke (90.2-24).
- The TS bottle-readiness check's self-heal of the stored provisioned flag is not ported; that flag stays with the
  bottle TS (90.2-15).
- Restart-on-Play fails closed on the `bridge_running` read: an owner error refuses too (90.2-13, ruling 5).

</execution_amendments_90_2>

---

*Phase: 90-steam-services-and-typescript-depot-path*
*Context gathered: 2026-11-24*
