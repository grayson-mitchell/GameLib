/**
 * Zero-tolerance module-state census (66.4, D-66.4-02, D-13, D-16). This used to be a shrink-only
 * ceiling in meta/backendDiCeilings; it is now a test: no non-test src/backend file may hold a
 * top-level mutable binding (the D-06 census) except the sanctioned sites below. Zero jest.mock.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

// The cjs is a node script; there is no ESM form to import.
// eslint-disable-next-line @typescript-eslint/no-require-imports
const ceilings = require('../../../meta/backendDiCeilings.cjs') as {
  census: (root?: string) => {
    moduleState: Record<string, number>
    backendFiles: number
  }
  listModuleStateSites: (root?: string) => {
    file: string
    line: number
    symbol: string
    kind: string
  }[]
  containerCallResidual: () => string[]
}

/**
 * Exact per-file counts. Editing this object is a reviewed decision (D-66.4-02); the list itself
 * was fixed by D-66.4-01: the runner holds none, the logger keeps its writer and sink state, the
 * boot entry keeps its one-shot latch. Growth in a listed file fails the same as a new file.
 */
const SANCTIONED: Readonly<Record<string, number>> = Object.freeze({
  // 98.5-11 (2026-12-22): the runner and the sidecar boot entry are deleted with the sidecar backend; the logger is the one
  // file left with process-lifetime state.
  'src/backend/logger/index.ts': 2
})

/** Pure: every way `found` (file -> site count) departs from `sanctioned`. */
function violations(
  found: Record<string, number>,
  sanctioned: Readonly<Record<string, number>>
): string[] {
  const out: string[] = []
  for (const file of Object.keys(found).sort()) {
    const n = found[file] ?? 0
    const allowed = sanctioned[file]
    if (allowed === undefined)
      out.push(`${file}: ${n} site(s), not a sanctioned file`)
    else if (n > allowed)
      out.push(`${file}: ${n} sites > sanctioned ${allowed}`)
  }
  for (const file of Object.keys(sanctioned).sort()) {
    const want = sanctioned[file] ?? 0
    if (want > 0 && (found[file] ?? 0) < want)
      out.push(
        `${file}: ${found[file] ?? 0} sites < sanctioned ${want} (lower SANCTIONED in this commit)`
      )
  }
  return out
}

/**
 * Floor on backend files scanned (D-05). Lowered only with a deletion that shrank the tree, never to turn a run green:
 * 445 -> 407 at Phase 90.1 plan 90.1-26 (2026-12-04), which deleted exactly 38 non-test backend files (depot/, depotRust/,
 * depotHostRegistration.ts and 16 named install/update/uninstall files), leaving 437. Kept equal to
 * `DEFAULT_MIN_BACKEND_FILES` in meta/backendDiCeilings.cjs. 407 -> 402 at Phase 96 plan 96-24 (2026-12-10), which
 * deleted exactly 5 non-test backend files (the other-session guard, the offline-mode read, the pin resolver, the wait
 * notice and the Play-here handler), leaving 402. 402 -> 401 at Phase 96.1 plan 96.1-09 (2026-12-10), which deleted exactly
 * 1 non-test backend file (`steam/engine/fallbackBottleCall.ts`), leaving 401. On main, 407 -> 406 at Phase 91.2 plan
 * 91.2-14 (2026-12-10), which deleted the Epic TypeScript. Both apply after the merge of main into phase/95
 * (2026-12-11), measured on the merged tree: the census walk reads 384 and the 66.1/66.3 walk 383, so 383.
 * 383 -> 378 at Phase 96.3 (2026-12-12): plans 96.3-15/16/17 deleted the bottled-Steam TypeScript (bottleProcessMonitor,
 * bottledSteam, bridgeBottleReap, provisionBottle, setupDownloads, setupPayloadMemory, uninstallBottle); measured, the
 * census walk reads 378.
 */
