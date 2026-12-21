/**
 * Phase 90.2 deletion gate (SC4, D-07, D-08), extended by 96-21 with the native bridge helper's process, spawn,
 * registry and wire-codec files (SC4, D-02): Steam launch, Mac Steam adoption, the install and uninstall route shells
 * and the TS route verdict live only in Rust (`crates/gamelib-steamlaunch`, driven through the `steamlaunch_*` shims),
 * and `LibraryManager.getGame` answers the thin router (`router/steamRouter.ts`, 90.2-24).
 *
 * Fails if a TS source 90.2 deleted comes back, if its paired test or its golden recorder comes back, or if any
 * surviving file under `src/` or `meta/` (tests included) imports a deleted path. Every import, `import type`, re-export,
 * `require`, dynamic `import()` and `jest.mock`/`requireActual` specifier is resolved against the importing file
 * (relative, or the `src/` baseUrl), so a specifier spelled any way that reaches a deleted file convicts, a type import
 * counts, and a same-named module elsewhere does not. The goldens the recorders wrote stay: the Rust replays under
 * `gamelib-steamlaunch/tests/golden_*.rs` read them.
 *
 * The deletion list and the scan floor refuse to be empty (82 D-05), and an ordering guard holds the router in place:
 * the deletion can never land before 90.2-24 made `getGame` answer `SteamRouterGame`.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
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
    source: 'src/backend/launchrust/flights.ts',
    tests: ['src/backend/launchrust/__tests__/flights.shims.test.ts']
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
const SCANNED_FILES_FLOOR = 1982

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

  it('ordering guard: libraryManagers.steam.getGame answers the router (90.2-24 landed first)', () => {
    const deps = createTestManagerDeps()
    const libraryManagers = {
      ...deps.libraryManagers,
      steam: new SteamLibraryManager(deps)
    }
    expect(libraryManagers.steam.getGame('70')).toBeInstanceOf(SteamRouterGame)
  })

  it('anti-vacuity: the walk scanned a real tree, tests included', () => {
    assertAtOrAboveFloor(
      'steamLaunchPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
    expect(scanned.some((f) => f.endsWith('steamRouter.ts'))).toBe(true)
    expect(scanned.some((f) => f.endsWith('steamRouter.test.ts'))).toBe(true)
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
 * 90.2-25 (SC4, D-07): the row census. No shim schedule (and no launch glue row) is still deleted by 90.2: a row whose
 * callers died went with them, and a row with a live caller was rescheduled with an ownership row. What 90.2 relocated
 * is still scheduled: the router's rows, the launch shims and replies, and the bridge rows. A row literal is a line
 * `deletedBy: 90.2` on its own (the schedules' self-tests plant theirs inline, `row({ deletedBy: 90.2 })`, which this
 * does not match); the relocation rows are counted in the launch schedule's row tables, the text above its first
 * `describe(`. The 96.4 census at the end of this file is the 96 family's last row census (96.4-07).
 */
const ROW_CENSUS_FILES: readonly string[] = [
  'src/backend/__tests__/engineWineShimSchedule.test.ts',
  'src/backend/__tests__/humbleShortcutsShimSchedule.test.ts',
  'src/backend/__tests__/infoShimSchedule.test.ts',
  'src/backend/__tests__/steamLaunchShimSchedule.test.ts',
  'src/backend/__tests__/steamLibShimSchedule.test.ts',
  'src/backend/__tests__/steamServicesShimSchedule.test.ts',
  'src/backend/__tests__/launchPortComplete.test.ts'
]

const PHASE_90_2_ROW = /^\s+deletedBy: 90\.2,?\s*$/gm

/** The 90.2 row literals in a schedule's text. */
function phase902Rows(text: string): number {
  return (text.match(PHASE_90_2_ROW) ?? []).length
}

