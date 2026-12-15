# Phase 97: Steam bridge DRM mode, overlay and known fixes - Context

**Gathered:** 2026-12-13
**Status:** Ready for planning

<domain>
## Phase Boundary

The last bridge TypeScript ports to Rust (STM-05). DRM mode, the in-game overlay and per-game fixes for
bridged games run in Rust, and every remaining bridge TypeScript file and its sidecar registration is
deleted. Concretely:

- **Launch prep layer (about 4k TS lines):** the bridge arm of the verdict (`bridge/bridgeVerdict.ts`,
  `directLaunchVerdictCore.ts`), the launch route and update gate (`bridgeLaunchRoute.ts`,
  `bridgeLaunchUpdateGate.ts`, `bridgeRoute.ts`), notices (`bridgeLaunchNotices.ts`), direct launch
  (`directLaunchBridge.ts`, `bridgeDirectLaunchOutcome.ts`), session reactions
  (`bridgeSessionReactions.ts`), the launch heads (`gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`,
  `gameBridgeLaunchGate.ts`, `bridgeLaunchOp.ts`), and the D-06 (96) TS residue that prepares the Rust
  launch op's inputs (final settings, command parts, cfg fix lines).
- **DRM mode (about 5.6k TS lines, `bridge/drm/`):** the Phase 56 steamclient-layer mode for SteamStub
  titles: the genuine Valve client fetch (`valveClient.ts`), the `lsteamclient` component
  (`steamclientLayerInstall.ts`, `steamclientLayerMode.ts`), the patched CrossOver runner clone
  (`runnerClone.ts`, `runnerCrossover.ts`, `runnerEntitlements.ts`, `runnerVerify.ts`, `ntdllPatch.ts`,
  `ntdllPatchTable.ts`), bottle staging and restore (`stageDrmBottle.ts`, `drmRestore.ts`,
  `drmRegistry.ts`, `drmLaunchSetup.ts`, `drmModeLaunch.ts`), and the trace grammar (`drmTrace.ts`).
- **Overlay (about 2k TS lines, `bridge/overlay/`):** the Phase 60 Shift+Tab overlay: the overlay-only
  CrossOver clone (`overlayRunnerClone.ts`), the launch and attach watch, the policy, the notice and the
  wine log.
- **Known fixes:** the fix data and the registry and env steps are already Rust (`gamelib-knownfix`,
  `apply_bridge_registry_fixes`, the overlay env). What is left is the TS that calls them on the bridge
  path.
