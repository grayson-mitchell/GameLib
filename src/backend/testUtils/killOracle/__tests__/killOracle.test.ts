/**
 * The recorder of the Phase 98.3 `kill` goldens (98.3-09): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected or spied. `GAMELIB_WRITE_KILL_GOLDEN=1` writes the goldens, a plain run compares.
 */
import * as logger from 'backend/logger'
import * as environment from 'backend/constants/environment'
import { kill, type GameDetailsDeps } from 'backend/gamedetails/dispatch'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import { GogRouterGame } from 'backend/storeManagers/gog/router/gogRouterGame'
import { LegendaryRouterGame } from 'backend/storeManagers/legendary/router/legendaryRouterGame'
import { NileRouterGame } from 'backend/storeManagers/nile/router/nileRouterGame'
import { SideloadRouterGame } from 'backend/storeManagers/sideload/router/sideloadRouterGame'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import {
  answerCall,
  FAMILY,
  goldenOptions,
  messageOf,
  plain,
  type Answer,
  type CaseSpec,
  type Golden
} from '../harness'

const FLOOR = 36

const APP_IDS = {
  gog: '1207658930',
  legendary: 'Quail',
  nile: 'amzn1.adg.product.oracle',
  sideload: 'sideload-app',
  steam: '730'
} as const

const OK: Answer = { reply: null }

const BOTTLE: Answer = {
  reply: {
    wineCrossoverBottle: 'Oracle Bottle',
    winePrefix: '/prefix',
    wineVersion: {
      type: 'crossover',
      name: 'CrossOver',
      bin: '/cx/bin/wine',
      wineserver: '/cx/bin/wineserver'
    }
  }
}
const WINESERVER: Answer = {
  reply: {
    wineCrossoverBottle: '',
    winePrefix: '/prefix',
    wineVersion: {
      type: 'wine',
      name: 'Wine',
      bin: '/w/wine',
      wineserver: '/w/wineserver'
    }
  }
}
const WINEBOOT: Answer = {
  reply: {
    wineCrossoverBottle: '',
    winePrefix: '/prefix',
    wineVersion: { type: 'proton', name: 'Proton', bin: '/p/proton' }
  }
}
const EXITED: Answer = { reply: { stdout: '', stderr: '' } }
const TIMED_OUT: Answer = {
  reply: { stdout: '', stderr: '', timedOut: true }
}

const IDLE: Answer = { reply: { installs: [] } }
const DELEGATED: Answer = {
  reply: {
    installs: [{ appId: APP_IDS.steam, delegatedToSteamClient: true }]
  }
}
const CONTINUE: Answer = { reply: { stopped: null } }
const NO_SESSION: Answer = { reply: { stopped: false } }
const AFTER: Answer = {
  reply: { outcome: { kind: 'no-folder' }, doneSent: false }
}
const STEAM_AFTER: Omit<CaseSpec, 'name'> = {
  runner: 'steam',
  pollStatus: IDLE,
  beforeBridge: CONTINUE,
  sessionStop: NO_SESSION,
  afterBridge: AFTER
}

const gameStores = ['gog', 'legendary'] as const

/** GOG and Legendary: native, then each branch of the wine shutdown, then each failure. */
const gameStoreCases: CaseSpec[] = gameStores.flatMap((runner) => {
  const mac = runner === 'gog' ? 'osx' : 'Mac'
  const wine: Omit<CaseSpec, 'name'> = {
    runner,
    installPlatform: 'windows',
    trackedKill: OK
  }
  return [
    {
      name: `${runner}--native-mac`,
      runner,
      installPlatform: mac,
      trackedKill: OK
    },
    {
      name: `${runner}--native-windows-host`,
      runner,
      host: 'win32' as const,
      installPlatform: 'windows',
      trackedKill: OK
    },
    {
      ...wine,
      name: `${runner}--wine-bottle`,
      launchSettings: BOTTLE,
      bottleKill: { reply: true }
    },
    {
      ...wine,
      name: `${runner}--wine-bottle-not-exited`,
      launchSettings: BOTTLE,
      bottleKill: { reply: false }
    },
    {
      ...wine,
      name: `${runner}--wine-bottle-rejected`,
      launchSettings: BOTTLE,
      bottleKill: { reject: 'engine_bottle_kill_wineserver:bad-args' }
    },
    {
      ...wine,
      name: `${runner}--wineserver`,
      launchSettings: WINESERVER,
      wineserver: EXITED
    },
    {
      ...wine,
      name: `${runner}--wineserver-timed-out`,
      host: 'linux' as const,
      launchSettings: WINESERVER,
      wineserver: TIMED_OUT
    },
    {
      ...wine,
      name: `${runner}--wineboot`,
      launchSettings: WINEBOOT,
      wineboot: EXITED
    },
    {
      ...wine,
      name: `${runner}--tracked-kill-fails`,
      trackedKill: { reject: 'launch_tracked_kill:timeout' },
      launchSettings: WINESERVER,
      wineserver: EXITED
    },
    {
      ...wine,
      name: `${runner}--settings-fail`,
      launchSettings: { reject: 'engine_launch_settings_get:failed' }
    }
  ]
})