const RELOCATION_ROWS = {
  router: /^\s+file: (?:ROUTER|MEMBER_READS|`\$\{STEAM_DIR\}\/router\/)/gm,
  shims: /^\s+file: (?:LAUNCH_SHIMS|LAUNCH_REPLIES)\b/gm,
  bridge: /^\s+file: `\$\{BRIDGE_DIR\}\//gm
} as const

/** The router, shim and bridge rows in the launch schedule's row tables (the text above its first `describe(`). */
function relocationRows(
  text: string
): Record<keyof typeof RELOCATION_ROWS, number> {
  const end = text.indexOf('\ndescribe(')
  const tables = end < 0 ? '' : text.slice(0, end)
  const count = (re: RegExp) => (tables.match(re) ?? []).length
  return {
    router: count(RELOCATION_ROWS.router),
    shims: count(RELOCATION_ROWS.shims),
    bridge: count(RELOCATION_ROWS.bridge)
  }
}

describe('steam launch port complete: the 90.2 row census (90.2-25, SC4, D-07)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))

  it('anti-vacuity: every census file is read and holds rows', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: /^\s+deletedBy: \d/m.test(text) }).toEqual({
        f,
        rows: true
      })
    }
  })

  it('no schedule row and no launch glue row is deleted by 90.2', () => {
    expect(
      texts
        .map(({ f, text }) => ({ f, n: phase902Rows(text) }))
        .filter((c) => c.n > 0)
    ).toEqual([])
  })

  it('the router, launch shim and bridge relocation rows are still scheduled (5, 2 and 20 on 2026-12-05)', () => {
    const launch = texts.find((t) =>
      t.f.endsWith('steamLaunchShimSchedule.test.ts')
    )
    const rows = relocationRows(launch?.text ?? '')
    // 98.2-11 (2026-12-19): 5 -> 4, the `driveBridgeUninstall` router branch row is deleted; measured 4.
    assertAtOrAboveFloor('router rows', rows.router, 4)
    assertAtOrAboveFloor('launch shim rows', rows.shims, 2)
    // 95.3-17 (2026-12-10): 20 -> 19. The update's two rows (bridgeUpdateRoute.ts, in the schedule and in ROUTER_BRANCHES) left
    // with the deleted route; driveBridgeUpdate's rows name bridgeMaintenanceDriver.ts (STEAM_DIR), as the uninstall's do.
    // 97.3-09: 19 -> 9. The TS bridge head's schedule rows (23 before, 13 after, 4 over the floor each time) are deleted with the
    // head; the floor follows by exactly the 10 rows deleted, not to turn a run green.
    // 97.3-13 (2026-12-15): 9 -> 8. The session-reactions rows (the notice, the direct-launch outcome pair and the residue rows) are
    // deleted with bridgeSessionReactions.ts; the census reads 8 after, and the floor follows the measured count.
    // 93-19 (2026-12-17): 8 -> 6. The update gate's two rows (the schedule row and its ROUTER_BRANCHES row) are deleted with
    // bridgeLaunchUpdateGate.ts; the floor follows by exactly those two.
    // 98.2-04 (2026-12-19): 6 -> 5, the `toView` row is deleted with directLaunchVerdictCore.ts; measured 5.
    // 98.3-03 (2026-12-21): 5 -> 4, the `handleSetSteamBridgeUserRoute` row is deleted with bridgeInstallForm.ts.
    // 98.3-10 (2026-12-21): 4 -> 2, the `stopBridgeSession` schedule row and its ROUTER_BRANCHES row are deleted with
    // bridgeStopProbe.ts; measured 2.
    assertAtOrAboveFloor('bridge rows', rows.bridge, 2)
  })

  it('self-test: a planted 90.2 row literal is found, an inline self-test row is not, and an empty census is refused', () => {
    expect(
      phase902Rows("  {\n    name: 'x',\n    deletedBy: 90.2\n  },\n")
    ).toBe(1)
    expect(phase902Rows('    deletedBy: 90.2,\n')).toBe(1)
    expect(
      phase902Rows('[row({ deletedBy: 96 }), row({ deletedBy: 90.2 })]')
    ).toBe(0)
    expect(phase902Rows('    deletedBy: 97\n')).toBe(0)
    const empty = relocationRows('')
    expect(empty).toEqual({ router: 0, shims: 0, bridge: 0 })
    expect(() => assertAtOrAboveFloor('router rows', empty.router, 4)).toThrow(
      /router rows/
    )
    expect(
      relocationRows(
        "const R = [\n  {\n    file: ROUTER,\n  },\n  {\n    file: `${BRIDGE_DIR}/x.ts`,\n  }\n]\ndescribe('x', () => {\n    file: LAUNCH_SHIMS,\n"
      )
    ).toEqual({ router: 1, shims: 0, bridge: 1 })
  })
})

/**
 * 96-26 (D-01, D-05, the ROADMAP split rule): the 96 row census. Sub-phase 96 is complete, so no real schedule row is
 * still `deletedBy: 96`: a row whose callers outlive 96 carries the sub-phase that deletes it, 96.4 as the upper bound
 * (96.1 to 96.3 pull a row forward when they delete it), and a row whose callers died went with them. What stays
 * `deletedBy: 96` is each file's planted detector fixture, a row literal inside a test body that a detector's self-test
 * feeds to itself; `PHASE_96_FIXTURES` is that allowance, one line of reason per planted literal. A row literal is a line
 * `deletedBy: 96` on its own (an inline `row({ deletedBy: 96 })` is not one, nor is `deletedBy: 96.4`).
 */
