/**
 * Phase 90.2 deletion gate (SC4, D-07, D-08), extended by 96-21 with the native bridge helper's process, spawn,
 * registry and wire-codec files (SC4, D-02): Steam launch, Mac Steam adoption, the install and uninstall route shells
 * and the TS route verdict live only in Rust (`crates/gamelib-steamlaunch`, driven through the `steamlaunch_*` shims),
 * and, until 98.4-08, `LibraryManager.getGame` answered the thin router (`router/steamRouter.ts`, 90.2-24); the router, the
 * Steam library manager and the bottle-settings overlay went with the TS link path.
 *
 * Fails if a TS source 90.2 deleted comes back, if its paired test or its golden recorder comes back, or if any
 * surviving file under `src/` or `meta/` (tests included) imports a deleted path. Every import, `import type`, re-export,
 * `require`, dynamic `import()` and `jest.mock`/`requireActual` specifier is resolved against the importing file
 * (relative, or the `src/` baseUrl), so a specifier spelled any way that reaches a deleted file convicts, a type import
 * counts, and a same-named module elsewhere does not. The goldens the recorders wrote stay: the Rust replays under
 * `gamelib-steamlaunch/tests/golden_*.rs` read them.
 *
 * The deletion list and the scan floor refuse to be empty (82 D-05).
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { dirname, join, relative, resolve } from 'path'

const ROOT = join(__dirname, '..', '..', '..')
const STEAM = 'src/backend/storeManagers/steam'
const STEAM_TESTS = `${STEAM}/__tests__`
const ORACLE = 'src/backend/__tests__/oracle'

/** One deleted TS source (a file, or a directory deleted whole) and the tests that went with it. */
interface Deleted {
  /** Repo-relative source path; a path with no extension is a directory, and anything under it is deleted too. */
  source: string
  /** Its paired tests, repo-relative. */
  tests: readonly string[]
}