- **Deletion:** every row dated `deletedBy: 97` in the schedule tests, the TS files above, the
  `bridgeRuntime.ts` signer/runner builder (96's correction to D-02), the oracle rigs kept until 97
  (`BottledFacts`, `harness.ts` and others, per D-964-03), and their sidecar registrations and
  rustInvoke channels.

Success criteria (ROADMAP):
1. Grim Dawn, Raft and Ranch Simulator launch and stay bridge-verified.
2. The Shift+Tab Steam overlay opens in a bridged game.
3. A DRM-mode launch works with the same lsteamclient game-process trace as before.
4. Bridge known fixes apply per game, and all remaining bridge TypeScript and its registrations are
   deleted in this phase.

Out of scope:
- The install and maintenance drivers (`bridgeInstallDriver.ts`, `bridgeMaintenanceDriver.ts`,
  `installFlight.ts`, `bottleInstallRoute.ts`): dated 98 by 96.4 (D-964-01), and they stay 98 (D-03).
- Phase 98: the shell cutover. Phase 99: sidecar deletion. Phase 101: the running poll.
- CEG coverage in DRM mode, and with it the retirement of bottled Steam (96 D-04).

</domain>

<decisions>
## Implementation Decisions

### Split and order
- **D-01 (measure, then split):** As in 96 D-01, the first planner pass sizes the phase. If it comes to
  more than about 15 plans, the planner proposes a 97 family (97, 97.1, ...) that runs in strict
  sequence and shares this CONTEXT.md, and the operator approves the split before execution. Retired
  rows carry the sub-phase that deletes them as their `deletedBy` value once its ROADMAP heading exists
  (the 91.1 and 96 precedent).
- **D-02 (launch prep layer first):** The verdict, route, notices and launch heads, which assemble the
  Rust launch op's inputs (96 D-06), port first. DRM mode and then the overlay follow, and plug into a
  Rust launch head rather than a TS residue. The cutover, final deletion and live gate come last. The
  planner may reorder inside a sub-phase if the importer graph forces it, and says why.
- **D-03 (keep the 96.4 dating):** 97 deletes every row dated 97. The drivers stay 98 (the router). A
  row whose last caller turns out to be 98 is re-dated by last caller, with a raw importer pass and a row
  census before each deletion plan (the 90.2-14 and 96.3-18 rule).

### Live gate
- **D-04 (all three DRM titles live):** At the gate, Grim Dawn (219990), Raft (648800) and Ranch
  Simulator (1119730) are each relaunched live on the final tree, with fresh evidence under the strict
  criterion (DRM mode: the `[bridge-drm]` anchor plus a `role=game` lsteamclient trace, D-56-15/16). All
  three are installed in their `GameLibSteamBridge-<appid>` bottles on this Mac (checked 2026-12-13).
  Success criterion 1 is met as written, not negotiated down.
- **D-05 (overlay on both paths):** The Shift+Tab overlay is proven on one TCP-mode game (Avernum 6
  206060 or The Planet Crafter 1284190, through the Phase 60 CX_ENV clone) and one DRM-mode game
  (Grim Dawn, through the DRM runner).
- **D-06 (one gate at the end):** One operator live gate after the final sub-phase, on the final tree
  (95 D-04, 96 D-08). `pnpm bridge-census` runs first. The gate also relaunches the census-verified
  TCP-mode titles (Avernum 6, The Planet Crafter) so the launch-prep port cannot regress TCP mode. There
  is no early DRM smoke.

### DRM runner and Valve client
- **D-07 (one shared clone core):** The DRM runner clone and the overlay runner clone become one Rust
  module for clone, sign and verify, with two policies:
  - DRM: the ntdll allowlist (`CFBundleVersion` plus the clean ntdll sha256), the table-driven patch,
    and the strict 5-key entitlements.
  - Overlay: no patch, no allowlist, derived entitlements (every stock key plus the dyld one), any build.

  The installed CrossOver is only ever read, and both clones stay APFS clones under the app folder. The
  difference between the policies is stated in one place.
- **D-08 (unknown CrossOver fails closed):** A CrossOver build missing from the ntdll allowlist fails
  closed as `unsupported-crossover` and is never patched, with the existing notice. Adding a build stays
  a deliberate table update.
- **D-09 (fetch trust unchanged):** The Valve client keeps its trust model: the three-host allowlist,
  TLS, and the `steam_client_win64` manifest's own `sha2`. GameLib pins no hash (Phase 56, RESEARCH
  Pitfall 9). The `lsteamclient` component keeps the catalogue shipped in the signed app, and fails
  closed on `component-missing` or `component-verify`. Rust `reqwest` replaces the TS fetch. Downloads
  are bounded, and each holds a `gamelib_core::shutdown::global()` Registrant. Any spawn (codesign,
  unzip, cp) goes through `gamelib-proc` as `SpawnClass::Helper`.

### Folded todos and routing
- **D-10 (verdict and route quirks fixed in the port):** The three quirks the earlier ports filed are
  fixed here, and their cases re-recorded (the standing fix-as-you-go rule supersedes 90.2 D-18):
  - the bridge verdict's `installPath` is the game's own folder, not the bottle's `steamapps/common`;
  - a user-forced bridge over a CEG title drops the stale `knownBadReason: "drm-wrapped"` (or shows the
    notice; the researcher picks the one that matches what the player should see and says why);
  - with Windows forced, the nested bridge verdict is computed with the forced-Windows input, so it no
    longer reads `not-eligible` under an `eligible: true` answer.