const PHASE_96_ROW = /^\s+deletedBy: 96,?\s*$/gm

/** The 96 row literals in a schedule's text. */
function phase96Rows(text: string): number {
  return (text.match(PHASE_96_ROW) ?? []).length
}

/** Each census file's planted `deletedBy: 96` literals; a file not named here allows none. */
const PHASE_96_FIXTURES: Readonly<Record<string, number>> = {
  // `row()`'s default in the detector describe, and the router-branch self-test's planted branch.
  'src/backend/__tests__/steamLaunchShimSchedule.test.ts': 2,
  // the `TWIN` fixture of the twin-row detector's self-tests.
  'src/backend/__tests__/engineWineShimSchedule.test.ts': 1,
  // the `RELOCATED` fixture of the relocated-row detector's self-tests.
  'src/backend/__tests__/humbleShortcutsShimSchedule.test.ts': 1
}

describe('steam launch port complete: the 96 row census (96-26, D-01)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))

  it('anti-vacuity: every census file is read, holds rows, and every allowance names a census file', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: /^\s+deletedBy: \d/m.test(text) }).toEqual({
        f,
        rows: true
      })
    }
    for (const f of Object.keys(PHASE_96_FIXTURES))
      expect({ f, listed: ROW_CENSUS_FILES.includes(f) }).toEqual({
        f,
        listed: true
      })
  })

  it('no real schedule row is deleted by 96: each file holds its planted fixtures and nothing more', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase96Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: PHASE_96_FIXTURES[f] ?? 0 })))
  })

  it('self-test: a planted 96 row literal is counted, 96.4 and an inline row are not, and a planted extra row is caught', () => {
    expect(phase96Rows("  {\n    name: 'x',\n    deletedBy: 96\n  },\n")).toBe(
      1
    )
    expect(phase96Rows('    deletedBy: 96,\n')).toBe(1)
    expect(phase96Rows('    deletedBy: 96.4,\n    deletedBy: 96.4\n')).toBe(0)
    expect(
      phase96Rows('[row({ deletedBy: 96 }), row({ deletedBy: 90.2 })]')
    ).toBe(0)
    expect(phase96Rows('    deletedBy: 97\n    deletedBy: 960\n')).toBe(0)
    const services = texts.find((t) =>
      t.f.endsWith('steamServicesShimSchedule.test.ts')
    )
    const real = services?.text ?? ''
    const planted = `${real}\n  {\n    name: 'late',\n    deletedBy: 96\n  },\n`
    expect(phase96Rows(planted)).toBe(phase96Rows(real) + 1)
    expect(phase96Rows(planted)).not.toBe(
      PHASE_96_FIXTURES[services?.f ?? ''] ?? 0
    )
  })
})

/**
 * 96.1-10 (D-03, the 96-26 shape): the 96.1 row census. Sub-phase 96.1 is complete, so no real schedule row is still
 * `deletedBy: 96.1`: its ports deleted their rows, and a row whose caller outlives 96.1 carries that caller's phase
 * (96.2, 96.3, 96.4, 97 or 98). No planted fixture is needed: no census file plants a `deletedBy: 96.1` literal for a
 * detector self-test, so every file allows zero. A row literal is a line `deletedBy: 96.1` on its own (an inline
 * `row({ deletedBy: 96.1 })` is not one, nor is `deletedBy: 96.2` or `deletedBy: 96.10`).
 */
const PHASE_961_ROW = /^\s+deletedBy: 96\.1,?\s*$/gm

/** The 96.1 row literals in a schedule's text. */
function phase961Rows(text: string): number {
  return (text.match(PHASE_961_ROW) ?? []).length
}

describe('steam launch port complete: the 96.1 row census (96.1-10, D-03)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))

  it('anti-vacuity: every census file is read and holds rows', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: /^\s+deletedBy: \d/m.test(text) }).toEqual({
        f,
        rows: true
      })
    }
  })

  it('no real schedule row is deleted by 96.1: every census file holds none', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase961Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('self-test: a planted 96.1 row literal is counted, 96.2, 96.10 and an inline row are not, and a planted extra row is caught', () => {
    expect(
      phase961Rows("  {\n    name: 'x',\n    deletedBy: 96.1\n  },\n")
    ).toBe(1)
    expect(phase961Rows('    deletedBy: 96.1,\n')).toBe(1)
    expect(phase961Rows('    deletedBy: 96.2,\n    deletedBy: 96.10\n')).toBe(0)
    expect(
      phase961Rows('[row({ deletedBy: 96.1 }), row({ deletedBy: 96.2 })]')
    ).toBe(0)
    expect(phase961Rows('    deletedBy: 96\n    deletedBy: 96.1x\n')).toBe(0)
    const services = texts.find((t) =>
      t.f.endsWith('steamServicesShimSchedule.test.ts')
    )
    const real = services?.text ?? ''
    const planted = `${real}\n  {\n    name: 'late',\n    deletedBy: 96.1\n  },\n`
    expect(phase961Rows(planted)).toBe(phase961Rows(real) + 1)
    expect(phase961Rows(planted)).not.toBe(0)
  })
})

