/**
 * The recorder of the Phase 98.3 `repair` goldens (98.3-08): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected or spied. `GAMELIB_WRITE_REPAIR_GOLDEN=1` writes the goldens, a plain run compares.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import i18next from 'i18next'
import * as logger from 'backend/logger'
import { repair, type GameDetailsDeps } from 'backend/gamedetails/dispatch'
import * as bridgeDriver from 'backend/storeManagers/steam/bridgeMaintenanceDriver'
import { getBottleSteamappsDir } from 'backend/storeManagers/steam/bottle'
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
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import type { ManagerDeps } from 'backend/services/types'
import type { ExecResult } from 'common/types'
import {
  answerCall,
  FAMILY,
  goldenOptions,
  messageOf,
  plain,
  type CaseSpec,
  type Golden
} from '../harness'

const TITLE = 'Oracle Game'
const FLOOR = 28

const APP_IDS = {
  gog: '1207658930',
  legendary: 'Quail',
  nile: 'amzn1.adg.product.oracle',
  sideload: 'sideload-app',
  steam: '730'
} as const

const OK = { stdout: 'verified', stderr: '' }
const ERROR = { stdout: '', stderr: 'broken', error: 'the run failed' }
const ABORT = { stdout: '', stderr: '', abort: true }
const ACF = { steamappsDir: '/steam/steamapps', buildid: '1', stateFlags: 4 }

const CASES: CaseSpec[] = [
  { name: 'offline--gog', runner: 'gog', online: false },
  { name: 'offline--steam', runner: 'steam', online: false },
  { name: 'gog--success', runner: 'gog', store: { reply: OK } },
  { name: 'gog--error-answer', runner: 'gog', store: { reply: ERROR } },
  { name: 'gog--aborted', runner: 'gog', store: { reply: ABORT } },
  { name: 'gog--throws', runner: 'gog', store: { reject: 'gog_repair:x' } },
  { name: 'legendary--success', runner: 'legendary', store: { reply: OK } },
  {
    name: 'legendary--error-answer',
    runner: 'legendary',
    store: { reply: ERROR }
  },
  { name: 'legendary--aborted', runner: 'legendary', store: { reply: ABORT } },
  {
    name: 'legendary--throws',
    runner: 'legendary',
    store: { reject: 'legendary_repair:failed' }
  },
  { name: 'nile--success', runner: 'nile', store: { reply: OK } },
  { name: 'nile--error-answer', runner: 'nile', store: { reply: ERROR } },
  { name: 'nile--aborted', runner: 'nile', store: { reply: ABORT } },
  {
    name: 'nile--throws',
    runner: 'nile',
    store: { reject: 'nile_repair:already-running' }
  },
  { name: 'sideload--noop', runner: 'sideload' },
  {
    name: 'steam-bridge--repaired',
    runner: 'steam',
    bridgeBottle: true,
    verify: { reply: { stdout: 'report', stderr: '', repaired: true } }
  },
  {
    name: 'steam-bridge--clean',
    runner: 'steam',
    bridgeBottle: true,
    verify: { reply: { stdout: 'report', stderr: '', repaired: false } }
  },
  {
    name: 'steam-bridge--aborted',
    runner: 'steam',
    bridgeBottle: true,
    verify: { reply: ABORT }
  },
  {
    name: 'steam-bridge--handed-off',
    runner: 'steam',
    bridgeBottle: true,
    verify: { reply: { stdout: '', stderr: '', handedOffToSteam: true } }
  },
  {
    name: 'steam-bridge--throws',
    runner: 'steam',
    bridgeBottle: true,
    verify: { reject: 'Quit Oracle Game before verifying it.' }
  },
  {
    name: 'steam-native--validated',
    runner: 'steam',
    acf: ACF,
    validate: { reply: OK }
  },
  {
    name: 'steam-native--handed-off',
    runner: 'steam',
    acf: ACF,
    validate: { reply: { ...OK, handedOffToSteam: true } }
  },
  {
    name: 'steam-native--aborted',
    runner: 'steam',
    acf: ACF,
    validate: { reply: ABORT }
  },
  {
    name: 'steam-native--throws',
    runner: 'steam',
    acf: ACF,
    validate: { reject: 'Steam refused to verify Oracle Game' }
  },
  { name: 'steam--neither', runner: 'steam', acf: null },
  { name: 'steam--non-numeric', runner: 'steam', appName: 'not-a-number' },
  {
    name: 'notify-throws--success',
    runner: 'gog',
    store: { reply: OK },
    notifyThrows: true
  },
  {
    name: 'notify-throws--failure',
    runner: 'gog',
    store: { reject: 'gog_repair:x' },
    notifyThrows: true
  }
]

/** Runs `spec` through the real dispatcher and the runner's real `repair`, recording every call in order. */
async function record(spec: CaseSpec): Promise<Golden> {
  const fake = createFakeHomeProfile()
  const effects: Record<string, unknown>[] = []
  const appName = spec.appName ?? APP_IDS[spec.runner]
  const home = fake.root
  const userData = join(home, 'userData')
  mkdirSync(userData, { recursive: true })
  const paths = createTestAppPaths(home, { userHome: home, userData })
  const config = createTestGlobalConfig({
    defaultSteamPath: join(home, 'Steam')
  })
  const stores = createTestStores({}, createTestStoreRoot(userData))

  const line = (level: string) => (message: unknown) => {
    const parts = Array.isArray(message) ? message : [message]
    effects.push({
      log: { level, message: parts.map((part) => messageOf(part)).join(' ') }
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
    jest
      .spyOn(i18next, 't')
      .mockImplementation(
        ((key: string) => key) as unknown as typeof i18next.t
      ),
    jest
      .spyOn(bridgeDriver, 'driveBridgeVerify')
      .mockImplementation(async (steamGame) => {
        const effect = { verify: steamGame.appId }
        return (await answerCall(effects, effect, spec.verify)) as ExecResult
      })
  ]

  try {
    if (spec.bridgeBottle) {
      const bottle = `GameLibSteamBridge-${appName}`
      const conf = join(
        home,
        'Library/Application Support/CrossOver/Bottles',
        bottle,
        'cxbottle.conf'
      )
      const manifest = join(
        getBottleSteamappsDir(paths, bottle),
        `appmanifest_${appName}.acf`
      )
      for (const file of [conf, manifest]) {
        mkdirSync(dirname(file), { recursive: true })
        writeFileSync(file, '[Bottle]\n')
      }
    }

    const requestRustInvoke = ((channel: string, args: unknown[]) => {
      if (channel === 'steampoll_acf_read_update') {
        // The roots are the profile's own paths; what the port is asked is the app.
        const { appId, source } = args[0] as { appId: string; source: string }
        return answerCall(
          effects,
          { rust: channel, args: [{ appId, source }] },
          { reply: spec.acf ?? null }
        )
      }
      const answer =
        channel === 'steaminstall_validate' ? spec.validate : spec.store
      return answerCall(effects, { rust: channel, args: plain(args) }, answer)
    }) as unknown as ManagerDeps['requestRustInvoke']

    const aborts = createTestAbortRegistry()
    const routerDeps = createTestManagerDeps({
      paths,
      config,
      stores,
      steamBottle: createTestSteamBottle({ stores, config, paths }),
      aborts: {
        ...aborts,
        create: (id: string) => {
          effects.push({ abortRegistered: id })
          return aborts.create(id)
        },
        delete: (id: string) => {
          effects.push({ abortReleased: id })
          aborts.delete(id)
        }
      },
      requestRustInvoke
    })
    const router = {
      gog: () => new GogRouterGame(appName, routerDeps),
      legendary: () => new LegendaryRouterGame(appName, routerDeps),
      nile: () => new NileRouterGame(appName, routerDeps),
      sideload: () => new SideloadRouterGame(appName, routerDeps),
      steam: () => new SteamRouterGame(appName, routerDeps)
    }[spec.runner]()

    const push = (frontend: string, payload: unknown) => {
      effects.push({ frontend, payload: plain(payload) })
      return true
    }
    const deps = {
      onlineMonitor: { isOnline: () => spec.online !== false },
      sendFrontendMessage: push,
      appRuntime: { events: { emit: () => true } },
      notifications: {
        show: ({ title, body }: { title: string; body: string }) => {
          effects.push({ notify: { title, body } })
          if (spec.notifyThrows) throw new Error('notification failed')
        }
      },
      managers: {
        library: {
          [spec.runner]: {
            getGame: () => ({
              getGameInfo: () => ({ title: TITLE }),
              repair: async () => router.repair()
            })
          }
        }
      }
    } as unknown as GameDetailsDeps

    let settle: Golden['settle'] = 'resolved'
    try {
      await repair(deps, appName, spec.runner)
    } catch (error) {
      settle = { rejected: messageOf(error) }
    }

    return {
      case: spec.name,
      input: {
        appName,
        runner: spec.runner,
        online: spec.online !== false,
        title: TITLE,
        bridgeBottle: spec.bridgeBottle === true,
        notifyThrows: spec.notifyThrows === true
      },
      effects,
      settle
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
    fake.dispose()
  }
}

describe('the repair goldens', () => {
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