/** Every Steam TS source 90.2 deleted (D-08), with its paired tests. */
const DELETED: readonly Deleted[] = [
  // 90.2-25 Task 1: the launch dispatch; Rust's `steamlaunch_play` (90.2-17) is the single flight now.
  {
    source: `${STEAM}/launchDispatch.ts`,
    tests: [`${STEAM_TESTS}/launchDispatch.test.ts`]
  },
  // 90.2-25 Task 2: the SteamGame class and its lifted launch cluster; `getGame` answers the router (90.2-24), and Play,
  // the launch watch, Stop and the protocol URL are Rust's (90.2-17).
  {
    source: `${STEAM}/games.ts`,
    tests: [
      `${STEAM_TESTS}/games.test.ts`,
      `${STEAM_TESTS}/updateDispatch.test.ts`
    ]
  },
  { source: `${STEAM}/gameLaunch.ts`, tests: [] },
  {
    source: `${STEAM}/steamLaunchWatch.ts`,
    tests: [`${STEAM_TESTS}/steamLaunchWatch.test.ts`]
  },
  { source: `${STEAM}/steamLaunchedDeps.ts`, tests: [] },
  {
    source: `${STEAM}/steamClientProcess.ts`,
    tests: [`${STEAM_TESTS}/steamClientProcess.test.ts`]
  },
  { source: `${STEAM}/gameProtocolUrl.ts`, tests: [] },
  // 98.4-08: the thin router `getGame` answered, the Steam library manager that built it, the router's two helpers and the
  // bottle-settings overlay only the TS link launch read; the links are Rust's (98.4-07). The Rust twin of the overlay,
  // `gamelib-steambridge` `bottled/facts.rs`, stays.
  {
    source: `${STEAM}/router`,
    tests: [
      `${STEAM}/router/__tests__/steamRouter.test.ts`,
      `${STEAM}/router/__tests__/memberReads.test.ts`
    ]
  },
  { source: `${STEAM}/library/index.ts`, tests: [] },
  { source: `${STEAM}/gameMaintenance.ts`, tests: [] },
  {
    source: `${STEAM}/bridge/bottleGameSettings.ts`,
    tests: [
      `${STEAM}/bridge/__tests__/bottleGameSettingsOverlayOverride.test.ts`,
      'src/backend/testUtils/settingsOracle/__tests__/bottleGameSettingsOracle.test.ts'
    ]
  },
  {
    source: `${STEAM}/engine/steamEngineDeps.ts`,
    tests: [`${STEAM_TESTS}/steamEngineDeps.test.ts`]
  },
  // The install and uninstall route shells: the router's members call Rust's `steamlaunch_install`/`_uninstall`.
  {
    source: `${STEAM}/installRouteShell.ts`,
    tests: [`${STEAM_TESTS}/installRouteShell.test.ts`]
  },
  {
    source: `${STEAM}/uninstallRouteShell.ts`,
    tests: [`${STEAM_TESTS}/uninstallRouteShell.test.ts`]
  },
  // "Launch without Steam": the Mac-native arm is Rust's (90.2-12); the bridge arm moved to bridge/.
  {
    source: `${STEAM}/directLaunch`,
    tests: [
      `${STEAM_TESTS}/directLaunchMacho.test.ts`,
      `${STEAM_TESTS}/directLaunchVerdict.test.ts`,
      `${STEAM_TESTS}/launchWithoutSteam.test.ts`
    ]
  },
  // Mac Steam adoption (90.2-13, 90.2-25's in-process `steamAdoptionState` cutover).
  {
    source: `${STEAM}/macSteamAdoption.ts`,
    tests: [`${STEAM_TESTS}/macSteamAdoption.test.ts`]
  },
  { source: `${STEAM}/macSteamClient.ts`, tests: [] },
  {
    source: `${STEAM}/playAdoption.ts`,
    tests: [`${STEAM_TESTS}/playAdoption.test.ts`]
  },
  {
    source: `${STEAM}/adoptionStatus.ts`,
    tests: [`${STEAM_TESTS}/adoptionStatus.test.ts`]
  },
  {
    source: `${STEAM}/adoptionWatch.ts`,
    tests: [`${STEAM_TESTS}/adoptionWatch.test.ts`]
  },
  // The TS route verdict and the install form's verdict read (Rust's `route.rs`, 90.2-18/22).
  {
    source: `${STEAM}/gameEligibility.ts`,
    tests: [`${STEAM_TESTS}/macArchKnownFixRouting.test.ts`]
  },
  {
    source: `${STEAM}/gameMetadata.ts`,
    tests: [`${STEAM_TESTS}/gameMetadata.rust.test.ts`]
  },
  {
    source: `${STEAM}/bridgeRouteVerdict.ts`,
    tests: [`${STEAM_TESTS}/bridgeRouteVerdict.test.ts`]
  },
  {
    source: `${STEAM}/installFormIpc.ts`,
    tests: [`${STEAM_TESTS}/installFormIpc.test.ts`]
  },
  // The bridge install prescreen lost its caller with the install route shell (Rust's `route.rs` prescreens).
  { source: `${STEAM}/bridge/bridgeInstallPrescreen.ts`, tests: [] },
  // 96-21: the native bridge helper (D-02): its behaviour is the gamelib-steambridge helper module, held to
  // helper_protocol, helper_spawn and helper_ready.
  {
    source: `${STEAM}/bridge/helperProcess.ts`,
    tests: [`${STEAM}/bridge/__tests__/helperProcess.test.ts`]
  },
  {
    source: `${STEAM}/bridge/helperSpawn.ts`,
    tests: [`${STEAM}/bridge/__tests__/helperSpawn.test.ts`]
  },
  {
    source: `${STEAM}/bridge/helperRegistry.ts`,
    tests: [`${STEAM}/bridge/__tests__/helperRegistry.test.ts`]
  },
  {
    source: `${STEAM}/bridge/protocol.ts`,
    tests: [`${STEAM}/bridge/__tests__/protocol.test.ts`]
  },
  // 96-24: the rest of the native helper (D-02 and its correction): the guard and Play here are gamelib-steambridge's
  // helper/other_session.rs, the wait notice helper/wait_notice.rs, the pin and loginusers reads the shell's ports.
  {
    source: `${STEAM}/bridge/otherSessionPlaying.ts`,
    tests: [`${STEAM}/bridge/__tests__/otherSessionPlaying.test.ts`]
  },
  {
    source: `${STEAM}/bridge/steamOfflineMode.ts`,
    tests: [`${STEAM}/bridge/__tests__/steamOfflineMode.test.ts`]
  },
  {
    source: `${STEAM}/bridge/steamApiPin.ts`,
    tests: [`${STEAM}/bridge/__tests__/steamApiPin.test.ts`]
  },
  {
    source: `${STEAM}/bridgeWaitNotice.ts`,
    tests: [`${STEAM_TESTS}/bridgeWaitNotice.test.ts`]
  },
  {
    source: `${STEAM}/playHere.ts`,
    tests: [`${STEAM_TESTS}/playHere.test.ts`]
  },
  // 97.3-09: the TypeScript bridge launch head and its direct-launch arm, with the closure only they imported (Play and
  // Launch without Steam run in Rust since 97.3-08). The behaviour is `gamelib-steambridge`'s `launch`, `drm` and `overlay` modules;
  // the replay of each recorder below is its crate's golden test.
  {
    source: 'src/backend/enginewine/tools.ts',
    tests: ['src/backend/enginewine/__tests__/winetricksShim.test.ts']
  },
  {
    source: 'src/backend/scanners/rustScan.ts',
    tests: ['src/backend/scanners/__tests__/rustScan.test.ts']
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/bottleDllOverrides.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/bottleDllOverrides.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/bridgeLaunchOp.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/bridgeLaunchOp.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/bridgeLaunchRoute.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/bridgeLaunchRoute.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/directLaunchBridge.ts',
    tests: []
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/drm/drmModeLaunch.ts',
    tests: []
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/drm/drmScanExe.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/drm/__tests__/drmScanExe.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/gameMakerRunner.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/gameMakerRunner.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/importScan.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/importScan.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/launchTarget.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/launchTarget.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/livePhase.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/livePhase.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/overlay/__tests__/launchOverlay.stockStop.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/overlay/overlayWineLog.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/overlay/__tests__/overlayWineLog.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/peScan.ts',
    tests: ['src/backend/storeManagers/steam/bridge/__tests__/peScan.test.ts']
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/shimDrmWrapper.ts',
    tests: []
  },
  {
    source: 'src/backend/storeManagers/steam/bridgeInstallState.ts',
    tests: []
  },
  {
    source: 'src/backend/storeManagers/steam/bridgeKnownFixes.ts',
    tests: ['src/backend/__tests__/steamBridgeKnownFixes.test.ts']
  },
  {
    source: 'src/backend/storeManagers/steam/drmKnownFix.ts',
    tests: ['src/backend/storeManagers/steam/__tests__/drmKnownFix.test.ts']
  },
  {
    source: 'src/backend/storeManagers/steam/engine/rustRunTool.ts',
    tests: ['src/backend/storeManagers/steam/__tests__/rustRunTool.test.ts']
  },
  {
    source: 'src/backend/storeManagers/steam/gameBridgeLaunch.ts',
    tests: [
      'src/backend/storeManagers/steam/__tests__/bridgeHelperStops.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/gameBridgeLaunchGate.ts',
    tests: [
      'src/backend/storeManagers/steam/__tests__/gameBridgeLaunchGate.running.test.ts',
      'src/backend/storeManagers/steam/__tests__/gameBridgeLaunchGate.settle.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/gameBridgeWineLaunch.ts',
    tests: [
      'src/backend/storeManagers/steam/__tests__/bridgeUserGameEnv.test.ts',
      'src/backend/storeManagers/steam/__tests__/fireBridgeWineLaunch.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/session/anonPics.ts',
    tests: [
      'src/backend/storeManagers/steam/session/__tests__/anonPics.test.ts'
    ]
  },
  {
    source: 'src/backend/testUtils/steamBridgeOracle/overlayRig.ts',
    tests: []
  },
  { source: 'src/backend/testUtils/testAnonymousClient.ts', tests: [] },
  // 97.3-13: the session reactions (carry-forward (b)) and the closure only they imported. Rust runs the reactions in process, so
  // the `steamBridgeSessionEvent` frame, its registration and the gameSessionState table are gone with them.
  {
    source: 'src/backend/storeManagers/steam/bridge/bridgeSessionReactions.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/__tests__/bridgeSessionReactions.test.ts'
    ]
  },
  {
    source:
      'src/backend/storeManagers/steam/bridge/bridgeDirectLaunchOutcome.ts',
    tests: []
  },
  {
    source: 'src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts',
    tests: []
  },
  {
    source:
      'src/backend/storeManagers/steam/bridge/overlay/overlayAttachWatch.ts',
    tests: [
      'src/backend/storeManagers/steam/bridge/overlay/__tests__/overlayAttachWatch.test.ts'
    ]
  },
  {
    source: 'src/backend/storeManagers/steam/bottleLaunchSignals.ts',
    tests: [
      'src/backend/storeManagers/steam/__tests__/bottleLaunchSignals.test.ts'
    ]
  },
  {
    source: 'src/backend/enginewine/state.ts',
    tests: ['src/backend/enginewine/__tests__/stateShim.test.ts']
  },
  {
    source: 'src/backend/storeManagers/steam/bridgeBottleSettle.ts',
    tests: [
      'src/backend/storeManagers/steam/__tests__/bridgeBottleSettle.test.ts'
    ]
  }
]

/**
 * The 90.2 golden recorders (D-14): each drove the TS before its Rust port. The goldens they wrote stay under
 * `gamelib-steamlaunch/tests/fixtures/golden/`, replayed by the crate's `golden_*.rs`; the recorders went with the TS.
 */
const DELETED_RECORDERS: readonly string[] = [
  `${ORACLE}/steamLaunchPlay.oracle.test.ts`,
  `${ORACLE}/steamLaunchWatch.oracle.test.ts`,
  `${ORACLE}/steamLaunchStop.oracle.test.ts`,
  `${ORACLE}/steamLaunchAdoption.oracle.test.ts`,
  `${ORACLE}/steamLaunchDirect.oracle.test.ts`,
  `${ORACLE}/steamLaunchEnrich.oracle.test.ts`,
  `${ORACLE}/steamLaunchRoute.oracle.test.ts`,
  `${ORACLE}/steamLaunchUpdateRoute.oracle.test.ts`,
  // 97.3-09: the recorders of the TS bridge launch head, direct-launch verdict, known fixes and overlay files (their
  // goldens stay under `gamelib-steambridge/tests/fixtures/golden/`, replayed by the crate).
  'src/backend/__tests__/oracle/steamBridgeDirectVerdict.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeDrmLaunch.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeInstallRoot.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeKnownFixes.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeOverlayFiles.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeOverlayPrepare.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeNotices.oracle.test.ts',
  // 97.3-13: the recorders of the session reactions and the overlay attach watch (their goldens stay under
  // `gamelib-steambridge/tests/fixtures/golden/`, replayed by the crate).
  'src/backend/__tests__/oracle/steamBridgeSessionReactions.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeOverlayWatch.oracle.test.ts',
  // 97.3-18: the last bridge recorders and the harness and tree helpers they shared. No bridge golden can be re-recorded
  // now; a behaviour change is a named delta in the family's deltas.json.
  'src/backend/__tests__/oracle/steamBridgeBottledFacts.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeVerdict.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeWalk.oracle.test.ts',
  'src/backend/testUtils/steamBridgeOracle/fixtureTrees.ts',
  'src/backend/testUtils/steamBridgeOracle/harness.ts',
  'src/backend/testUtils/steamBridgeOracle/treeSpec.ts',
  'src/backend/testUtils/steamBridgeOracle/__tests__/fixtureTrees.test.ts',
  'src/backend/testUtils/steamBridgeOracle/__tests__/harness.test.ts',
  'src/backend/testUtils/steamBridgeOracle/__tests__/treeSpec.test.ts'
]

/** The goldens the deleted recorders wrote: kept, so the Rust replays have their fixtures. */
const KEPT_GOLDENS: readonly string[] = [
  'launch',
  'launch_watch',
  'stop',
  'adoption',
  'direct_launch',
  'enrich',
  'route',
  'update_route'
].map(
  (family) =>
    `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/${family}/MANIFEST.json`
)

// This file names every deleted path by design.
const SELF = join(__dirname, 'steamLaunchPortComplete.test.ts')

/**
 * Floor on files scanned (D-05): every .ts/.tsx/.cjs/.js file under src and meta, tests included, measured at 2,449
 * at 90.2-25 (2026-12-05) and rounded well down. Never lower.
 */
// 98.3-14 (2026-12-21): 2000 -> 1998, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 1998.
// 98.3-16 (2026-12-21): 1998 -> 1982, the five dead bridge and ACF files and six of their tests are deleted; measured 1982.
// 1935 -> 1923 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 1923.
// 1923 -> 1910 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 1910.
// 1895 -> 1400 (98.5-11, 2026-12-22): 98.5-09 and 98.5-10 deleted the sidecar backend and the rustInvoke contract with
// their tests; the walk read 1504 afterwards.
const SCANNED_FILES_FLOOR = 1400 // 1896 -> 1895 (98.4-11, 2026-12-21: `pathsBootOrder.test.ts` is deleted too; measured 1895); 1910 -> 1896 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 1896); // 1982 -> 1935 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 1935)

/** Throws unless the deletion list names at least one source, each with a path (an empty list proves nothing). */
function assertDeletionList(list: readonly Deleted[]): void {
  if (list.length === 0) {
    throw new Error(
      'steamLaunchPortComplete: the deletion list is empty; it checks nothing'
    )
  }
  for (const d of list) {
    if (d.source.length === 0) {
      throw new Error('steamLaunchPortComplete: a deleted entry has no source')
    }
  }
}

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules') continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that lists the file and
    // then reads it after the unlink would die with ENOENT under full-suite load.
    if (e.name.includes('.__probe__.')) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx|cjs|js)$/.test(e.name)) out.push(full)
  }
}