/**
 * 96.2-23 (D-03, the 96.1-10 shape): the 96.2 row census. Sub-phase 96.2 is complete: it deleted the TS session table, the
 * settle schedule and the bridge deadline, so no real schedule row is still `deletedBy: 96.2`. A row whose caller outlives
 * 96.2 carries the sub-phase that deletes it (96.3, 96.4, 97 or 98). No planted fixture is needed: no census file plants a
 * `deletedBy: 96.2` literal for a detector self-test, so every file allows zero. A row literal is a line `deletedBy: 96.2`
 * on its own (an inline `row({ deletedBy: 96.2 })` is not one, nor is `deletedBy: 96.20` or `deletedBy: 96.21`).
 */
const PHASE_962_ROW = /^\s+deletedBy: 96\.2,?\s*$/gm

/** The 96.2 row literals in a schedule's text. */
function phase962Rows(text: string): number {
  return (text.match(PHASE_962_ROW) ?? []).length
}

describe('steam launch port complete: the 96.2 row census (96.2-23, D-03)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))

  it('anti-vacuity: every census file is read and holds rows', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: /^\s+deletedBy: \d/m.test(text) }).toEqual({
        f,
        rows: true
      })
    }
  })

  it('no real schedule row is deleted by 96.2: every census file holds none', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase962Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('self-test: a planted 96.2 row literal is counted, 96.20, 96.21, 96 and an inline row are not, and a planted extra row is caught', () => {
    expect(
      phase962Rows("  {\n    name: 'x',\n    deletedBy: 96.2\n  },\n")
    ).toBe(1)
    expect(phase962Rows('    deletedBy: 96.2,\n')).toBe(1)
    expect(phase962Rows('    deletedBy: 96.20,\n    deletedBy: 96.21\n')).toBe(
      0
    )
    expect(phase962Rows('    deletedBy: 96,\n    deletedBy: 96\n')).toBe(0)
    expect(
      phase962Rows('[row({ deletedBy: 96.2 }), row({ deletedBy: 96.3 })]')
    ).toBe(0)
    const services = texts.find((t) =>
      t.f.endsWith('steamServicesShimSchedule.test.ts')
    )
    const real = services?.text ?? ''
    const planted = `${real}\n  {\n    name: 'late',\n    deletedBy: 96.2\n  },\n`
    expect(phase962Rows(planted)).toBe(phase962Rows(real) + 1)
    expect(phase962Rows(planted)).not.toBe(0)
  })
})

/**
 * 96.3-19 (D-03, the 96.2-23 shape): the 96.3 row census. Sub-phase 96.3 is complete: it deleted the bottled launch,
 * monitor, setup, uninstall, install terminal and sweep TypeScript (the two `deletedBy: 96.3` rows went in 96.3-15), and
 * `bottle.ts` is now a pure-read twin whose surviving rows are dated by their last caller. So no real schedule row is
 * still `deletedBy: 96.3`; a row whose caller outlives 96.3 carries the sub-phase that deletes it (96.4, 97 or 98). No
 * planted fixture is needed: no census file plants a `deletedBy: 96.3` literal for a detector self-test, so every file
 * allows zero. A row literal is a line `deletedBy: 96.3` on its own (an inline `row({ deletedBy: 96.3 })` is not one,
 * nor is `deletedBy: 96.30` or `deletedBy: 96.31`).
 */
const PHASE_963_ROW = /^\s+deletedBy: 96\.3,?\s*$/gm

/** The 96.3 row literals in a schedule's text. */
function phase963Rows(text: string): number {
  return (text.match(PHASE_963_ROW) ?? []).length
}

