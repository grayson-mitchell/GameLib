/**
 * The sideload router pair (Phase 92.3, 92.3-09, D-21, D-12, Decision F): `SideloadRouterGame` and `SideloadRouterLibrary` over the
 * read-only `sideloadedStore` view. Rust is a scripted `requestRustInvoke` answering by channel; the store is a fake that answers
 * `get('games', ...)` from a seeded list and has nothing else; the cross-store utils the router calls after a Rust op are spied on
 * their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * The facade replay holds the router to what the TypeScript manager answered: every case of `golden/facade/` (recorded from the TS by
 * `facade.oracle.test.ts`, deleted in 92.3-16 with the rest of the TS manager) is replayed over a store seeded from the case's own library, and the compared count is
 * printed against the MANIFEST floor. The unknown-title `isNative` case was not recorded (the TS threw a Node-version-dependent
 * `TypeError`); the router answers `false` for it, which a test here pins.
 *
 * The rest holds the pair to what it is for: the view has no way to write the store, the member tests (one shim call per member and the
 * TS post-steps it owes, in order), the member-surface guards and the source-shape check.
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings, InstallPlatform } from 'common/types'
import type { SideloadGameInfo } from 'common/types/sideload'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { walkStripped, type StrippedFile } from 'backend/testUtils/infoPortGate'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import { SideloadRouterGame } from '../sideloadRouterGame'
import { SideloadRouterLibrary } from '../sideloadRouterLibrary'
import { sideloadedStoreView } from '../sideloadedStoreView'

const APP = 'sideload-facade-windows'

interface Call {
  channel: string
  args: unknown[]
}

interface Managers {
  [runner: string]: {
    getListOfGames: () => unknown[]
    getGame?: (id: string) => { getGameInfo: () => { title: string } }
  }
}

/** A scripted Rust and a fake `sideloadedStore`: each channel answers its script entry (a value, a function of the args, or an Error). */
function rig(
  answers: Record<string, unknown> = {},
  games: SideloadGameInfo[] = [],
  libraryManagers: Managers = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = jest.fn(
    (channel: string, args: unknown[]): Promise<unknown> => {
      calls.push({ channel, args })
      const answer = answers[channel]
      if (answer instanceof Error) return Promise.reject(answer)
      return Promise.resolve(
        typeof answer === 'function'
          ? (answer as (a: unknown[]) => unknown)(args)
          : answer
      )
    }
  )
  const stored: Record<string, unknown> = { games }
  const settings = { wineVersion: { name: 'w' } } as unknown as GameSettings
  const deps = {
    requestRustInvoke,
    libraryManagers,
    stores: {
      sideload: {
        libraryStore: {
          get: (key: string, fallback: unknown) => stored[key] ?? fallback
        }
      }
    },
    gameConfigs: { get: () => ({ getSettings: async () => settings }) },
    paths: { userHome: '/home/u', appFolder: '/home/u/gamelib' },
    config: { getSettings: () => ({ defaultInstallPath: '/games' }) }
  } as unknown as ManagerDeps
  const of = (channel: string) => calls.filter((c) => c.channel === channel)
  return {
    deps,
    calls,
    of,
    stored,
    game: (appName: string = APP) => new SideloadRouterGame(appName, deps),
    library: () => new SideloadRouterLibrary(deps)
  }
}

const entry = (over: Partial<SideloadGameInfo> = {}): SideloadGameInfo => ({
  runner: 'sideload',
  app_name: APP,
  title: 'Facade Windows',
  art_cover: 'https://example.invalid/cover.png',
  art_square: 'https://example.invalid/square.png',
  install: {
    executable: '/games/Facade Windows/game.exe',
    platform: 'Windows',
    is_dlc: false
  },
  is_installed: true,
  canRunOffline: true,
  ...over
})

const run = (over: Record<string, unknown> = {}) => ({
  stdout: '',
  stderr: '',
  ...over
})

let logError: jest.SpyInstance
let logWarning: jest.SpyInstance
let logInfo: jest.SpyInstance
let removeShortcuts: jest.SpyInstance
let removeNonSteamGame: jest.SpyInstance

beforeEach(() => {
  logInfo = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
  logError = jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
  removeShortcuts = jest
    .spyOn(shortcuts, 'removeShortcuts')
    .mockResolvedValue(undefined)
  removeNonSteamGame = jest
    .spyOn(shortcuts, 'removeNonSteamGame')
    .mockResolvedValue(undefined)
  jest.replaceProperty(environment, 'isMac', false)
  jest.replaceProperty(environment, 'isWindows', false)
  jest.replaceProperty(environment, 'isLinux', false)
})