/** Block comments, then whole-line `//` comments. */
const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

const SPECIFIER =
  /(?:from\s*|require\(\s*|import\(\s*|requireActual(?:<[^>]*>)?\(\s*|(?:mock|doMock|setMock)\(\s*|import\s+)['"]([^'"]+)['"]/g

const hasExtension = (p: string): boolean => /\.[a-z]+$/.test(p)

/** The deleted source a specifier reaches from `fromRel`, or null. */
function deletedTarget(
  spec: string,
  fromRel: string,
  list: readonly Deleted[]
): string | null {
  const base = spec.startsWith('.')
    ? resolve(ROOT, dirname(fromRel), spec)
    : join(ROOT, 'src', spec)
  const rel = relative(ROOT, base)
  for (const { source } of list) {
    if (!hasExtension(source)) {
      if (rel === source || rel.startsWith(`${source}/`)) return source
      continue
    }
    for (const candidate of [
      rel,
      `${rel}.ts`,
      `${rel}.tsx`,
      `${rel}/index.ts`
    ]) {
      if (candidate === source) return source
    }
  }
  return null
}

/** Every deleted source `src` (a file at `rel`) imports, comments stripped. */
function importsOfDeleted(
  src: string,
  rel: string,
  list: readonly Deleted[]
): string[] {
  const hits: string[] = []
  for (const m of stripComments(src).matchAll(SPECIFIER)) {
    const target = deletedTarget(m[1] ?? '', rel, list)
    if (target && !hits.includes(target)) hits.push(target)
  }
  return hits
}

describe('steam launch port complete (Phase 90.2 SC4, D-07, D-08)', () => {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  walk(join(ROOT, 'meta'), files)
  const scanned = files.filter((f) => f !== SELF)

  it('the deletion list is not empty', () => {
    expect(() => assertDeletionList(DELETED)).not.toThrow()
    expect(DELETED_RECORDERS.length).toBeGreaterThan(0)
  })

  it.each(DELETED.map((d) => d.source))('%s stays deleted', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(false)
  })

  it.each([...DELETED.flatMap((d) => d.tests), ...DELETED_RECORDERS])(
    '%s (a paired test or recorder) stays deleted',
    (p) => {
      expect(existsSync(join(ROOT, p))).toBe(false)
    }
  )

  it.each(KEPT_GOLDENS)('%s is kept (the Rust replay reads it)', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('no surviving file imports a deleted source (static, dynamic, type and mock specifiers, comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const rel = relative(ROOT, f)
      for (const target of importsOfDeleted(
        readFileSync(f, 'utf8'),
        rel,
        DELETED
      ))
        hits.push(`${rel}: imports ${target}`)
    }
    expect(hits).toEqual([])
  })

  it('anti-vacuity: the walk scanned a real tree, tests included', () => {
    assertAtOrAboveFloor(
      'steamLaunchPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
    // 98.5-11 (2026-12-22): the runtime and the schedule that anchored the walk are deleted; a kept backend module and
    // this gate anchor it now.
    expect(scanned.some((f) => f.endsWith('steamFilesTypes.ts'))).toBe(true)
    expect(files).toContain(SELF)
  })
})

describe('steam launch port complete: the detectors can fail (82 D-05)', () => {
  const planted: readonly Deleted[] = [
    { source: `${STEAM}/gameLaunch.ts`, tests: [] },
    { source: `${STEAM}/directLaunch`, tests: [] }
  ]
  const at = `${STEAM}/bridge/a.ts`

  it('an empty deletion list is refused', () => {
    expect(() => assertDeletionList([])).toThrow(/deletion list is empty/)
    expect(() => assertDeletionList([{ source: '', tests: [] }])).toThrow(
      /no source/
    )
    expect(() => assertDeletionList(planted)).not.toThrow()
  })

  it('static, type, re-export, dynamic, require and mock specifiers each convict', () => {
    const want = [`${STEAM}/gameLaunch.ts`]
    expect(
      importsOfDeleted("import { launch } from '../gameLaunch'", at, planted)
    ).toEqual(want)
    expect(
      importsOfDeleted(
        "import type { X } from 'backend/storeManagers/steam/gameLaunch'",
        'src/backend/x.ts',
        planted
      )
    ).toEqual(want)
    expect(
      importsOfDeleted("export { launch } from '../gameLaunch'", at, planted)
    ).toEqual(want)
    expect(
      importsOfDeleted("const m = await import('../gameLaunch')", at, planted)
    ).toEqual(want)
    expect(
      importsOfDeleted("const m = require('../gameLaunch')", at, planted)
    ).toEqual(want)
    expect(
      importsOfDeleted(
        "jest.mock('backend/storeManagers/steam/gameLaunch', () => ({}))",
        'src/backend/x.test.ts',
        planted
      )
    ).toEqual(want)
    expect(
      importsOfDeleted(
        "jest.requireActual<object>('../gameLaunch')",
        at,
        planted
      )
    ).toEqual(want)
  })

  it('anything under a deleted directory convicts; a same-named module elsewhere and a comment do not', () => {
    expect(
      importsOfDeleted(
        "import { toView } from '../directLaunch/directLaunchVerdict'",
        at,
        planted
      )
    ).toEqual([`${STEAM}/directLaunch`])
    expect(
      importsOfDeleted(
        "import { launch } from './gameLaunch'",
        'src/backend/other/a.ts',
        planted
      )
    ).toEqual([])
    expect(
      importsOfDeleted(
        "// import { launch } from '../gameLaunch'\n/* from '../directLaunch/x' */",
        at,
        planted
      )
    ).toEqual([])
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-launch-port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamLaunchPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/steamLaunchPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})

/**
 * 97.3-10 (SC4): the hand-off wire, the flight id and `launch_flight_end` are retired end to end. No non-test `src` file
 * may name one of these again; comment lines are skipped (a comment may say what was removed). Rust's twin is
 * `gamelib-steamlaunch/tests/retired_names.rs`. 97.3-12 added the live-runner boolean and the engine-view arm. 97.3-16 added the dead exports and the engine selection view. 97.3-17 added the retired rustInvoke channels.
 */
const RETIRED_TS_NAMES: readonly string[] = [
  'launchBridgeRouteInFlight',
  'bridgeDirectLaunchVerdict',
  'launchFlightEnd',
  'RUST_LAUNCH_FLIGHT_END',
  // 97.3-12: the live-runner boolean of the wine tools and the engine-view arm of the bridge bottle settings; Rust answers both.
  'hasLiveRunner',
  'fallbackBridgeBottleSettings',
  // 97.3-13: the session-reactions wire (the frame, its registration, the table) and the exit-settle's early cancel; Rust runs
  // the reactions in process.
  'steamBridgeSessionEvent',
  'SteamBridgeSessionEvent',
  'registerBridgeSessionEvents',
  'expectBridgeSessionReactions',
  'bindBridgeSessionGeneration',
  'maybeNotifyDrmModeFailed',
  'createBottleSettles',
  'steambridgeBottleSettle',
  'parseBottleSettleReply',
  // 97.3-16: the dead exports and the engine selection view deleted with their last callers (the TS DRM stage, the verdict-store writers,
  // the anonymous PICS client, the session shim's lease table reads and the engine write-through mirror).
  'writeBridgeScanVerdict',
  'writeBridgeModeVerdict',
  'writeBridgeDrmVerdict',
  'findRuntimeLoadedSteamApiDlls',
  'findUnrealLayout',
  'resolveWalkRoot',
  'createRustAnonClient',
  'createLiveLeaseClient',
  'acquireOpenAuthenticated',
  'syncBridgeRunning',
  'engineSelectionView',
  'registerEngineSelectionView',
  'dropEngineSelection',
  'setSteamEngineSelection',
  'reconcileBottleEngineMarker',
  'clearEngineSelection',
  'preflightCrossover',
  'isCrossoverMissing',
  'restoreNeedsAbsentPin',
  'engineLogLabel',
  'offlineLaunchCertainlyBlocked',
  // 97.3-17: the rustInvoke channels the deletions orphaned, and the shims that were their last senders. Each is retired end to end
  // (constant, zod, shell rpc route and arm); the crate ops stay for Rust's in-process callers.
  'RUST_STEAMBRIDGE_LAUNCH',
  'RUST_STEAMBRIDGE_PLACE_SHIM',
  'RUST_STEAMBRIDGE_OTHER_SESSION',
  'RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE',
  'RUST_STEAMBRIDGE_BOTTLE_SETTLE',
  'RUST_ENGINE_RUN_TOOL',
  'RUST_WINE_WINETRICKS_INSTALL',
  'RUST_ENGINE_STATE_RECORD_DECISION',
  'RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE',
  'RUST_ENGINE_STATE_PUBLISH_OVERLAY_EXIT_NOTICE',
  'RUST_STEAMSVC_SESSION_ACQUIRE_OPEN',
  'RUST_STEAMLIB_BRIDGE_RUNNING',
  'RUST_ENGINE_BOTTLE_RECONCILE_MARKER',
  'RUST_ENGINE_SELECTION_CLEAR',
  'RUST_ENGINE_PREFLIGHT_CROSSOVER',
  'RUST_ENGINE_IS_CROSSOVER_MISSING',
  'RUST_STEAMCM_ANON_PRODUCT_INFO',
  'RUST_STEAMINSTALL_SELECT_FILES',
  'steamsvcSessionAcquireOpen',
  'steamlibBridgeRunningSet',
  'steamlibBridgeRunningClear',
  'steambridgeLaunch',
  'steambridgePlaceShim',
  'steambridgeOtherSession',
  'steambridgeResolveLaunchExe',
  'steaminstallSelectFiles',
  // 97.3 security fix (T-97.3-38): the last senderless stop-family channel; its `end-with` mode took a caller's runner directory.
  'RUST_STEAMBRIDGE_BOTTLE_STOP'
]

/** Floor on the non-test `src` files the retired-names census reads (measured on the day it landed, rounded well down). */
const RETIRED_CENSUS_FILES_FLOOR = 500

const isTestPath = (p: string): boolean =>
  /(^|\/)(__tests__|testUtils)\//.test(p) || /\.test\.[a-z]+$/.test(p)

/** The `file: name` hits of `names` (whole words) in `files`' code, comments excluded. */
function retiredHits(
  files: readonly { path: string; text: string }[],
  names: readonly string[]
): string[] {
  const hits: string[] = []
  for (const { path, text } of files) {
    const code = stripComments(text)
    for (const name of names) {
      if (new RegExp(`(?<![\\w$])${name}(?![\\w$])`).test(code)) {
        hits.push(`${path}: ${name}`)
      }
    }
  }
  return hits
}

describe('steam launch port complete: the retired TS names census (97.3-10)', () => {
  const all: string[] = []
  walk(join(ROOT, 'src'), all)
  const files = all
    .map((f) => relative(ROOT, f).split('\\').join('/'))
    .filter((f) => !isTestPath(f))
    .map((path) => ({ path, text: readFileSync(join(ROOT, path), 'utf8') }))

  it('anti-vacuity: the census reads at least the floor of non-test src files', () => {
    assertAtOrAboveFloor(
      'retired-names census files',
      files.length,
      RETIRED_CENSUS_FILES_FLOOR
    )
  })

  it('no non-test src file names a retired hand-off, flight or launch_flight_end identifier', () => {
    expect(retiredHits(files, RETIRED_TS_NAMES)).toEqual([])
  })

  it('self-test: a planted name in code is caught; comments and longer identifiers are not', () => {
    const planted = [
      { path: 'a.ts', text: 'export const x = RUST_LAUNCH_FLIGHT_END\n' },
      { path: 'b.ts', text: '// launchFlightEnd was removed\nconst y = 1\n' },
      { path: 'c.ts', text: 'const launchFlightEndAll = 1\n' }
    ]
    expect(retiredHits(planted, RETIRED_TS_NAMES)).toEqual([
      'a.ts: RUST_LAUNCH_FLIGHT_END'
    ])
  })
})
