/**
 * The Epic router pair (Phase 91.2, 91.2-11, D-42 wave G): `LegendaryRouterGame` and `LegendaryRouterLibrary`. Rust is a scripted
 * `requestRustInvoke` answering by channel; the library is a real mirror seeded the way Rust's snapshot seeds it; the cross-store
 * utils the router calls after a Rust op are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * Three more checks hold the pair to what it is for: the member-surface guard (every member the rest of the backend calls on the
 * Epic library manager is a router member, so the one construction cast in `storeManagers/index.ts` cannot hide a missing one), and
 * the source-shape check (nothing in either file two members could share).
 */
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import {
  RUST_LEGENDARY_FORCE_UNINSTALL,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_REFRESH_INSTALLED,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_UNINSTALL
} from 'common/types/sidecarTransport'
import { legendaryGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { walkStripped, type StrippedFile } from 'backend/testUtils/infoPortGate'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import * as launchRunner from 'backend/launchrust/runner'
import * as launchEngineStep from 'backend/launchEngineStep'
import * as backendUtils from 'backend/utils'
import { createLegendaryRuntime } from '../../legendaryRuntime'
import { LegendaryRouterGame } from '../legendaryRouterGame'
import { LegendaryRouterLibrary } from '../legendaryRouterLibrary'

const APP = 'Fortnite'

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or an Error to reject with). */
function rig(
  answers: Record<string, unknown> = {},
  libraryManagers: Record<string, { getListOfGames: () => unknown[] }> = {}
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
  const legendaryRuntime = createLegendaryRuntime()
  const settings = { wineVersion: { name: 'w' } } as unknown as GameSettings
  const aborts = { create: jest.fn(), delete: jest.fn() }
  const deps = {
    requestRustInvoke,
    legendaryRuntime,
    libraryManagers,
    aborts,
    sendFrontendMessage: jest.fn(),
    gameConfigs: { get: () => ({ getSettings: async () => settings }) }
  } as unknown as ManagerDeps
  const of = (channel: string) => calls.filter((c) => c.channel === channel)
  return {
    deps,
    calls,
    of,
    aborts,
    mirror: legendaryRuntime.mirror,
    game: (appName = APP) => new LegendaryRouterGame(appName, deps),
    library: () => new LegendaryRouterLibrary(deps)
  }
}

/** Seeds the mirror as Rust's boot snapshot does. */
function seed(
  mirror: ReturnType<typeof rig>['mirror'],
  games: ReturnType<typeof legendaryGameInfoFixture>[],
  allGames = games.map((g) => g.app_name)
) {
  mirror.applySnapshot({ rev: 1, games, installed: [], allGames })
}

const run = (over: Record<string, unknown> = {}) => ({
  stdout: '',
  stderr: '',
  ...over
})

let removeShortcuts: jest.SpyInstance
let removeNonSteamGame: jest.SpyInstance
let addShortcuts: jest.SpyInstance
let logError: jest.SpyInstance
let logWarning: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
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
  addShortcuts = jest
    .spyOn(shortcuts, 'addShortcuts')
    .mockResolvedValue(undefined)
  jest.replaceProperty(environment, 'isMac', false)
  jest.replaceProperty(environment, 'isWindows', false)
})

describe('the tracer: an uninstall and a game-info read', () => {
  test('uninstall sends legendary_uninstall once, then removes the shortcuts and the Steam entry', async () => {
    const r = rig({ [RUST_LEGENDARY_UNINSTALL]: run() })
    seed(r.mirror, [legendaryGameInfoFixture({ app_name: APP })])
    await r.game().uninstall({})
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_UNINSTALL, args: [{ appName: APP }] }
    ])
    expect(removeShortcuts).toHaveBeenCalledTimes(1)
    expect(removeNonSteamGame).toHaveBeenCalledTimes(1)
  })

  test('a title the mirror never held still gets both post-steps', async () => {
    const r = rig({ [RUST_LEGENDARY_UNINSTALL]: run() })
    await r.game('NeverLoaded').uninstall({})
    expect(r.of(RUST_LEGENDARY_UNINSTALL)).toHaveLength(1)
    expect(removeShortcuts).toHaveBeenCalledTimes(1)
    expect(removeNonSteamGame).toHaveBeenCalledTimes(1)
  })

  test('a mirror hit answers the mirror entry; a miss answers the sentinel and logs the existing line once', () => {
    const r = rig()
    const entry = legendaryGameInfoFixture({ app_name: APP, title: 'Hit' })
    seed(r.mirror, [entry])
    expect(r.game().getGameInfo()).toEqual(entry)
    expect(logError).not.toHaveBeenCalled()

    expect(r.game('Missing').getGameInfo()).toEqual({
      app_name: '',
      runner: 'legendary',
      art_cover: '',
      art_square: '',
      install: {},
      is_installed: false,
      title: '',
      canRunOffline: false
    })
    expect(logError).toHaveBeenCalledTimes(1)
    expect(logError.mock.calls[0][0]).toEqual([
      'Could not get game info for',
      'Missing,',
      'returning empty object. Something is probably gonna go wrong soon'
    ])
  })
})