- **D-11 (wine log path confined):** Rust builds the DRM and overlay wine-log paths itself, confined to
  the GameLib trace root, and opens them with `O_NOFOLLOW` (no `symlink_metadata`-then-`open` race). This
  closes F-96.2-10 / AR-96.2-02. The launch bottle is checked to be the game's own per-game bridge
  bottle.
- **D-12 (only DRM routes to bottled Steam):** `route.rs` stops returning `Route::Bottle` for
  `FailedThisSession` and `Win64NoShim`. Instead, the launch stays on the bridge and shows the failure:
  - `FailedThisSession` retries the bridge and shows the bridge's own failure notice;
  - `Win64NoShim` fails the launch with a notice that names the missing shim.

  `KnownBad` (CEG, `drm-wrapped`) still routes to the bottle, the one permanent exception, and
  `UserForcedBottle` is still honoured as the player's choice. Nothing goes to bottled Steam silently.
  This is a behaviour change, and the affected route goldens are re-recorded.
  — **Reversibility:** reversible — a route arm and its notices; no stored data or published contract
  depends on it (no users yet).

### Carried forward (locked in earlier phases; not re-asked)
- **The DRM boundary** (user ruling 2026-10-27, Phase 56): fetching Valve's genuine client and
  trampolining its exports in memory to `lsteamclient` are in bounds. Patching game exes, decrypting
  DRM, and a GameLib stand-in for Steam's private protocol are out. CEG (`STEAMSTART` servicing) stays
  unsolved and out of scope. The STEAMSTART capture-and-replay idea is not built by Claude.
- **The strict bridge-verified criterion:** HELLO plus a clean game Steam-init log. In DRM mode there is
  no shim HELLO; the evidence is the `[bridge-drm]` anchor plus a `role=game` lsteamclient trace
  (D-56-15/16), never a `role=helper` line. In-Game never counts.
- Rust never calls TS (95 D-03). Each step is record, then port, then delete, with goldens recorded from
  the real TS before each port (the 95 and 96 family rhythm).
- Only per-game `GameLibSteamBridge-<appid>` bottles exist. The shared bridge bottle is retired
  (`sharedBridgeBottleRetired.test.ts`).
- Writes into a bottle use a same-directory temp file and a rename inside a resolved real parent
  (`originals.rs` `write_file_atomically`, `parent_is_within_bottle`).
- Ops follow the `src-tauri/src/steambridge_dispatch.rs` pattern: each op holds a Registrant and refuses
  new work once shutdown starts. Exit work fits the one 5 s `ExitBudget::DEFAULT`.
- Quit drain for per-game bridge bottles is `wineserver -k` per bottle (D-964-07). That covers DRM-mode
  and overlay sessions too.
- Bottled Steam is a narrow fallback, and the goal is to eliminate it. Do not reroute known-bad titles
  to it (D-12 tightens this).
- Standing rules: fix quirks during the port, never copy them and file a todo; no back-compat or
  migration code (there are no users yet).

### Claude's Discretion
- The crate shape: extend `gamelib-steambridge` (it already has `session/`, `drm_stamp.rs`,
  `verdict.rs`, `bottled/`) or add `drm/` and `overlay/` modules or a new crate. The research default is
  the starting point.
- Whether `drmTrace.ts`'s grammar, which `meta/bridgeCensus.ts` bundles (D-51-15, zero imports), moves
  to Rust with the census re-pointed at the CLI (as in 95) or keeps a TS copy only for the census, and
  until which phase.
- The DRM restore and registry lifecycle (`drmRestore.ts`, `drmRegistry.ts`) and how they map to the
  Rust bottle lifecycle (`gamelib-engine` `bottles/`): research proposes.
- Overlay failure behaviour: today the overlay installer lets the launch continue without the overlay,
  while the DRM component does not (D-13 of 56). Keep both unless research finds a reason not to, and
  flag it if so.