describe('steam launch port complete: the 96.3 row census (96.3-19, D-03)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))

  it('anti-vacuity: every census file is read and holds rows', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: /^\s+deletedBy: \d/m.test(text) }).toEqual({
        f,
        rows: true
      })
    }
  })

  it('no real schedule row is deleted by 96.3: every census file holds none', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase963Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('self-test: a planted 96.3 row literal is counted, 96.30, 96.31, 96 and an inline row are not, and a planted extra row is caught', () => {
    expect(
      phase963Rows("  {\n    name: 'x',\n    deletedBy: 96.3\n  },\n")
    ).toBe(1)
    expect(phase963Rows('    deletedBy: 96.3,\n')).toBe(1)
    expect(phase963Rows('    deletedBy: 96.30,\n    deletedBy: 96.31\n')).toBe(
      0
    )
    expect(phase963Rows('    deletedBy: 96,\n    deletedBy: 96\n')).toBe(0)
    expect(
      phase963Rows('[row({ deletedBy: 96.3 }), row({ deletedBy: 96.4 })]')
    ).toBe(0)
    const services = texts.find((t) =>
      t.f.endsWith('steamServicesShimSchedule.test.ts')
    )
    const real = services?.text ?? ''
    const planted = `${real}\n  {\n    name: 'late',\n    deletedBy: 96.3\n  },\n`
    expect(phase963Rows(planted)).toBe(phase963Rows(real) + 1)
    expect(phase963Rows(planted)).not.toBe(0)
  })
})

/**
 * 96.4-07 (D-964-02, RESEARCH Pitfall 3): the 96.4 row census, the 96 family's last. Sub-phase 96.4 deleted the bridge
 * launch and bottle TypeScript that had no caller left and re-dated every surviving row by its last caller (97 or 98), so
 * no schedule row is still `deletedBy: 96.4`. The line-anchored `PHASE_963_ROW` shape misses the inline forms 96.4's
 * rows took (`deletedBy: NOTICE_DELETED_BY[name] ?? 96.4`, `steamlibBridgeFailed: 96.4,`, `acquireAuthenticated: 96.4,`
 * map entries, and the schedules' own `row({ deletedBy: 96.4 })` self-test style), so this census counts any property
 * whose value is 96.4, directly or as a `??` default. Comment lines (`//`, `*`, `/*`) are skipped, `96.40`, `96.41`
 * and `96` are not 96.4, and a why-string that mentions 96.4 is a quoted value, not a property value. This file is not a
 * census file, so its own self-test fixtures below do not count.
 */
const PHASE_964_ROW = /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?96\.4(?!\d)/

/** The 96.4 rows in a schedule's text, own-line or inline, comment lines excluded. */
function phase964Rows(text: string): number {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    if (t.startsWith('//') || t.startsWith('*') || t.startsWith('/*')) {
      return false
    }
    return PHASE_964_ROW.test(line)
  }).length
}

describe('steam launch port complete: the 96.4 row census (96.4-07, D-964-02)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))

  it('anti-vacuity: every census file is read and holds rows', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: /^\s+deletedBy: \d/m.test(text) }).toEqual({
        f,
        rows: true
      })
    }
  })

  it('no schedule row is dated 96.4 in any form: every census file holds none', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase964Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('self-test: every row form is counted; 96.40, 96.41, 96, 97, comments and why-strings are not; planted rows are caught', () => {
    expect(
      phase964Rows("  {\n    name: 'x',\n    deletedBy: 96.4\n  },\n")
    ).toBe(1)
    expect(phase964Rows('    deletedBy: 96.4,\n')).toBe(1)
    expect(
      phase964Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 96.4\n')
    ).toBe(1)
    expect(phase964Rows('      steamlibBridgeFailed: 96.4,\n')).toBe(1)
    expect(phase964Rows('      acquireAuthenticated: 96.4,\n')).toBe(1)
    expect(phase964Rows('[row({ deletedBy: 96.4 })]')).toBe(1)
    expect(phase964Rows('    deletedBy: 96.40,\n    deletedBy: 96.41\n')).toBe(
      0
    )
    expect(phase964Rows('    deletedBy: 96,\n    deletedBy: 97\n')).toBe(0)
    expect(
      phase964Rows('    deletedBy: 95.1 | 95.2 | 95.3 | 96 | 97 | 98\n')
    ).toBe(0)
    expect(phase964Rows('    // re-dated 96.4 -> 98\n')).toBe(0)
    expect(phase964Rows(' * moved to 96.4\n')).toBe(0)
    expect(phase964Rows("    why: 'reads it until 96.4',\n")).toBe(0)
    const services = texts.find((t) =>
      t.f.endsWith('steamServicesShimSchedule.test.ts')
    )
    const real = services?.text ?? ''
    const ownLine = `${real}\n  {\n    name: 'late',\n    deletedBy: 96.4\n  },\n`
    const inline = `${real}\nconst late = [row({ deletedBy: 96.4 })]\n`
    expect(phase964Rows(ownLine)).toBe(phase964Rows(real) + 1)
    expect(phase964Rows(inline)).toBe(phase964Rows(real) + 1)
    expect(phase964Rows(ownLine)).not.toBe(0)
  })
})