describe('LegendaryRouterGame members', () => {
  test('uninstall keeps the post-steps off for a failed or an aborted run and returns the run', async () => {
    const failed = rig({ [RUST_LEGENDARY_UNINSTALL]: run({ error: 'boom' }) })
    expect(await failed.game().uninstall({})).toMatchObject({ error: 'boom' })
    const aborted = rig({ [RUST_LEGENDARY_UNINSTALL]: run({ abort: true }) })
    expect(await aborted.game().uninstall({})).toMatchObject({ abort: true })
    expect(removeShortcuts).not.toHaveBeenCalled()
    expect(removeNonSteamGame).not.toHaveBeenCalled()
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('uninstall rejects with what the transport rejected with (no TS fallback)', async () => {
    const r = rig({ [RUST_LEGENDARY_UNINSTALL]: new Error('not-ready') })
    await expect(r.game().uninstall({})).rejects.toThrow('not-ready')
    expect(removeShortcuts).not.toHaveBeenCalled()
  })

  test('forceUninstall sends legendary_force_uninstall and logs a failure instead of rejecting', async () => {
    const r = rig({ [RUST_LEGENDARY_FORCE_UNINSTALL]: null })
    await r.game().forceUninstall()
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_FORCE_UNINSTALL, args: [{ appName: APP }] }
    ])
    const bad = rig({ [RUST_LEGENDARY_FORCE_UNINSTALL]: new Error('x') })
    await expect(bad.game().forceUninstall()).resolves.toBeUndefined()
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('repair sends legendary_repair and answers the run, logging its error', async () => {
    const r = rig({ [RUST_LEGENDARY_REPAIR]: run({ error: 'nope' }) })
    expect(await r.game().repair()).toMatchObject({ error: 'nope' })
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_REPAIR, args: [{ appName: APP }] }
    ])
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('importGame sends legendary_import and adds shortcuts only when the import answered no error', async () => {
    const ok = rig({ [RUST_LEGENDARY_IMPORT]: run() })
    await ok.game().importGame('/games/f', 'Windows')
    expect(ok.calls).toEqual([
      {
        channel: RUST_LEGENDARY_IMPORT,
        args: [{ appName: APP, folderPath: '/games/f', platform: 'Windows' }]
      }
    ])
    expect(addShortcuts).toHaveBeenCalledTimes(1)

    addShortcuts.mockClear()
    const failed = rig({
      [RUST_LEGENDARY_IMPORT]: run({ error: 'ERROR: bad' })
    })
    const res = await failed.game().importGame('/games/f', 'Windows')
    expect(res.error).toBe('ERROR: bad')
    expect(addShortcuts).not.toHaveBeenCalled()
  })

  test('moveInstall sends legendary_move_install and maps the status', async () => {
    const r = rig({ [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'done' } })
    expect(await r.game().moveInstall('/new')).toEqual({ status: 'done' })
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_MOVE_INSTALL,
        args: [{ appName: APP, newInstallPath: '/new' }]
      }
    ])
    const bad = rig({
      [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'error', error: 'disk' }
    })
    expect(await bad.game().moveInstall('/new')).toEqual({
      status: 'error',
      error: 'disk'
    })
  })

  test('the move sends no census: the shell builds it from all five stores (92.3-13, T-92.3-38)', async () => {
    // A manager that cannot list changes nothing: the router no longer reads the library managers for a census.
    const broken = {
      gog: {
        getListOfGames: (): never => {
          throw new Error('no list')
        }
      }
    }
    const r = rig({ [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'done' } }, broken)
    await r.game().moveInstall('/new')
    expect(r.calls[0]?.args).toEqual([{ appName: APP, newInstallPath: '/new' }])
  })

  test('syncSaves sends legendary_sync_saves and answers what legendary printed', async () => {
    const r = rig({ [RUST_LEGENDARY_SYNC_SAVES]: 'synced' })
    expect(await r.game().syncSaves('--skip-upload', '/saves')).toBe('synced')
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_SYNC_SAVES,
        args: [{ appName: APP, arg: '--skip-upload', path: '/saves' }]
      }
    ])
  })

  // Phase 98 (98-12): `getExtraInfo` left the router with the native `getExtraInfo` channel (no TS caller was left).

  test('has no install or update member: the Rust download queue runs both (93-21)', () => {
    const g = rig().game()
    for (const member of ['install', 'update']) {
      expect({ member, present: member in g }).toEqual({
        member,
        present: false
      })
    }
  })

  test('launch logs one warning and answers false', async () => {
    const r = rig()
    expect(await r.game().launch(undefined as never)).toBe(false)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(r.calls).toEqual([])
  })

  test('onInstallOrUpdateOutput logs a warning', () => {
    rig().game().onInstallOrUpdateOutput('installing', 'x', 1)
    expect(logWarning).toHaveBeenCalledTimes(1)
  })

  test('isNative: a Windows host is true; macOS with a Mac install is true; macOS with a Windows install is false', () => {
    const entry = (platform: string) =>
      legendaryGameInfoFixture({
        app_name: APP,
        install: { platform } as never
      })

    jest.replaceProperty(environment, 'isWindows', true)
    const win = rig()
    seed(win.mirror, [entry('Windows')])
    expect(win.game().isNative()).toBe(true)

    jest.replaceProperty(environment, 'isWindows', false)
    jest.replaceProperty(environment, 'isMac', true)
    const mac = rig()
    seed(mac.mirror, [entry('Mac')])
    expect(mac.game().isNative()).toBe(true)
    const crossover = rig()
    seed(crossover.mirror, [entry('Windows')])
    expect(crossover.game().isNative()).toBe(false)
  })

  test('isGameAvailable reads the mirror entry and the install folder', async () => {
    const r = rig()
    seed(r.mirror, [
      legendaryGameInfoFixture({
        app_name: APP,
        is_installed: true,
        install: { install_path: __dirname }
      }),
      legendaryGameInfoFixture({
        app_name: 'Gone',
        is_installed: true,
        install: { install_path: '/definitely/not/here' }
      }),
      legendaryGameInfoFixture({ app_name: 'Not', is_installed: false })
    ])
    expect(await r.game().isGameAvailable()).toBe(true)
    expect(await r.game('Gone').isGameAvailable()).toBe(false)
    expect(await r.game('Not').isGameAvailable()).toBe(false)
    expect(await r.game('Unknown').isGameAvailable()).toBe(false)
  })

  test('stop ends the tracked run and shuts Wine down for a title that is not native', async () => {
    const kill = jest.spyOn(launchRunner, 'trackedKill').mockResolvedValue(null)
    jest
      .spyOn(launchEngineStep, 'launchSettingsFor')
      .mockResolvedValue({} as never)
    const shutdown = jest
      .spyOn(backendUtils, 'shutdownWine')
      .mockResolvedValue(undefined as never)
    const r = rig()
    seed(r.mirror, [legendaryGameInfoFixture({ app_name: APP })])
    await r.game().stop()
    expect(kill).toHaveBeenCalledWith(expect.anything(), {
      runner: 'legendary',
      key: APP
    })
    expect(shutdown).toHaveBeenCalledTimes(1)
    shutdown.mockClear()
    await r.game().stop(false)
    expect(shutdown).not.toHaveBeenCalled()
  })

  test('getSettings answers the per-game config', async () => {
    const r = rig()
    expect(await r.game().getSettings()).toEqual({ wineVersion: { name: 'w' } })
  })
})