### Folded Todos
- `2026-12-05-steam-bridge-verdict-install-path-is-the-bottle-common-folder.md`: the verdict's
  `installPath` is the bottle's `steamapps/common`. Fixed by D-10 when the bridge arm ports.
- `2026-12-05-steam-route-user-forced-bridge-over-ceg-keeps-drm-wrapped.md`: a stale `drm-wrapped`
  reason on a user-forced bridge. Fixed by D-10.
- `2026-12-05-steam-route-bottle-eligible-forced-windows-nests-not-eligible-bridge.md`: a contradictory
  nested verdict under forced Windows. Fixed by D-10.
- `2026-12-11-confine-the-bridge-wine-log-path-and-check-the-launch-bottle.md`: F-96.2-10. Fixed by
  D-11 once Rust builds the paths.
- `2026-12-11-steam-route-non-drm-reasons-still-route-to-bottled-steam.md`: non-DRM reasons route to
  bottled Steam. Fixed by D-12.

### Planning-time decisions (operator, 2026-12-13, after 97-RESEARCH.md)
- **D-13 (split approved):** D-01's measure came to about 26 to 33 plans. The family is 97 (Wave 0
  recorders, the four missing verdict writers, the D-10/D-12 route and direct-launch changes as
  documented deltas, known fixes, per-game env and settings, TCP engine selection, head notices, the
  connectivity check, a dark Rust launch head for the TCP, no-steam-api, withheld and without-Steam
  arms, and D-11), then 97.1 (the shared clone core and DRM mode), 97.2 (the overlay and session
  reactions) and 97.3 (the in-process `PlayTerminals::bridge_launch` cutover, deletion, final gates, the
  live gate). They run in strict sequence. Nothing before 97.3 is wired live, because overlay is
  default-on for every darwin TCP launch.
- **D-14 (update gate stays a TS pre-step, research option A):** The pre-launch update gate needs the
  TS download queue's facts and `addToQueue`, and Rust never calls TS. It stays a TS pre-step in the 98
  router, called only when `steamlaunch_launch_route` answers a bridge route and before
  `steamlaunch_play`. Re-date `gateBridgeLaunchOnUpdate`, `steaminstallUpdatePromptPlan/Answer` and their
  parsers to 93, the queue's phase. ROADMAP SC4 is amended to match, as D-964-02 did.
- **D-15 (DRM prefetch is its own Rust op):** A dedicated `steambridge_drm_prefetch` op replaces
  `runBridgeDrmPrefetch` for the 98 install and maintenance drivers. It does not fold into
  `steambridge_install`/`_update`, so the `install_flow`/`update_flow` goldens stay untouched. Each driver
  gets a three-line edit to call its shim, and the plan that lands the op carries those edits as tasks.
  `liveLaunchPhase` callers call `steambridgeSessionPhase` directly.
- **D-16 (D-10(b): drop the stale reason):** On the user-forced-bridge row, `knownBadReason` is dropped.
  The player chose explicitly, and `notice_required` is already false. The launch log still records "the
  user forced the bridge". `route--row4-ceg-user-forced-bridge-falls-to-row6` is re-recorded as a
  documented delta.
- Research's recommendations for its open questions 4 (follow D-12; keep `fallbackAvailable: true` for
  `bridge-launch-failed` and `win64-no-shim`, stated in one line in the plan), 6 (a per-app
  `RunnerRegistry` on the head context) and 7 (the census moves to Rust through a `drm_evidence` CLI op;
  `drmTrace.ts` is deleted in 97.3) are accepted as the defaults. A plan may deviate only with code
  evidence, and says so.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Phase scope and prior decisions
- `.planning/ROADMAP.md` § "Phase 97: Steam bridge DRM mode, overlay and known fixes": goal, STM-05, the
  success criteria.