// ---- the facade replay ---------------------------------------------------------------------------------------------------

const FACADE_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-sideload',
  'tests',
  'fixtures',
  'golden',
  'facade'
)

interface FacadeGolden {
  case: string
  platform: 'darwin' | 'linux' | 'win32'
  call: { target: 'library' | 'game'; member: string; args: string[] }
  seed: { library: SideloadGameInfo[] }
  result: unknown
  logs: Array<{
    level: 'info' | 'warning' | 'error'
    prefix: unknown
    text: unknown
  }>
}

function readFacade(): { cases: FacadeGolden[]; floor: number } {
  const manifest = JSON.parse(
    readFileSync(join(FACADE_DIR, 'MANIFEST.json'), 'utf8')
  ) as { count: number; floor: number }
  const cases = readdirSync(FACADE_DIR)
    .filter(
      (n) => n.endsWith('.json') && n !== 'MANIFEST.json' && n !== 'deltas.json'
    )
    .sort()
    .map(
      (n) =>
        JSON.parse(readFileSync(join(FACADE_DIR, n), 'utf8')) as FacadeGolden
    )
  return { cases, floor: manifest.floor }
}

function replay(c: FacadeGolden): { result: unknown; logs: unknown[] } {
  const r = rig({}, c.seed.library)
  jest.replaceProperty(environment, 'isMac', c.platform === 'darwin')
  jest.replaceProperty(environment, 'isLinux', c.platform === 'linux')
  jest.replaceProperty(environment, 'isWindows', c.platform === 'win32')
  logInfo.mockClear()
  logWarning.mockClear()
  logError.mockClear()
  const [first] = c.call.args
  let result: unknown
  if (c.call.target === 'library') {
    result =
      c.call.member === 'getListOfGames'
        ? r.library().getListOfGames()
        : r.library().getGameInfo()
  } else {
    const game = r.library().getGame(first ?? '')
    result = c.call.member === 'isNative' ? game.isNative() : game.getGameInfo()
  }
  // The oracle recorded an absent prefix as `null`.
  const logs = [
    ...logInfo.mock.calls.map(([text, prefix]) => ({
      level: 'info',
      prefix: prefix ?? null,
      text
    })),
    ...logWarning.mock.calls.map(([text, prefix]) => ({
      level: 'warning',
      prefix: prefix ?? null,
      text
    })),
    ...logError.mock.calls.map(([text, prefix]) => ({
      level: 'error',
      prefix: prefix ?? null,
      text
    }))
  ]
  expect(r.calls).toEqual([])
  return { result: JSON.parse(JSON.stringify(result ?? null)) as unknown, logs }
}

describe('the tracer: the router answers what the TS manager recorded (golden/facade)', () => {
  const facade = readFacade()

  test('anti-vacuity: the facade golden is read at or above the MANIFEST floor', () => {
    assertAtOrAboveFloor(
      'sideloadRouter facade cases',
      facade.cases.length,
      facade.floor
    )
  })

  test('no recorded answer was changed by the crate (deltas.json is empty)', () => {
    const deltas = JSON.parse(
      readFileSync(join(FACADE_DIR, 'deltas.json'), 'utf8')
    ) as Record<string, unknown>
    expect(Object.keys(deltas)).toEqual([])
  })

  test.each(facade.cases.map((c) => [c.case, c] as const))('%s', (_id, c) => {
    const { result, logs } = replay(c)
    expect(result).toEqual(c.result)
    expect(logs).toEqual(c.logs)
  })

  test("the library's getGameInfo ignores its argument and warns, even for a title the store holds", () => {
    const r = rig({}, [entry()])
    expect(
      (r.library().getGameInfo as (...a: unknown[]) => SideloadGameInfo)(APP)
        .app_name
    ).toBe('')
    expect(logWarning).toHaveBeenCalledTimes(1)
  })

  test('a title the store does not hold answers an unknown platform, not a TypeError (the case the oracle could not record)', () => {
    const r = rig({}, [entry()])
    expect(r.game('nobody').getGameInfo()).toEqual({})
    expect(r.game('nobody').isNative()).toBe(false)
    jest.replaceProperty(environment, 'isWindows', true)
    expect(r.game('nobody').isNative()).toBe(false)
  })

  test('prints the compared count against the floor', () => {
    let compared = 0
    for (const c of facade.cases) {
      const { result, logs } = replay(c)
      expect({ result, logs }).toEqual({ result: c.result, logs: c.logs })
      compared++
    }
    assertAtOrAboveFloor(
      'sideloadRouter facade compared',
      compared,
      facade.floor
    )
    process.stdout.write(
      `facade golden: compared ${compared} floor ${facade.floor}\n`
    )
  })
})