/**
 * 97.3-18 (SC4, T-97.3-41): the 97 row census, the 96.4 shape. Phase 97 and its last sub-phase 97.3 deleted the rest of the
 * bridge TypeScript and re-dated every surviving row by its last caller, so no schedule row is dated `97` or `97.3`. A row is
 * counted as the 96.4 census counts one: any property whose value is 97 or 97.3, directly or as a `??` default, own-line or
 * inline. `97.1`, `97.2`, `97.30`, `970` and `98` are not. Comment lines are skipped. What stays is each file's planted
 * detector fixture; `PHASE_97_FIXTURES` is that allowance.
 */
const PHASE_97_ROW =
  /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?97(?:\.3)?(?![\d.])/

/** The 97 and 97.3 rows in a schedule's text, own-line or inline, comment lines excluded. */
function phase97Rows(text: string): number {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    if (t.startsWith('//') || t.startsWith('*') || t.startsWith('/*')) {
      return false
    }
    return PHASE_97_ROW.test(line)
  }).length
}

/** Each census file's planted `deletedBy: 97` literals; a file not named here allows none. */
const PHASE_97_FIXTURES: Readonly<Record<string, number>> = {
  // the router-branch detector's planted schedule row, dated off its branch on purpose.
  'src/backend/__tests__/steamLaunchShimSchedule.test.ts': 1
}