- `.planning/REQUIREMENTS-v0.11.md`: STM-05.
- `.planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-CONTEXT.md`: D-01 (split
  precedent), D-03 (shared files as dated shims), D-06 (the 96/97 seam: launch inputs as data), D-07
  (game lifetime), D-08 (live gate shape), and the correction that `bridgeRuntime.ts` belongs to 97.
- `.planning/phases/96.4-bridge-launch-cutover-ts-deletion-and-live-gate/96.4-CONTEXT.md`: D-964-01
  (rows re-dated 97/98), D-964-03 (oracle rigs kept until 97), D-964-07 (`wineserver -k` quit drain).
- `.planning/phases/95-steam-bridge-install/95-CONTEXT.md`: D-03 (Rust never calls TS), D-04 (live gate
  shape), D-06 (rows follow their last caller).

### DRM mode and overlay history
- `.planning/milestones/v0.9-phases/56-bridge-steamclient-layer-drm-mode-for-steamstub-titles/`: the DRM
  mode's decisions (D-02 component, D-03 ntdll patch, D-04..D-06 Valve client, D-08..D-10 runner,
  D-13 component required, D-15/D-16 trace evidence, D-17 Ranch Simulator listing, D-18 the component
  installer) and its live gates.
- `.planning/milestones/v0.9-phases/60-steam-overlay-in-bridged-games-on-macos/`: the overlay clone
  (D-04, D-06, D-08) and its live verification.
- `.planning/milestones/v0.10-phases/76-engine-correct-bottle-for-drm-mode-launches-v0-9-audit-s9/76-RESEARCH.md`:
  the engine-correct bottle for DRM-mode launches.
- `.planning/research/STEAM-STACK.md`: the Steam stack decision record (launch plumbing).

### Schedules and gates (the deletion contract)
- `src/backend/__tests__/steamServicesShimSchedule.test.ts`
- `src/backend/__tests__/steamLaunchShimSchedule.test.ts`
- `src/backend/__tests__/steamLaunchPortComplete.test.ts`
- `src/backend/__tests__/steamLibShimSchedule.test.ts`
- `src/backend/__tests__/engineWineShimSchedule.test.ts`
- `src/backend/__tests__/launchPortComplete.test.ts`
- `src/backend/__tests__/sharedBridgeBottleRetired.test.ts`

These hold every row dated `deletedBy: 97` (about 118 rows across the six schedule files, counted
2026-12-13) and the DELETED and FORBIDDEN lists that must be final.

### Project skills
- `Skill("spike-findings-gamelib")`, especially `references/bridge-steam-drm.md` (the DRM boundary and
  routing), `references/steam-overlay-in-bottles.md` (CX_ENV injection, the 10-bit/Metal 4 shim fix),
  `references/bridge-engines-and-game-fixes.md` and `references/macos-steam-bridge.md`.
- `Skill("gamelib-conventions")`: the Rust shutdown contract (`gamelib-proc`, Registrant,
  `ExitBudget::DEFAULT`), fake-HOME isolation, the `<verify>` prettier rule, and UAT item shape.

</canonical_refs>

<code_context>
## Existing Code Insights

### TS to port (largest first)
- DRM (`src/backend/storeManagers/steam/bridge/drm/`): `drmLaunchSetup.ts` (757), `valveClient.ts`
  (751), `runnerClone.ts` (644), `steamclientLayerInstall.ts` (517), `drmTrace.ts` (437),
  `stageDrmBottle.ts` (401), `runnerCrossover.ts` (297), `drmRestore.ts` (268), `runnerVerify.ts`
  (258), `runnerEntitlements.ts` (219), `bottleProcesses.ts`, `drmRegistry.ts`, `drmScanExe.ts`,
  `drmModeLaunch.ts`, `steamclientLayerMode.ts`, `stageWineLog.ts`, `ntdllPatch.ts`,
  `ntdllPatchTable.ts`, `drmPaths.ts`, `stageDrmTypes.ts`, `boundedListing.ts`.