const CASES: CaseSpec[] = [
  ...gameStoreCases,
  {
    name: 'gog--abort-found',
    runner: 'gog',
    installPlatform: 'osx',
    abortFound: true,
    trackedKill: OK
  },
  { name: 'nile--success', runner: 'nile', nileStop: OK, nileStopGame: OK },
  {
    name: 'nile--stop-fails',
    runner: 'nile',
    nileStop: { reject: 'nile_stop:timeout' },
    nileStopGame: OK
  },
  {
    name: 'nile--stop-game-fails',
    runner: 'nile',
    nileStop: OK,
    nileStopGame: { reject: 'nile_stop_game:panic' }
  },
  {
    name: 'nile--both-fail',
    runner: 'nile',
    nileStop: { reject: 'nile_stop:shutdown' },
    nileStopGame: { reject: 'nile_stop_game:shutdown' }
  },
  { name: 'sideload--success', runner: 'sideload', sideloadStop: OK },
  {
    name: 'sideload--fails',
    runner: 'sideload',
    sideloadStop: { reject: 'sideload_stop:panic' }
  },
  {
    name: 'steam--install-aborted',
    runner: 'steam',
    pollStatus: IDLE,
    beforeBridge: { reply: { stopped: 'install-aborted' } }
  },
  {
    name: 'steam--direct-killed',
    runner: 'steam',
    pollStatus: IDLE,
    beforeBridge: { reply: { stopped: 'direct-killed' } }
  },
  {
    name: 'steam--delegated-install',
    runner: 'steam',
    pollStatus: DELEGATED,
    beforeBridge: { reply: { stopped: 'delegated-cancelled' } }
  },
  {
    name: 'steam--session-stopped',
    runner: 'steam',
    pollStatus: IDLE,
    beforeBridge: CONTINUE,
    sessionStop: { reply: { stopped: true } }
  },
  { ...STEAM_AFTER, name: 'steam--after-bridge' },
  {
    ...STEAM_AFTER,
    name: 'steam--session-stop-rejected',
    sessionStop: { reject: 'steambridge_session_stop:not-ready' }
  },
  {
    ...STEAM_AFTER,
    name: 'steam--probe-fails',
    pollStatus: { reject: 'steampoll_status:not-ready' }
  },
  { ...STEAM_AFTER, name: 'steam--abort-found', abortFound: true },
  {
    name: 'steam--stop-unavailable',
    runner: 'steam',
    pollStatus: IDLE,
    beforeBridge: { reject: 'steamlaunch_stop:not-ready' }
  }
]