describe('LegendaryRouterLibrary members', () => {
  test('getGame answers a LegendaryRouterGame for the app', () => {
    const game = rig().library().getGame(APP)
    expect(game).toBeInstanceOf(LegendaryRouterGame)
    expect(game.appName).toBe(APP)
  })

  test('init is a no-op and sends nothing to Rust', async () => {
    const r = rig()
    await r.library().init()
    expect(r.calls).toEqual([])
  })

  test('getGameInfo, getListOfGames and hasGame read the mirror', () => {
    const r = rig()
    const a = legendaryGameInfoFixture({ app_name: 'A' })
    const b = legendaryGameInfoFixture({ app_name: 'B' })
    seed(r.mirror, [a, b], ['A', 'B', 'C'])
    const library = r.library()
    expect(library.getGameInfo('A')).toEqual(a)
    expect(library.getGameInfo('Z')).toBeUndefined()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(library.getListOfGames()).toEqual([a, b])
    expect(library.hasGame('C')).toBe(true)
    expect(library.hasGame('Z')).toBe(false)
    expect(r.calls).toEqual([])
  })

  test('refresh sends legendary_refresh and answers the empty run result', async () => {
    const r = rig({ [RUST_LEGENDARY_REFRESH]: run() })
    expect(await r.library().refresh()).toEqual(run())
    expect(r.calls).toEqual([{ channel: RUST_LEGENDARY_REFRESH, args: [] }])
  })

  test('refreshInstalled sends legendary_refresh_installed and rejects when Rust does', async () => {
    const r = rig({ [RUST_LEGENDARY_REFRESH_INSTALLED]: null })
    await r.library().refreshInstalled()
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_REFRESH_INSTALLED, args: [] }
    ])
    const bad = rig({ [RUST_LEGENDARY_REFRESH_INSTALLED]: new Error('x') })
    await expect(bad.library().refreshInstalled()).rejects.toThrow('x')
  })

  // Phase 98 (98-12): `getLaunchOptions`, `changeGameInstallPath` and `changeVersionPinnedStatus` left the router with the native
  // `getLaunchOptions`, `changeInstallPath` and `changeGameVersionPinnedStatus` channels (no TS caller was left).
  test('getInstallInfo and listUpdateableGames send their channels', async () => {
    const info = { manifest: {}, game: {} }
    const r = rig({
      [RUST_LEGENDARY_GET_INSTALL_INFO]: info,
      [RUST_LEGENDARY_LIST_UPDATEABLE]: ['A']
    })
    const library = r.library()
    expect(await library.getInstallInfo(APP, 'Windows')).toBe(info)
    expect(await library.listUpdateableGames()).toEqual(['A'])
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_GET_INSTALL_INFO,
        args: [{ appName: APP, installPlatform: 'Windows' }]
      },
      { channel: RUST_LEGENDARY_LIST_UPDATEABLE, args: [] }
    ])
  })

  test('installState does nothing and sends nothing', () => {
    const r = rig()
    r.library().installState(APP, false)
    expect(logWarning).not.toHaveBeenCalled()
    expect(r.calls).toEqual([])
  })
})