/**
 * The own-line `deletedBy` rows the census files held when the census landed (97.3-18). A moved or emptied schedule reads
 * fewer and fails; a plan that deletes rows lowers this by exactly the rows it deletes.
 *
 * 254 -> 244 at the merge of main into 97.3 (2026-12-18): main's Phase 93 plans (93-19, 93-21, 93-22) deleted ten own-line
 * `deletedBy` rows from the census files (the update gate's row among them, with bridgeLaunchUpdateGate.ts); measured, the
 * merged tree reads 244.
 *
 * 244 -> 243 at Phase 98 plan 98-05 (2026-12-18): the `registerDevEpicCookieSweepFlow` row left `humbleShortcutsShimSchedule.test.ts` with
 * its file (the dead dev cookie-sweep channel); measured, the tree reads 243.
 *
 * 243 -> 241 at Phase 98 plan 98-06 (2026-12-18): the `engineDialogDisplayed` row left `engineWineShimSchedule.test.ts` and the
 * `steambridgeDialogDisplayed` row left `steamServicesShimSchedule.test.ts`, both with the sidecar's `dialogDisplayed` handler (their one
 * caller); measured, the tree reads 241.
 *
 * 241 -> 240 at Phase 98 plan 98-09 (2026-12-18): the `setEngineOnline` row left `engineWineShimSchedule.test.ts` with enginewine/engineOnline.ts
 * (the Rust connectivity owner sets the engine's online flag itself); measured, the tree reads 240.
 *
 * 240 -> 236 at Phase 98 plan 98-10 (2026-12-18): the four `info/gameOverrides.ts` rows (`getGameOverrides`, `getAllGameOverrides`,
 * `setGameOverrides`, `attachOverrides`) left `infoShimSchedule.test.ts` with their file; measured, the tree reads 236.
 *
 * 236 -> 240 at Phase 98 plan 98-12 (2026-12-18): this plan deleted no own-line `deletedBy: \d` row from the seven census files (the rows it deleted
 * are `routerShim(...)`, `libraryShim(...)` and `relocated` rows whose date is not on a line of its own), so the floor is set to the measured tree,
 * which read 240 at the plan's start (the floor sat 4 under it since 98-10); measured, the tree reads 240.
 *
 * 240 -> 240 at Phase 98 plan 98-13 (2026-12-18): no row is deleted or re-dated (the 98 census, `phase98RowCensus.test.ts`, found none dated 98); measured,
 * the seven files read 240.
 *
 * 240 -> 239 at Phase 98.1 plan 98.1-05 (2026-12-19): the `gogPresenceSettingChanged` row left `gogShimSchedule.test.ts` with its shim;
 * measured, the seven files read 239.
 *
 * 239 -> 238 at Phase 98.1 plan 98.1-06 (2026-12-19): the `discoverAlternativeWine` row left `engineWineShimSchedule.test.ts`
 * with its shim; measured, the seven files read 238.
 *
 * 238 -> 237 at Phase 98.1 plan 98.1-12 (2026-12-19): the `toggleDXVK` row left `engineWineShimSchedule.test.ts` with its
 * resolver; measured, the seven files read 237.
 *
 * 237 -> 232 at the same plan: the `toggleDXVKNVAPI`, `toggleVKD3D` and three Winetricks rows left with their resolvers;
 * measured, the seven files read 232.
 *
 * 232 -> 231 at Phase 98.1 plan 98.1-13 (2026-12-19): the `getEngineState` row left `engineWineShimSchedule.test.ts` with
 * its resolver; measured, the seven files read 231.
 *
 * 231 -> 229 at the same plan: the `runWineCommandForGame` and `runWineCommand` rows left with theirs; measured 229.
 * 229 -> 228 at 98.1-14 (2026-12-19): the `callTool` row left with its resolver; measured 228.
 * 228 -> 226 at the same plan: the two `enginewine/toolSettings.ts` rows left with the file; measured 226.
 *
 * 226 -> 225 at Phase 98.1 plan 98.1-15 (2026-12-19): the `resolveAddShortcut` row left `humbleShortcutsShimSchedule.test.ts`
 * with its resolver; measured 225.
 *
 * 225 -> 219 at the same plan: the other five shortcut channel rows and the `registerShortcutsResolvers` row left with
 * `sidecar/shortcutsResolvers.ts` (the channels are native); measured 219.
 *
 * 219 -> 216 at Phase 98.2 plan 98.2-01 (2026-12-19): the two funnel hook twin rows and the funnel hook glue row left with
 * `launchrust/funnelHooks.ts`; measured 216.
 *
 * 216 -> 214 at Phase 98.2 plan 98.2-02 (2026-12-19): the `runnerCall` row left `engineWineShimSchedule.test.ts` and the
 * `settleExecResult` row left `launchPortComplete.test.ts` with their exports; measured 214.
 *
 * 214 -> 209 at Phase 98.2 plan 98.2-04 (2026-12-19): the one-shot launch, direct-launch verdict and `toView` rows left
 * `steamLaunchShimSchedule.test.ts` and the two Play-here rows left `steamServicesShimSchedule.test.ts` with their code;
 * measured 209.
 *
 * 209 -> 208 at the same plan: the `gogAchievementsClear` row left `gogShimSchedule.test.ts` with its shim; measured 208.
 *
 * 208 -> 199 at Phase 98.2 plan 98.2-11 (2026-12-19): the uninstall rows left the shim schedules with the TS uninstaller;
 * measured 199.
 *
 * 199 -> 194 at Phase 98.2 plan 98.2-13 (2026-12-19): the import's engine-settings, Epic status and shortcuts add rows
 * left the engine and humble shortcuts schedules with the TS import; measured 194.
 *
 * 194 -> 189 at Phase 98.2 plan 98.2-16 (2026-12-20): the two refresh shim rows and two refresh member rows of the steam
 * services schedule and the humble recompute row left with the TS refresh; measured 189.
 *
 * 189 -> 182 at Phase 98.2 plan 98.2-20 (2026-12-20): five steam services rows and two steam library rows left their
 * schedules with the TS move; measured 182.
 *
 * 182 -> 180 at Phase 98.2 plan 98.2-22 (2026-12-20): the detection shim row and its reply narrower row left the steam
 * services schedule with the TS update check; measured 180.
 *
 * 180 -> 179 at Phase 98.2 plan 98.2-22 (2026-12-20): the update-state mirror read row left the steam library schedule
 * with the TS auto-update marker; measured 179.
 *
 * 179 -> 178 at Phase 98.2 plan 98.2-23 (2026-12-20): the wiki cache clear shim row left the info schedule with the TS
 * Clear Cache; measured 178.
 *
 * 178 -> 174 at 98.3-03 (2026-12-21): the route-write row left the steam launch schedule and the `invokeSteamCm`, sweep shim and
 * sweep narrower rows left the steam services schedule, all with the three small Steam bridge channels; measured 174.
 *
 * 174 -> 167 at 98.3-07 (2026-12-21): the two hand-off rows, the update shim row and the two `driveBridgeUpdate` rows left
 * the steam launch schedule, and the update shim and narrower rows left the steam services schedule; measured 167.
 *
 * 167 -> 161 at 98.3-08 (2026-12-21): the `driveBridgeVerify` row left the steam launch schedule, and the validate and
 * verify shim rows with their three narrower rows left the steam services schedule, with the TS verify; measured 161.
 *
 * 161 -> 150 at 98.3-10 (2026-12-21): the Stop rows left the steam launch schedule (shim, parser, bridge half and its
 * ROUTER_BRANCHES row), the steam services schedule (session stop shim and narrower) and the engine schedule (bottle kill,
 * launch settings, tracked kill, `engineKeyFor`) and the steam library schedule (the delegated-install poll read), with the
 * TS Stop; measured 150.
 */