/** Runs `spec` through the real dispatcher and the runner's real `stop`, recording every call in order. */
async function record(spec: CaseSpec): Promise<Golden> {
  const effects: Record<string, unknown>[] = []
  const appName = APP_IDS[spec.runner]
  const host = spec.host ?? 'darwin'

  const line = (level: string) => (message: unknown, prefix?: unknown) => {
    const parts = Array.isArray(message) ? message : [message]
    effects.push({
      log: {
        level,
        prefix: String(prefix),
        message: parts.map((part) => messageOf(part)).join(' ')
      }
    })
  }
  const spies = [
    jest
      .spyOn(logger, 'logInfo')
      .mockImplementation(line('info') as typeof logger.logInfo),
    jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(line('warning') as typeof logger.logWarning),
    jest
      .spyOn(logger, 'logError')
      .mockImplementation(line('error') as typeof logger.logError),
    jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
  ]
  const hostFlags = [
    jest.replaceProperty(environment, 'isMac', host === 'darwin'),
    jest.replaceProperty(environment, 'isLinux', host === 'linux'),
    jest.replaceProperty(environment, 'isWindows', host === 'win32')
  ]

  try {
    const requestRustInvoke = ((channel: string, args: unknown[]) => {
      const effect = { rust: channel, args: plain(args) }
      switch (channel) {
        case 'steampoll_status':
          return answerCall(effects, effect, spec.pollStatus)
        case 'steamlaunch_stop': {
          const { phase } = args[0] as { phase: string }
          return answerCall(
            effects,
            effect,
            phase === 'before-bridge' ? spec.beforeBridge : spec.afterBridge
          )
        }
        case 'steambridge_session_stop':
          return answerCall(effects, effect, spec.sessionStop)
        case 'launch_tracked_kill':
          return answerCall(effects, effect, spec.trackedKill)
        case 'engine_launch_settings_get':
          return answerCall(effects, effect, spec.launchSettings)
        case 'engine_bottle_kill_wineserver':
          return answerCall(effects, effect, spec.bottleKill)
        case 'nile_stop':
          return answerCall(effects, effect, spec.nileStop)
        case 'nile_stop_game':
          return answerCall(effects, effect, spec.nileStopGame)
        case 'sideload_stop':
          return answerCall(effects, effect, spec.sideloadStop)
        default:
          return answerCall(effects, effect, undefined)
      }
    }) as unknown as ManagerDeps['requestRustInvoke']

    const aborts = createTestAbortRegistry()
    const recordedAborts = {
      ...aborts,
      call: (...[id, opts]: Parameters<typeof aborts.call>) => {
        effects.push({
          abort: id,
          ifMissing: opts?.ifMissing ?? 'error',
          found: spec.abortFound === true
        })
        aborts.call(id, opts)
      }
    }
    if (spec.abortFound) aborts.create(appName)

    const routerDeps = createTestManagerDeps({
      aborts: recordedAborts,
      requestRustInvoke,
      spawnAsync: ((
        command: string,
        args: string[],
        options: { env: Record<string, string>; timeout: number }
      ) =>
        answerCall(
          effects,
          {
            spawn: command,
            args,
            env: options.env,
            timeout: options.timeout
          },
          spec.wineserver
        )) as unknown as ManagerDeps['spawnAsync'],
      commandRunner: {
        runWineCommand: (run: {
          commandParts: string[]
          wait: boolean
          protonVerb: string
        }) =>
          answerCall(
            effects,
            {
              wine: run.commandParts,
              wait: run.wait,
              protonVerb: run.protonVerb
            },
            spec.wineboot
          )
      } as unknown as ManagerDeps['commandRunner'],
      gameConfigs: {
        get: () => ({ getSettings: async () => ({}) as GameSettings })
      } as unknown as ManagerDeps['gameConfigs']
    })
    const router = {
      gog: () => new GogRouterGame(appName, routerDeps),
      legendary: () => new LegendaryRouterGame(appName, routerDeps),
      nile: () => new NileRouterGame(appName, routerDeps),
      sideload: () => new SideloadRouterGame(appName, routerDeps),
      steam: () => new SteamRouterGame(appName, routerDeps)
    }[spec.runner]()

    let native: boolean | null = null
    if (spec.runner === 'gog' || spec.runner === 'legendary') {
      const game = router as GogRouterGame | LegendaryRouterGame
      jest.spyOn(game, 'getGameInfo').mockReturnValue({
        runner: spec.runner,
        app_name: appName,
        install: { platform: spec.installPlatform }
      } as never)
      native = game.isNative()
    }

    const deps = {
      aborts: recordedAborts,
      requestRustInvoke,
      managers: {
        library: { [spec.runner]: { getGame: () => router } }
      }
    } as unknown as GameDetailsDeps

    let settle: Golden['settle'] = 'resolved'
    try {
      await kill(deps, appName, spec.runner)
    } catch (error) {
      settle = { rejected: messageOf(error) }
    }

    return {
      case: spec.name,
      input: {
        appName,
        runner: spec.runner,
        host,
        native,
        abortFound: spec.abortFound === true
      },
      effects,
      settle
    }
  } finally {
    for (const flag of hostFlags) flag.restore()
    for (const spy of spies) spy.mockRestore()
  }
}

describe('the kill goldens', () => {
  const ids = CASES.map((spec) => spec.name)

  it('holds every case the recorder has', () => {
    syncManifest(FAMILY, ids, FLOOR, goldenOptions())
    assertManifest(FAMILY, ids, FLOOR, goldenOptions())
    expectEmptyCasesToFail(FAMILY, FLOOR, goldenOptions())
  })

  it.each(CASES)('$name', async (spec) => {
    writeOrCompareGolden(FAMILY, spec.name, await record(spec), goldenOptions())
  })
})