// ---- the member-surface guard --------------------------------------------------------------------------------------------

const MEMBER_CALL =
  /(?:\blibrary|\blibraryManagers|\bmanagers\.library)(?:\.legendary|\[\s*['"]legendary['"]\s*\])\s*\??\.\s*([A-Za-z_$][\w$]*)/g

/** `file#member` for every member of the Epic library manager any file under `src/backend` calls that the router class lacks (the old island, and the exclusion list that skipped it, are gone, 91.2-14). */
function missingMembers(files: readonly StrippedFile[]): string[] {
  const served = new Set(
    Object.getOwnPropertyNames(LegendaryRouterLibrary.prototype)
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
// 97.3-14: 400 -> 390; the DRM / overlay / bridge-runtime closure left 393 scanned files (anti-vacuity only).
// 97.3-16: 390 -> 389 (engineSync.ts, selectionView.ts, offlineRefusal.ts and their tests deleted; measured 389).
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

describe('member-surface guard (T-91.2-24)', () => {
  test('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'legendaryRouter member-surface files',
      backendWalk.count,
      FILES_FLOOR
    )
  })

  test('every member any `src/backend` file calls on the Epic library manager is a router member', () => {
    expect(missingMembers(backendWalk.files)).toEqual([])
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
          "deps.managers.library.legendary.runRunnerCommand({})\ndeps.libraryManagers['legendary'].commandToArgsArray(x)\nlibraryManagers.legendary.getGameInfo('a')"
        )
      ])
    ).toEqual([
      'src/backend/planted.ts#commandToArgsArray',
      'src/backend/planted.ts#runRunnerCommand'
    ])
    // No path is exempt any more: a call from where the old island lived is reported like any other.
    expect(
      missingMembers([
        plant(
          'src/backend/storeManagers/legendary/games.ts',
          'this.deps.libraryManagers.legendary.runRunnerCommand({})'
        )
      ])
    ).toEqual(['src/backend/storeManagers/legendary/games.ts#runRunnerCommand'])
  })
})

// ---- the source shape -----------------------------------------------------------------------------------------------------

describe('source shape (the router holds no state, so two members on one title share nothing)', () => {
  const routerFiles = walkStripped(
    ['src/backend/storeManagers/legendary/router'],
    { ext: /\.ts$/ }
  ).files

  test('anti-vacuity: both router files were scanned', () => {
    expect(routerFiles.map((f) => f.path).sort()).toEqual([
      'src/backend/storeManagers/legendary/router/legendaryRouterGame.ts',
      'src/backend/storeManagers/legendary/router/legendaryRouterLibrary.ts'
    ])
  })

  test('neither file has a module-level let, setTimeout, setInterval or new Map(', () => {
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

  test('neither file imports the old island', () => {
    for (const f of routerFiles) {
      expect(f.code).not.toMatch(
        /legendary\/(games|library|user|setup|eos_overlay|commands)['/]/
      )
    }
  })

  test('the source-shape detector sees a planted module-level let and a Map', () => {
    expect(/^let\s/m.test('const a = 1\nlet cache\n')).toBe(true)
    expect(/new Map\(/.test('const m = new Map()')).toBe(true)
  })
})