// 98.3-12 (2026-12-21): 150 -> 148, the TS 32-bit recovery is deleted with its tests; measured 148.
// 98.3-13 (2026-12-21): 148 -> 108, the TS bridge install route's rows left the four schedules with their code; measured 108.
// 98.3-14 (2026-12-21): 108 -> 96, the lease half of the session shim left the services schedule (the acquire shim, `acquireAuthenticated`, `dropLeases`, the lease client and the relocated type rows) and the two listener rows left it with their code; measured 96.
// 98.3-16 (2026-12-21): 96 -> 95, the `removeBridgeBottle` row left the engine schedule with `enginewine/bottles.ts`; measured 95.
// 98.4-06 (2026-12-21): 95 -> 88, the seven rows of the deleted quit-side shims left the schedules; measured 88.
const PHASE_97_ROWS_FLOOR = 88

describe('steam launch port complete: the 97 row census (97.3-18, SC4)', () => {
  const texts = ROW_CENSUS_FILES.map((f) => ({
    f,
    text: readFileSync(join(ROOT, f), 'utf8')
  }))
  const rowsIn = (text: string): number =>
    (text.match(/^\s+deletedBy: \d/gm) ?? []).length

  it('anti-vacuity: every census file is read, holds rows, the total meets the measured floor, and every allowance names a census file', () => {
    assertAtOrAboveFloor('row census files', texts.length, 7)
    for (const { f, text } of texts) {
      expect({ f, rows: rowsIn(text) > 0 }).toEqual({ f, rows: true })
    }
    const total = texts.reduce((n, { text }) => n + rowsIn(text), 0)
    expect(PHASE_97_ROWS_FLOOR).toBeGreaterThan(0)
    assertAtOrAboveFloor('97 census rows', total, PHASE_97_ROWS_FLOOR)
    expect(() =>
      assertAtOrAboveFloor('97 census rows', 0, PHASE_97_ROWS_FLOOR)
    ).toThrow(/97 census rows/)
    for (const f of Object.keys(PHASE_97_FIXTURES))
      expect({ f, listed: ROW_CENSUS_FILES.includes(f) }).toEqual({
        f,
        listed: true
      })
  })

  it('no schedule row is dated 97 or 97.3 in any form: each file holds its planted fixtures and nothing more', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase97Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: PHASE_97_FIXTURES[f] ?? 0 })))
  })

  it('self-test: every row form of 97 and 97.3 is counted', () => {
    expect(phase97Rows('    deletedBy: 97.3\n')).toBe(1)
    expect(phase97Rows('    deletedBy: 97\n')).toBe(1)
    expect(phase97Rows('    deletedBy: 97,\n    deletedBy: 97.3,\n')).toBe(2)
    expect(
      phase97Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 97.3\n')
    ).toBe(1)
    expect(phase97Rows('      acquireAuthenticated: 97,\n')).toBe(1)
    expect(phase97Rows('[row({ deletedBy: 97 })]')).toBe(1)
  })

  it('self-test: other phases, comments and why-strings are not counted', () => {
    expect(
      phase97Rows(
        '    deletedBy: 97.1,\n    deletedBy: 97.2\n    deletedBy: 98\n'
      )
    ).toBe(0)
    expect(
      phase97Rows(
        '    deletedBy: 97.30,\n    deletedBy: 970\n    deletedBy: 96.4\n'
      )
    ).toBe(0)
    expect(
      phase97Rows('    deletedBy: 93 | 95.1 | 95.2 | 95.3 | 96 | 97 | 98\n')
    ).toBe(0)
    expect(phase97Rows('    // re-dated 97 -> 98\n')).toBe(0)
    expect(phase97Rows(' * moved to 97.3\n')).toBe(0)
    expect(phase97Rows("    why: 'reads it until 97',\n")).toBe(0)
  })

  it('self-test: a planted 97 or 97.3 row in a real schedule is caught', () => {
    const services = texts.find((t) =>
      t.f.endsWith('steamServicesShimSchedule.test.ts')
    )
    const real = services?.text ?? ''
    for (const date of ['97', '97.3']) {
      const ownLine = `${real}\n  {\n    name: 'late',\n    deletedBy: ${date}\n  },\n`
      const inline = `${real}\nconst late = [row({ deletedBy: ${date} })]\n`
      expect(phase97Rows(ownLine)).toBe(phase97Rows(real) + 1)
      expect(phase97Rows(inline)).toBe(phase97Rows(real) + 1)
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
