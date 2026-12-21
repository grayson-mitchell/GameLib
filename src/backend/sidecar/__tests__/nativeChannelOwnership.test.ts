/**
 * One owner per renderer channel: the TypeScript half of the one-owner test (Phase 83 plan 05,
 * FND-03 criterion 1). The Rust half is the router-keys-equal-generated-sets test in
 * src-tauri/src/native_router.rs (plan 83-03).
 *
 * A channel is served by the Rust native router (listed in `nativeChannels.json`) or by the
 * sidecar (a zod entry plus a registration), never both and never neither:
 *
 *   1. no manifest channel is registered in non-test `src/backend` (the static scan the schema
 *      coverage gate uses, one copy in `testUtils/ipcRegistrationScan.ts`);
 *   2. no manifest channel is a `channelSchemas` or `collidingPushSchemas` key;
 *   3. every `RENDERER_CHANNELS` name (parsed from `src-tauri/src/ipc_contract.rs`, the list the
 *      Rust relay actually enforces) is a manifest channel or statically registered, except an
 *      exact ledger of channels served by routes the scan cannot see (ZERO_LITERAL_OWNER);
 *   4. a channel registered in more than one non-test file equals an exact ledger
 *      (MULTI_REGISTRATION).
 *
 * Both ledgers are EXACT, not ceilings: a new entry needs a reason here, and a stale entry fails.
 * No jest.mock: reads files only.
 */
import { mkdtempSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { nativeChannelNames } from 'backend/testUtils/ipcDomainParse'
import { scanRegistrations } from 'backend/testUtils/ipcRegistrationScan'
import {
  channelSchemas,
  collidingPushSchemas
} from 'common/types/ipc/channelSchemas'

const BACKEND_DIR = join(__dirname, '..', '..')
const REPO_ROOT = join(BACKEND_DIR, '..', '..')
const IPC_CONTRACT_RS = join(REPO_ROOT, 'src-tauri', 'src', 'ipc_contract.rs')
const GEN_IPC_CONTRACT_TS = join(REPO_ROOT, 'meta', 'genIpcContract.ts')

/**
 * Lowest renderer-channel count accepted (D-05). Equal to SNAPSHOT_CHANNELS_FLOOR in
 * meta/genIpcContract.ts (a test below pins the equality): measured 237 on 2026-11-20, minus 6.
 */
const RENDERER_CHANNELS_FLOOR = 231

/**
 * Lowest number of non-test src/backend source files the registration walk may read. Measured
 * 617 on 2026-11-20 (83-05), minus a margin of 50 for ordinary deletions.
 *
 * 567 -> 540 at Phase 87 plan 87-56c (2026-11-24): the plan deleted exactly 27 files this walk read (the 24 modules of
 * `src/backend/engine`, `services/engineServices.ts`, `enginewine/intraPhase.ts` and `testUtils/testEngineState.ts`),
 * leaving 561. The floor tracks the tree that plan shrank; it is not lowered to turn a run green.
 *
 * 540 -> 516 at Phase 90.1 plan 90.1-26 (2026-12-04): the plan's first two tasks deleted exactly 24 files this walk
 * read (`sidecar/depotHostRegistration.ts`, the 9 modules of `steam/depot`, the 12 of `steam/depotRust`, and
 * `steam/optInDlc.ts` and `steam/updateInfo.ts`), leaving 531. Its third task deleted 14 more by name (the 16 named
 * install, update and uninstall files less those two): 516 -> 502, leaving 517.
 *
 * 502 -> 484 at Phase 94 plan 94-30 (2026-12-07): the plan deleted 19 files this walk read (the 14 modules of
 * `src/backend/humble`, `testUtils/humbleOracle/{harImport,harness,wireRecorder}.ts`, `testUtils/testHumble.ts` and
 * `sidecar/humbleSecretStore.ts`) and added one (`stores/humbleConfigStore.ts`; the literal scan only moved), a net 18,
 * leaving 496 (514 before). The floor tracks the tree that plan shrank; it is not lowered to turn a run green.
 *
 * 484 -> 480 at Phase 96.2 plan 96.2-23 (2026-12-11): the phase deleted 7 files this walk read (`enginewine/deadline.ts`,
 * `steam/bridgeServerWatch.ts`, `steam/engine/bridgeDeadline.ts` and the four oracle rigs `testUtils/steamBridgeOracle/
 * {bottle,helper,launch,session}Rig.ts`) and added 3 (`steam/bridge/{bridgeLaunchOp,bridgeSessionReactions,livePhase}.ts`),
 * a net 4, leaving 481 (485 before). The floor tracks the tree the phase shrank, by exactly that net; it is not lowered
 * to turn a run green.
 *
 * 484 -> 456 at Phase 91.2 plan 91.2-14 (2026-12-09, found by 91.2-29): the plan deleted exactly 28 files this walk read
 * (`installedJsonWatcher.ts`, the 15 modules of `storeManagers/legendary/commands`, `legendary/{constants,games,launchFailure,
 * library,setup,thirdParty,user}.ts`, `legendary/eos_overlay/eos_overlay.ts` and the four `testUtils/legendaryOracle` rigs)
 * and added none, leaving 483. The floor tracks the tree that plan shrank; it is not lowered to turn a run green.
 *
 * Both apply after the merge of main into phase/95 (2026-12-11): 484 - 4 - 28 = 452.
 *
 * 452 -> 423 at Phase 97.3 plan 97.3-09: the plan deleted exactly 29 files this walk read (the TS bridge launch head, its
 * direct-launch arm, their exclusive closure, the anonymous PICS client, the head and DRM-launch recorder rigs and the TS
 * overlay; the walk read 461 before and 432 after, 9 over the floor each time). It is not lowered to turn a run green.
 */
// 423 -> 393 at Phase 97.3 plan 97.3-14: exactly the 30 non-test backend files the plan deleted; measured 393.
// 393 -> 392 at Phase 97.3 plan 97.3-15: `bridge/drm/drmPaths.ts` is deleted (its one export moved to meta/); measured 392.
// 392 -> 389 at 97.3-16: engineSync.ts, selectionView.ts, offlineRefusal.ts deleted (their tests too); measured 389.
// 92.3-18: 389 -> 384. The plan deleted 11 files this walk counts (nile games, library, user, setup, constants, windowsPostInstall; umuGameId;
// runnerLaunchArgv; nileOracle harness, launchRig, scriptedRunner), so the walk reads 395 - 11 = 384; lowered by 5, under the 11 deleted.
// 92.3-19: 384 -> 375. The plan deleted 9 files this walk counts (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts`), so the walk reads 375.
// 92.3-20 (2026-12-17): 375 -> 367. The plan deleted 8 files this walk counts (launchAdapters, knownFixLaunchReply, launchrust/builders and
// prepare, info/recentGames, the gog, humble and legendary config stores, among them); measured 367.
// 367 -> 358 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 358.
// 358 -> 354 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 354.
// 354 -> 351 at the merge of main into 97.3 (2026-12-18): 97.3-18 deleted the 3 non-test files of testUtils/steamBridgeOracle; measured 351.
// 351 -> 350 at Phase 98 plan 98-01 (2026-12-18): clipboardFlowRegistration.ts and appshell/appManagement.ts deleted (98-04's onlineMonitorOracle/harness.ts added one first, so the walk read 352); measured 350.
// 350 -> 348 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted (the dead dev cookie-sweep channel and the three page URLs that moved to Rust); measured 348.
// 348 -> 346 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted (`openDialog` is a native `app-shell` channel); measured 346.
// 346 -> 345 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted (the `dialogDisplayed` ack table left with the Rust handler); measured 345.
// 345 -> 343 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 343.
// 343 -> 341 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke) and the oracle `testUtils/filesOracle/harness.ts` added; measured 341.
// 341 -> 340 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 340.
// 340 -> 339 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 339.
// 339 -> 338 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels) and the oracle `testUtils/gameDetailsOracle/harness.ts` added; measured 338.
// 338 -> 337 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native; the goldens stay in the gamelib-app crate); measured 337.
// 337 -> 336 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 336.
// 336 -> 332 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 332.
// 332 -> 329 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 329.
// 329 -> 328 at 98.1-14 (2026-12-19): `testUtils/wineFactsOracle/harness.ts` is deleted with the recorder's last cases (`callTool` is native); measured 328.
// 328 -> 324 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 324.
// 324 -> 322 at 98.1-15 (2026-12-19): `testUtils/shortcutInputsOracle/harness.ts` and `sidecar/shortcutsResolvers.ts`
// deleted (the six shortcut channels are native); measured 322.
// 98.2-01 (2026-12-19): 322 -> 321, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 321.
// 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
// 98.2-13 (2026-12-19): 318 -> 316; `launchrust/launchUtils.ts` and `humbleshortcuts/shortcuts.ts` are deleted.
// 98.2-16 (2026-12-20): 316 -> 314, `refreshShim.ts` and `humbleOwnership.ts` are deleted with the TS refresh; measured 314.
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 314 -> 310, measured 310.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 310 -> 305, measured 305.
// 305 -> 301 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 301.
// 301 -> 300 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 300.
// 98.3-03 (2026-12-21): 300 -> 297, `sidecar/steamAuthFlowRegistration.ts`, `gameRequirements.ts`, `bridge/bridgeInstallForm.ts` and `sweepInstallCopies.ts` are deleted (the three channels are native); measured 297.
// 98.3-07 (2026-12-21): 297 -> 296, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 296.
// 98.3-08 (2026-12-21): 296 -> 295, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 295.
// 98.3-10 (2026-12-21): 295 -> 287, the Stop surface is deleted (the `kill` channel is native): `gamedetails/dispatch.ts`, `gameDetailsFlowRegistration.ts`,
// `bridgeStopProbe.ts`, `launchEngineStep.ts`, `bestEffortKill.ts`, `sideloadrust/libraryShims.ts`, `enginewine/launch.ts`, `library/installPolling.ts` and the kill recorder's harness; measured 287.
// 98.3-12 (2026-12-21): 287 -> 279, the TS 32-bit recovery is deleted with its tests; measured 279.
// 98.3-13 (2026-12-21): 279 -> 266, the TS bridge install route is deleted with its tests; measured 266.
// 98.3-14 (2026-12-21): 266 -> 261, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 261.
// 98.3-16 (2026-12-21): 261 -> 252, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 252.
// 224 -> 218 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 218.
// 218 -> 211 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper and the capture oracle (six source files, with their tests) are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 211.
const BACKEND_FILES_FLOOR = 205 // 211 -> 205 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 205); // 252 -> 224 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 224)

/**
 * RENDERER_CHANNELS names that no static registration matches, each with the route that serves it.
 * Measured on 2026-11-20 (83-05) as exactly this set (research counted 13 on the same day before
 * Phase 82 deleted the e2e stubs); the test fails on any addition or removal.
 */
// 92.3-14: `getSignInProbeOutcomes` was the one entry (a helper-call registration in signInProbe/outcomes.ts the literal scan did not
// match); it is a native `signin` channel now, so the ledger is empty.
const ZERO_LITERAL_OWNER: Record<string, string> = {}

/**
 * Channels the scan finds in more than one file, with the exact file set and why that is one live
 * owner and not two. The scan does not strip comments, so a file whose header or docstring quotes
 * an old addListener or addHandler call is counted; each entry below was read on 2026-11-20
 * (83-05) and has exactly one live registration. The file set is exact, so a real second
 * registration (or a third file) fails.
 */
const MULTI_REGISTRATION: Record<string, { files: string[]; reason: string }> =
  {
    // 98-06: `openDialog` left this ledger. It is a native `app-shell` channel; `sidecar/dialogFlowRegistration.ts` and
    // `utils/openDialog.ts` (the shared handler body that only quoted the old main.ts addHandler) are deleted.
    // 98.4-06: the `quit` entry left this ledger. The sidecar registers no `quit` listener (it is a native `app-shell` send),
    // and `i18nFallback.ts` no longer quotes the old registration in its comment.
  }

/** The `RENDERER_CHANNELS` array of ipc_contract.rs: one `    "name",` line per channel. */
function parseRendererChannels(rustSource: string): string[] {
  const block = /RENDERER_CHANNELS: &\[&str\] = &\[\n([\s\S]*?)\n\];/.exec(
    rustSource
  )
  if (!block?.[1]) {
    throw new Error('RENDERER_CHANNELS block not found in ipc_contract.rs')
  }
  return [...block[1].matchAll(/^\s*"([^"]+)",\s*$/gm)].map((m) => m[1] ?? '')
}

function rendererChannels(): string[] {
  return parseRendererChannels(readFileSync(IPC_CONTRACT_RS, 'utf-8'))
}

/** RENDERER_CHANNELS names with no manifest owner and no static registration. */
function zeroOwnerNames(
  renderer: readonly string[],
  native: ReadonlySet<string>,
  registered: ReadonlySet<string>
): string[] {
  return renderer.filter((n) => !native.has(n) && !registered.has(n)).sort()
}

/** Channels the scan found in more than one file, with their sorted file sets. */
function multiRegistered(
  byFile: ReadonlyMap<string, string[]>
): Record<string, string[]> {
  return Object.fromEntries(
    [...byFile.entries()]
      .filter(([, files]) => files.length > 1)
      .map(([channel, files]) => [channel, [...files].sort()] as const)
      .sort(([a], [b]) => (a < b ? -1 : 1))
  )
}

describe('native channel ownership (83-05, FND-03 criterion 1)', () => {
  const scan = scanRegistrations(BACKEND_DIR)
  const registered = new Set([...scan.invoke, ...scan.send])
  const native = nativeChannelNames()
  const renderer = rendererChannels()

  it('floors: the renderer-channel list and the backend file walk are not vacuous', () => {
    assertAtOrAboveFloor(
      'RENDERER_CHANNELS',
      renderer.length,
      RENDERER_CHANNELS_FLOOR
    )
    assertAtOrAboveFloor(
      'src/backend registration walk',
      scan.scanned,
      BACKEND_FILES_FLOOR
    )
  })

  it('the renderer floor equals the snapshot generator floor', () => {
    const m = /SNAPSHOT_CHANNELS_FLOOR = (\d+)/.exec(
      readFileSync(GEN_IPC_CONTRACT_TS, 'utf-8')
    )
    expect(Number(m?.[1])).toBe(RENDERER_CHANNELS_FLOOR)
  })

  it('empty input: an empty directory driven through the scan is caught by the file floor', () => {
    const empty = mkdtempSync(join(tmpdir(), 'native-ownership-empty-'))
    try {
      const out = scanRegistrations(empty)
      expect(out.scanned).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'src/backend registration walk',
          out.scanned,
          BACKEND_FILES_FLOOR
        )
      ).toThrow(/below the floor/)
    } finally {
      rmSync(empty, { recursive: true, force: true })
    }
  })

  it('truncated input: a RENDERER_CHANNELS list cut to 10 names is caught by the floor', () => {
    expect(() =>
      assertAtOrAboveFloor(
        'RENDERER_CHANNELS',
        renderer.slice(0, 10).length,
        RENDERER_CHANNELS_FLOOR
      )
    ).toThrow(/scanned 10, below the floor/)
  })

  it('the parser reads the Rust block and refuses a file without one', () => {
    expect(renderer).toContain('getHeroicVersion')
    expect(renderer).toEqual([...renderer].sort())
    expect(() => parseRendererChannels('// nothing here')).toThrow(
      /RENDERER_CHANNELS block not found/
    )
  })

  it('every manifest channel is a renderer channel the Rust relay allows', () => {
    expect([...native].filter((n) => !renderer.includes(n))).toEqual([])
  })

  it('(1) no manifest channel is registered in non-test src/backend', () => {
    const doubled = [...native].filter((n) => registered.has(n))
    expect(
      doubled.map((n) => `${n}: ${(scan.byFile.get(n) ?? []).join(', ')}`)
    ).toEqual([])
  })

  it('(2) no manifest channel has an inbound channelSchemas entry or a collidingPushSchemas entry', () => {
    // 98-09 (2026-12-18): a `push` entry (backend -> renderer, typing only, never parsed) owns no inbound direction, so a manifest channel may
    // share its name: `connectivity-changed` is both the Rust-owned renderer send and the push the Rust owner makes. `meta/genIpcContract.ts`
    // `assertSingleOwner` makes the same exception; an inbound entry or a colliding push (a push sharing a name with an inbound sidecar
    // channel) still fails here.
    const doubled = [...native].filter(
      (n) =>
        (Object.prototype.hasOwnProperty.call(channelSchemas, n) &&
          channelSchemas[n]?.kind !== 'push') ||
        Object.prototype.hasOwnProperty.call(collidingPushSchemas, n)
    )
    expect(doubled).toEqual([])
  })

  it('(3) zero-owner: the renderer channels with no owner equal the ZERO_LITERAL_OWNER ledger', () => {
    expect(zeroOwnerNames(renderer, native, registered)).toEqual(
      Object.keys(ZERO_LITERAL_OWNER).sort()
    )
    for (const [name, reason] of Object.entries(ZERO_LITERAL_OWNER)) {
      expect({ name, reasonLength: reason.length > 20 }).toEqual({
        name,
        reasonLength: true
      })
    }
  })

  it('zero-owner near-miss: a channel in no owner set is reported; a native or registered one is not', () => {
    const lonely = 'channelWithNoOwnerAnywhere'
    expect(
      zeroOwnerNames([lonely, 'a', 'b'], new Set(['a']), new Set(['b']))
    ).toEqual([lonely])
  })

  it('(4) multi-registration: channels registered in more than one file equal the MULTI_REGISTRATION ledger', () => {
    expect(multiRegistered(scan.byFile)).toEqual(
      Object.fromEntries(
        Object.entries(MULTI_REGISTRATION).map(([name, e]) => [
          name,
          [...e.files].sort()
        ])
      )
    )
    for (const [name, { reason }] of Object.entries(MULTI_REGISTRATION)) {
      expect({ name, reasonLength: reason.length > 20 }).toEqual({
        name,
        reasonLength: true
      })
    }
  })

  it('multi-registration near-miss: a channel in two files is reported; one file is not', () => {
    const byFile = new Map([
      ['twice', ['a.ts', 'b.ts']],
      ['once', ['a.ts']]
    ])
    expect(multiRegistered(byFile)).toEqual({ twice: ['a.ts', 'b.ts'] })
  })
})