// ---- the read-only view --------------------------------------------------------------------------------------------------

describe('sideloadedStoreView (Decision F): reads only', () => {
  test('answers the list and one entry, read from the store on every call', () => {
    const r = rig({}, [entry(), entry({ app_name: 'other', title: 'Other' })])
    const view = sideloadedStoreView(r.deps)
    expect(view.games().map((g) => g.app_name)).toEqual([APP, 'other'])
    expect(view.game('other')?.title).toBe('Other')
    expect(view.game('absent')).toBeUndefined()
    r.stored.games = []
    expect(view.games()).toEqual([])
  })

  test('has no setter, deleter or handle on the store (type and runtime)', () => {
    const view = sideloadedStoreView(rig().deps)
    // @ts-expect-error the view type has no `set`
    expect(view.set).toBeUndefined()
    // @ts-expect-error the view type has no `delete`
    expect(view.delete).toBeUndefined()
    // @ts-expect-error the view type has no `libraryStore`
    expect(view.libraryStore).toBeUndefined()
    expect(Object.keys(view).sort()).toEqual(['game', 'games'])
  })

  test('the store the routers are given is only ever read: a store with no `set` at all serves every read member', async () => {
    const r = rig({}, [entry()])
    r.library().getListOfGames()
    r.game().getGameInfo()
    r.game().isNative()
    await r.game().isGameAvailable()
    expect(r.calls).toEqual([])
  })
})

// ---- the Game members ----------------------------------------------------------------------------------------------------

/** Lets the fire-and-forget promise chains the router starts settle. */
const flush = () => new Promise<void>((resolve) => setImmediate(resolve))

describe('SideloadRouterGame: stop and uninstall', () => {
  // The census is the shell's: it builds `knownInstalls` and `knownTitles` from all five stores, so the router sends neither. The
  // shortcut and Steam removals are Rust's too (the crate runs them before it drops the entry), so none runs from here.
  const removal = {
    appName: APP,
    protectedRoots: expect.arrayContaining(['/home/u', '/games']) as unknown
  }

  test('stop is one sideload_stop call with the app name', async () => {
    const r = rig({ sideload_stop: null })
    await r.game().stop(false)
    expect(r.calls).toEqual([{ channel: 'sideload_stop', args: [APP] }])
  })

  test('a rejected stop is logged and never thrown', async () => {
    const r = rig({ sideload_stop: new Error('lost') })
    await expect(r.game().stop()).resolves.toBeUndefined()
    expect(logWarning).toHaveBeenCalledTimes(1)
  })

  test('uninstall sends sideload_uninstall once with the protected roots and no census, and removes nothing from TypeScript', async () => {
    const r = rig({ sideload_uninstall: run() }, [entry()])
    expect(await r.game().uninstall({ deleteFiles: true })).toEqual(run())
    expect(r.calls).toEqual([
      {
        channel: 'sideload_uninstall',
        args: [{ ...removal, deleteFiles: true }]
      }
    ])
    expect(r.calls[0]?.args[0]).not.toHaveProperty('knownInstalls')
    expect(r.calls[0]?.args[0]).not.toHaveProperty('knownTitles')
    expect(removeShortcuts).not.toHaveBeenCalled()
    expect(removeNonSteamGame).not.toHaveBeenCalled()
  })

  test('an unset deleteFiles is left out of the request, not sent as undefined', async () => {
    const r = rig({ sideload_uninstall: run() }, [entry()])
    await r.game().uninstall({})
    expect(r.calls[0]?.args[0]).toEqual(removal)
    expect(r.calls[0]?.args[0]).not.toHaveProperty('deleteFiles')
  })

  test.each([['refused'], ['failed']])(
    'a %s answer is the run, unchanged',
    async (flag) => {
      const r = rig(
        { sideload_uninstall: run({ [flag]: true, stderr: 'a-reason' }) },
        [entry()]
      )
      expect(await r.game().uninstall({})).toEqual({
        stdout: '',
        stderr: 'a-reason',
        [flag]: true
      })
    }
  )

  test('uninstall rejects with what the transport rejected with (no TS fallback)', async () => {
    const r = rig(
      { sideload_uninstall: new Error('sideload_uninstall:failed') },
      [entry()]
    )
    await expect(r.game().uninstall({})).rejects.toThrow(
      'sideload_uninstall:failed'
    )
  })
})