// 378 -> 377 at the merge of main into phase/95 (2026-12-15): main's Phase 92.1 GOG deletion applies too; measured.
// 377 -> 351 at Phase 97.3 plan 97.3-09 (2026-12-15): the plan deleted exactly 26 non-test backend files this walk reads (the TS bridge
// launch head, its direct-launch arm, their exclusive closure and the anonymous PICS client); measured, the census walk reads 351.
// 351 -> 344 at Phase 97.3 plan 97.3-13 (2026-12-15): the plan deleted exactly 7 non-test backend files this walk reads
// (bridgeSessionReactions.ts and its closure); measured, the census walk reads 344.
// 344 -> 314 at Phase 97.3 plan 97.3-14 (2026-12-15): the plan deleted exactly 30 non-test backend files this walk reads;
// measured, the census walk reads 314.
// 314 -> 313 at Phase 97.3 plan 97.3-15 (2026-12-15): drmPaths.ts is deleted (its one export moved to meta/); measured, 313.
// 313 -> 310 at 97.3-16 (2026-12-15): engineSync.ts, selectionView.ts and offlineRefusal.ts are deleted; measured, 310.
// 310 -> 308 at 92.3-18: the plan deleted the non-test backend files nile/games.ts, library.ts, user.ts, setup.ts, constants.ts,
// windowsPostInstall.ts, umuGameId.ts, runnerLaunchArgv.ts (and the nileOracle helpers, which this census does not read); measured, 308.
// 308 -> 299 at 92.3-19: the plan deleted the non-test backend files signInProbe/classify.ts, outcomes.ts, pass.ts, runnerProbes.ts,
// sessionEpoch.ts, verdict.ts, utils/boundedOutputCapture.ts, gogrust/auth.ts and humbleshortcuts/humbleSignIn.ts; measured, 299.
// 299 -> 291 at 92.3-20 (2026-12-17): the plan deleted the non-test backend files stores/gogConfigStore.ts, humbleConfigStore.ts,
// storeManagers/legendary/stores.ts, launchAdapters.ts, knownFixLaunchReply.ts, launchrust/builders.ts, launchrust/prepare.ts and
// info/recentGames.ts (8); measured, 291 (the same count as DEFAULT_MIN_BACKEND_FILES in meta/backendDiCeilings.cjs).
// 291 -> 282 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 282.
// 282 -> 278 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 278.
// 278 -> 276 at Phase 98 plan 98-01 (2026-12-18): clipboardFlowRegistration.ts and appshell/appManagement.ts deleted; measured 276.
// 276 -> 274 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted; measured 274.
// 274 -> 272 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted (`openDialog` is a native `app-shell` channel); measured 272.
// 272 -> 271 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted; measured 271.
// 271 -> 269 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 269.
// 269 -> 266 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke); measured 266.
// 266 -> 265 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 265.
// 265 -> 263 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels); measured 263.
// 263 -> 262 at Phase 98.1 plan 98.1-04 (2026-12-19): `settingsMirrorResync.ts` deleted (the boot's settings mirror resync is Rust's); measured 262.
// 262 -> 261 at Phase 98.1 plan 98.1-05 (2026-12-19): `sidecar/gameSettingWrite.ts` deleted (`setSetting` writes through the Rust writer); measured 261.
// 261 -> 260 at Phase 98.1 plan 98.1-06 (2026-12-19): `enginewine/wineDiscovery.ts` deleted (its one caller, `getAlternativeWine` in
// `config.ts`, is gone); measured 260.
// 260 -> 259 at Phase 98.1 plan 98.1-17 (2026-12-19): `sidecar/settingsFlowRegistration.ts` deleted (every settings channel is native); measured 259.
// 259 -> 258 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 258.
// 258 -> 254 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 254.
// 254 -> 251 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 251.
// 251 -> 247 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 247.
// 247 -> 246 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` is deleted; measured 246.
// 98.2-01 (2026-12-19): 246 -> 245, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 245.
// 98.2-04 (2026-12-19): 245 -> 244, `steam/bridge/directLaunchVerdictCore.ts` is deleted; measured 244.
// 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
// 98.2-13 (2026-12-19): 241 -> 239, two TS modules deleted with the TS import (measured 239).
// 98.2-16 (2026-12-20): 239 -> 237, two TS modules deleted with the TS refresh (measured 237).
// 98.2-17 (2026-12-20): 237 -> 236, sidecar/steamFlowRegistration.ts deleted with the focus frame (measured 236).
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 236 -> 233, measured 233.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 233 -> 228, measured 228.
// 228 -> 224 at 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their tests are deleted; measured 224.
// 224 -> 223 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 223.
// 98.3-03 (2026-12-21): 223 -> 219, `sidecar/steamAuthFlowRegistration.ts`, `gameRequirements.ts`, `bridge/bridgeInstallForm.ts` and `sweepInstallCopies.ts` are deleted (the three channels are native); measured 219.
// 98.3-07 (2026-12-21): 219 -> 218, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 218.
// 98.3-08 (2026-12-21): 218 -> 217, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 217.
// 98.3-10 (2026-12-21): 217 -> 209, the TS Stop surface and its recorder are deleted with their tests (`kill` is native); measured 209.
// 98.3-12 (2026-12-21): 209 -> 202, the TS 32-bit recovery is deleted with its tests; measured 202.
// 98.3-13 (2026-12-21): 202 -> 190, the TS bridge install route is deleted with its tests; measured 190.
// 98.3-14 (2026-12-21): 190 -> 185, the session shim's lease side is deleted; measured 185.
// 98.3-16 (2026-12-21): 185 -> 178, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 178.
// 98.4-06 (2026-12-21): 178 -> 175, `quitHandler.ts`, `bridgeShims.ts` and `bridgeReplies.ts` are deleted; measured 175.
// 148 -> 144 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, `appshell/themes.ts`, `appshell/releases.ts` and `testShellState.ts` are deleted; measured 144.
// 144 -> 139 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; measured 139.
// 134 -> 9 at 98.5-11 (2026-12-22): the sidecar backend is deleted on purpose; the walk reads the logger's six files, the two
// type and schema survivors and one fixture scanner (measured 10).
const BACKEND_FILES_FLOOR = 9 // was 139 -> 134 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 134); 175 -> 148 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 148)