- Overlay (`bridge/overlay/`): `overlayRunnerClone.ts` (595), `launchOverlay.ts` (496),
  `overlayLaunch.ts` (344), `overlayAttachWatch.ts`, `overlayWineLog.ts`, `overlayNotice.ts`,
  `overlayPolicy.ts`, `overlayPaths.ts`.
- Launch prep: `gameBridgeLaunch.ts` (579), `bridgeLaunchNotices.ts` (527), `gameBridgeWineLaunch.ts`
  (492), `bridgeVerdict.ts` (444), `bridgeSessionReactions.ts` (331), `originalRestore.ts` (317),
  `directLaunchBridge.ts` (270), `directLaunchVerdictCore.ts` (255), `bridgeScan.ts` (209), and the
  smaller files in `bridge/` (`launchTarget.ts`, `bottleGameSettings.ts`, `bottleDllOverrides.ts`,
  `gameMakerRunner.ts`, `containedWrite.ts`, `allowlist.ts`, `livePhase.ts`, `bridgeRuntime.ts`, ...).
- Known-fix callers: `src/backend/knownFixLaunchReply.ts` and the bridge's calls to
  `applySteamBridgeKnownFixes`.
- Session shims dated 97: `src/backend/storeManagers/steam/session/bridgeShims.ts`, `sessionShim.ts`
  rows.

### Reusable Rust
- `gamelib-steambridge`: `session/` (launch, monitor, stop, cfg, effects, registry, runtime),
  `bottled/`, `drm_stamp.rs` (the DRM wrapper stamp, already ported from `shimDrmWrapper.ts` and
  `drmScanExe.ts`), `verdict.rs`, `originals.rs`, `place.rs`, `launch_exe.rs`, `helper/`.
- `gamelib-steamlaunch/src/route.rs`: the route answer (D-10, D-12 change it).
- `gamelib-knownfix`: `apply_bridge_registry_fixes`, `overlay/env.rs` (the overlay env), `registry.rs`.
- `gamelib-engine` `bottles/` and `launch/`; `gamelib-proc` (`SpawnClass::Helper`); `gamelib-wine`
  (`WineHost`); `gamelib-scan` (PE scans).
- The TS recorder harness in `src/backend/testUtils/steamBridgeOracle/` and the golden families with
  MANIFEST floors (record, port, delete).

### Integration points
- `src-tauri/src/steambridge_dispatch.rs`: op dispatch with a Registrant per op.
- The `steambridge_launch` op's input (96 D-06): final settings, command parts, cfg fix lines and the
  wine-log path. Once 97's Rust head builds them, the op's TS-facing input narrows or goes away.
- `meta/bridgeCensus.ts` (`pnpm bridge-census`): it bundles `drmTrace.ts`'s grammar today.

</code_context>

<specifics>
## Specific Ideas

- Gate titles: Grim Dawn 219990, Raft 648800, Ranch Simulator 1119730 (DRM mode), plus Avernum 6 206060
  and The Planet Crafter 1284190 (TCP mode, and one of them for the TCP-mode overlay).

</specifics>

<deferred>
## Deferred Ideas

- CEG coverage in DRM mode, and the retirement of bottled Steam once that exists (96 D-04).

### Reviewed Todos (not folded)
- `2026-12-12-planet-crafter-in-game-quit-intermittently-freezes-under-the-bridge.md`: an intermittent
  in-game quit freeze (gap 96.4-08-G1). Not folded. If it reproduces during 97's gate, note it, but it is
  not a 97 success criterion.
- `2026-10-29-winebus-iohid-wedges-on-powera-switch2-pad.md`: a DRM-mode wine session issue with one
  controller, not the port.
- `2026-10-25-x86-shim-modern-sdk-and-flat-api-parity-deferred.md`: parked on backlog Phase 999.2.
- `2026-12-13-bottled-play-hides-gamelib-at-waiting-for-steam.md`: bottled Steam, not the bridge.

</deferred>

---

*Phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes*
*Context gathered: 2026-12-13*