describe('SideloadRouterGame: the fixed members', () => {
  test('isGameAvailable: a browser game is, a file that exists is, nothing else is', async () => {
    const browser = entry({ install: { platform: 'Browser', is_dlc: false } })
    expect(await rig({}, [browser]).game().isGameAvailable()).toBe(true)
    const here = entry({ install: { executable: __filename, is_dlc: false } })
    expect(await rig({}, [here]).game().isGameAvailable()).toBe(true)
    const gone = entry({ install: { executable: '/no/such/file' } })
    expect(await rig({}, [gone]).game().isGameAvailable()).toBe(false)
    expect(await rig({}, []).game().isGameAvailable()).toBe(false)
  })

  test('the members a sideloaded game never had answer as the TS did and warn once', async () => {
    const r = rig()
    const g = r.game()
    expect('install' in g).toBe(false)
    expect('update' in g).toBe(false)
    expect(await g.moveInstall()).toEqual({ status: 'error' })
    expect(await g.repair()).toEqual(run())
    expect(await g.syncSaves()).toBe('')
    expect(await g.importGame()).toEqual(run())
    await g.forceUninstall()
    g.onInstallOrUpdateOutput()
    expect(logWarning).toHaveBeenCalledTimes(5)
    expect(r.calls).toEqual([])
  })

  test('launch is the funnel, not the router: it warns and answers false', async () => {
    const r = rig()
    expect(await r.game().launch({} as never)).toBe(false)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(r.calls).toEqual([])
  })

  test('isNative follows the TS rules per host and platform', () => {
    const cases: Array<[string, string, boolean]> = [
      ['Browser', 'darwin', true],
      ['Windows', 'win32', true],
      ['Windows', 'darwin', false],
      ['Mac', 'darwin', true],
      ['Mac', 'linux', false],
      ['linux', 'linux', true],
      ['Linux', 'linux', true],
      ['linux', 'darwin', false]
    ]
    for (const [platform, host, want] of cases) {
      jest.replaceProperty(environment, 'isMac', host === 'darwin')
      jest.replaceProperty(environment, 'isLinux', host === 'linux')
      jest.replaceProperty(environment, 'isWindows', host === 'win32')
      const r = rig({}, [
        entry({
          install: {
            platform: platform as InstallPlatform,
            is_dlc: false
          }
        })
      ])
      expect({ platform, host, got: r.game().isNative() }).toEqual({
        platform,
        host,
        got: want
      })
    }
  })
})

describe('SideloadRouterLibrary members', () => {
  test('getGame answers a router game and init sends nothing', async () => {
    const r = rig()
    expect(r.library().getGame('x')).toBeInstanceOf(SideloadRouterGame)
    await r.library().init()
    expect(r.calls).toEqual([])
  })

  test('getListOfGames reads the view; the other members are the TS fixed answers and each warns', async () => {
    const r = rig({}, [entry()])
    const l = r.library()
    expect(l.getListOfGames()).toEqual([entry()])
    expect(logWarning).not.toHaveBeenCalled()
    expect(await l.refresh()).toBeNull()
    expect(await l.listUpdateableGames()).toEqual([])
    expect(await l.getInstallInfo()).toBeUndefined()
    l.installState()
    expect(logWarning).toHaveBeenCalledTimes(4)
    expect(r.calls).toEqual([])
    await flush()
  })
})

// ---- the member-surface guard --------------------------------------------------------------------------------------------