describe('module-state census is zero outside the sanctioned list (D-66.4-02)', () => {
  const current = ceilings.census()

  it('scans a rooted backend tree (floor)', () => {
    assertAtOrAboveFloor(
      'moduleStateCensus backend files',
      current.backendFiles,
      BACKEND_FILES_FLOOR
    )
    expect(current.backendFiles).toBeGreaterThanOrEqual(BACKEND_FILES_FLOOR)
  })

  describe('cannot pass vacuously (D-05)', () => {
    it('an empty root fails the backend-files floor', () => {
      const dir = mkdtempSync(join(tmpdir(), 'ms-census-empty-'))
      try {
        const empty = ceilings.census(dir)
        expect(empty.backendFiles).toBe(0)
        expect(() =>
          assertAtOrAboveFloor(
            'moduleStateCensus backend files',
            empty.backendFiles,
            BACKEND_FILES_FLOOR
          )
        ).toThrow(/moduleStateCensus backend files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a single-file root fails the backend-files floor', () => {
      const dir = mkdtempSync(join(tmpdir(), 'ms-census-one-'))
      try {
        mkdirSync(join(dir, 'src', 'backend'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'one.ts'),
          'export const a = 1\n'
        )
        const one = ceilings.census(dir)
        expect(one.backendFiles).toBe(1)
        expect(() =>
          assertAtOrAboveFloor(
            'moduleStateCensus backend files',
            one.backendFiles,
            BACKEND_FILES_FLOOR
          )
        ).toThrow(/moduleStateCensus backend files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })

  it('has no site outside SANCTIONED and exactly the sanctioned counts', () => {
    const bad = violations(current.moduleState, SANCTIONED)
    if (bad.length > 0) {
      const rows = ceilings
        .listModuleStateSites()
        .filter((r) => bad.some((b) => b.startsWith(`${r.file}:`)))
        .map((r) => `${r.file}:${r.line} ${r.symbol} ${r.kind}`)
      throw new Error(`${bad.join('\n')}\nsites:\n${rows.join('\n')}`)
    }
    expect(current.moduleState).toEqual({
      'src/backend/logger/index.ts': 2
    })
  })

  it('has no top-level container-returning call residual', () => {
    expect(ceilings.containerCallResidual()).toEqual([])
  })

  it('violations() fires on a stray file and on growth in a sanctioned file', () => {
    expect(
      violations(
        { 'src/backend/x.ts': 1, 'src/backend/logger/index.ts': 3 },
        SANCTIONED
      )
    ).toEqual([
      expect.stringContaining(
        'src/backend/logger/index.ts: 3 sites > sanctioned 2'
      ),
      expect.stringContaining(
        'src/backend/x.ts: 1 site(s), not a sanctioned file'
      )
    ])
    // A sanctioned file with fewer sites than sanctioned is reported too, so the list cannot stay stale.
    expect(violations({}, SANCTIONED)).toEqual([
      expect.stringContaining(
        'src/backend/logger/index.ts: 0 sites < sanctioned 2'
      )
    ])
    expect(
      violations({ 'src/backend/logger/index.ts': 2 }, SANCTIONED)
    ).toEqual([])
  })

  it('the census itself finds a seeded fixture site (the gate is not vacuous)', () => {
    const dir = mkdtempSync(join(tmpdir(), 'ms-census-'))
    try {
      mkdirSync(join(dir, 'src', 'backend'), { recursive: true })
      writeFileSync(
        join(dir, 'src', 'backend', 'seeded.ts'),
        'let counter = 0\nexport const bump = () => ++counter\n'
      )
      const seeded = ceilings.census(dir)
      expect(seeded.moduleState).toEqual({ 'src/backend/seeded.ts': 1 })
      expect(violations(seeded.moduleState, SANCTIONED)).toContainEqual(
        expect.stringContaining('src/backend/seeded.ts: 1 site(s)')
      )
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