const MEMBER_CALL =
  /(?:\blibrary|\blibraryManagers|\bmanagers\.library)(?:\.sideload|\[\s*['"]sideload['"]\s*\])\s*\??\.\s*([A-Za-z_$][\w$]*)/g

/**
 * Members the router lacks that a live caller still names, each removed by the plan that owns the
 * caller. Keyed `file#member`; a row must name the 92.3 plan that removes its caller.
 */
const PENDING_MEMBER_CALLERS: Readonly<Record<string, string>> = {}

/** `file#member` for every member of the sideload library manager a file calls that the router class lacks. */
function missingMembers(files: readonly StrippedFile[]): string[] {
  const served = new Set(
    Object.getOwnPropertyNames(SideloadRouterLibrary.prototype)
  )
  const missing = new Set<string>()
  for (const f of files) {
    for (const m of f.code.matchAll(MEMBER_CALL)) {
      const member = m[1] ?? ''
      if (!served.has(member)) missing.add(`${f.path}#${member}`)
    }
  }
  return [...missing].sort()
}

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
// 97.3-16: the walk read 389 files (anti-vacuity only; never lower it).
// 92.3-18: 389 -> 384. The plan deleted 11 files this walk counts (nile games, library, user, setup, constants, windowsPostInstall; umuGameId;
// runnerLaunchArgv; nileOracle harness, launchRig, scriptedRunner), so the walk reads 395 - 11 = 384; lowered by 5, under the 11 deleted.
// 92.3-19 deleted 9 more files this walk counts (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts`): it reads 375 now.
// 92.3-20 (2026-12-17): 375 -> 367, the 8 non-test files this plan deleted (see DEFAULT_MIN_BACKEND_FILES in meta/backendDiCeilings.cjs); measured 367.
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
// 324 -> 322 at 98.1-15 (2026-12-19): `testUtils/shortcutInputsOracle/harness.ts` and `sidecar/shortcutsResolvers.ts` deleted (the six shortcut channels are native); measured 322.
// 98.2-01 (2026-12-19): 322 -> 321, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 321.
const FILES_FLOOR = 321

describe('member-surface guard (T-92.1-17 shape)', () => {
  test('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'sideloadRouter member-surface files',
      backendWalk.count,
      FILES_FLOOR
    )
  })

  test('every member a `src/backend` file calls on the sideload library manager is a router member, bar the pending rows', () => {
    const missing = missingMembers(backendWalk.files).filter(
      (row) => !(row in PENDING_MEMBER_CALLERS)
    )
    expect(missing).toEqual([])
  })

  test('every pending row names the 92.3 plan that removes its caller, and still has a caller', () => {
    for (const [row, plan] of Object.entries(PENDING_MEMBER_CALLERS)) {
      expect(plan).toMatch(/^92\.3-\d\d$/)
      expect(missingMembers(backendWalk.files)).toContain(row)
    }
  })

  test('the detector sees a planted call to a member the router lacks, in both spellings', () => {
    const plant = (path: string, code: string): StrippedFile => ({
      path,
      raw: code,
      code
    })
    expect(
      missingMembers([
        plant(
          'src/backend/planted.ts',
          "deps.managers.library.sideload.runRunnerCommand({})\ndeps.libraryManagers['sideload'].addNewApp(x)\nlibraryManagers.sideload.getGameInfo('a')"
        )
      ])
    ).toEqual([
      'src/backend/planted.ts#addNewApp',
      'src/backend/planted.ts#runRunnerCommand'
    ])
  })
})

// ---- the source shape ----------------------------------------------------------------------------------------------------

describe('source shape (the router holds no state and never writes the store)', () => {
  const routerFiles = walkStripped(
    ['src/backend/storeManagers/sideload/router'],
    { ext: /\.ts$/ }
  ).files

  test('anti-vacuity: the three router files were scanned', () => {
    expect(routerFiles.map((f) => f.path).sort()).toEqual([
      'src/backend/storeManagers/sideload/router/sideloadRouterGame.ts',
      'src/backend/storeManagers/sideload/router/sideloadRouterLibrary.ts',
      'src/backend/storeManagers/sideload/router/sideloadedStoreView.ts'
    ])
  })

  test('no file has a module-level let, setTimeout, setInterval or new Map(', () => {
    for (const f of routerFiles) {
      expect({ file: f.path, hit: /^let\s/m.test(f.code) }).toEqual({
        file: f.path,
        hit: false
      })
      expect(f.code).not.toMatch(/\bsetTimeout\b/)
      expect(f.code).not.toMatch(/\bsetInterval\b/)
      expect(f.code).not.toMatch(/new Map\(/)
    }
  })

  test('no file writes the store or imports the TS manager, a store module or a process spawner', () => {
    for (const f of routerFiles) {
      expect(f.code).not.toMatch(/\.(set|delete|clear)\(/)
      expect(f.code).not.toMatch(
        /sideload\/(games|library|stores)['/]|child_process|spawn/
      )
      expect(f.code).not.toMatch(/rustSafety|guardedRemoveTree|rmSync|rm\(/)
    }
  })

  test('the source-shape detector sees a planted store write and a module-level let', () => {
    expect(/\.(set|delete|clear)\(/.test("store.set('games', [])")).toBe(true)
    expect(/^let\s/m.test('const a = 1\nlet cache\n')).toBe(true)
  })
})
