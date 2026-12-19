/**
 * The recorder for the Phase 98.2 import goldens (98.2-12).
 *
 * It drives the REAL `importGame` handler over the REAL router of each runner with recording fakes, and records
 * `{ input, effects, answer }` per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/import/<runner>--<case>.json`. `effects` is every observable call
 * in order: a Rust request (with the reply it was given), a queue call, a shortcuts add, a frontend message and a
 * notification. The Rust port (`gamelib_app::import`) is held to those bytes by `tests/golden_import.rs`. No expected
 * value is typed by hand: `GAMELIB_WRITE_IMPORT_GOLDEN=1` writes the goldens from the TypeScript, and the default mode
 * compares against them.
 *
 * Nothing here touches a filesystem: every install and prefix path is a name under `/gamelib-golden` that is only ever
 * a string, and the Rust transport is a fake.
 *
 * A dialog's or notification's text is its translation key (the backend project's `i18next` mock answers the key).
 */
import { join } from 'path'
import type { GameInfo, ImportGameArgs, Runner } from 'common/types'
import type { Game } from 'common/types/game_manager'
import type { ManagerDeps } from 'backend/services/types'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import { createTestManagerDeps } from 'backend/testUtils/testServices'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'import'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

const TITLE = 'Test Game'
const APP_NAME = 'own-app'
export const FOLDER = '/gamelib-golden/games/own'

/** A rejected call. */
export class Reject {
  constructor(readonly message: string) {}
}

export interface ImportCase {
  runner: Runner
  /** The case's name; the golden is `<runner>--<name>`. */
  name: string
  appName?: string
  /** Default: {@link FOLDER}. */
  path?: string
  platform?: string
  winePrefix?: string
  wineVersion?: ImportGameArgs['wineVersion']
  wineCrossoverBottle?: string
  engineOverride?: string
  /** What the Epic status check answers. Default: not offline. */
  epic?: boolean | Reject
  /** What the runner's import op answers. Default: a clean run. */
  reply?: unknown
  /** The app names already in the download queue. */
  queued?: string[] | Reject
  enqueue?: Reject
  shortcuts?: Reject
  write?: Reject
  /** The library holds no title for the game. */
  titleless?: boolean
}

export const caseId = (testCase: ImportCase): string =>
  `${testCase.runner}--${testCase.name}`

export interface ImportGolden {
  input: Record<string, unknown>
  effects: Record<string, unknown>[]
  answer: unknown
}

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

/**
 * What the test injects. The handler's registration and the routers are imported there: the shim schedule and
 * registration censuses count who imports them, and a non-test file here would read as a new caller.
 */
export interface Wiring {
  register: (deps: never) => void
  routers: Record<Runner, new (appName: string, deps: ManagerDeps) => Game>
  engineSettings: (args: {
    runner: string
    appName: string
    engineOverride?: unknown
  }) => unknown
}

const cleanRun = { stdout: '', stderr: '' }

export async function runImportCase(
  testCase: ImportCase,
  wiring: Wiring
): Promise<ImportGolden> {
  const { runner } = testCase
  const appName = testCase.appName ?? APP_NAME
  const path = testCase.path ?? FOLDER
  const platform = testCase.platform ?? 'Windows'
  const title = testCase.titleless ? appName : TITLE

  const effects: Record<string, unknown>[] = []
  const unexpected: string[] = []

  /** Records `effect` with the reply or rejection it got. */
  const answer = (
    effect: Record<string, unknown>,
    reply: unknown
  ): Promise<unknown> => {
    if (reply instanceof Reject) {
      effects.push({ ...effect, reject: reply.message })
      return Promise.reject(new Error(reply.message))
    }
    effects.push(reply === undefined ? effect : { ...effect, reply })
    return Promise.resolve(reply)
  }

  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    const effect = { rust: channel, args: structuredClone(args) }
    switch (channel) {
      case 'launch_epic_service_offline':
        return answer(effect, testCase.epic ?? false)
      case 'legendary_import':
      case 'gog_import':
      case 'nile_import':
        return answer(effect, testCase.reply ?? cleanRun)
      case 'settings_write_config':
        return answer(effect, testCase.write ?? true)
      default:
        unexpected.push(channel)
        return Promise.reject(new Error(`unscripted:${channel}`))
    }
  }) as ManagerDeps['requestRustInvoke']

  const queueClient = {
    info: async () => {
      const queued = testCase.queued ?? []
      if (queued instanceof Reject) {
        await answer({ queue: 'info' }, queued)
      }
      const elements = (queued as string[]).map((name) => ({
        params: { appName: name }
      }))
      await answer({ queue: 'info' }, { elements })
      return { elements }
    },
    enqueue: async (element: unknown) => {
      await answer(
        { queue: 'enqueue', element: structuredClone(element) },
        testCase.enqueue
      )
    }
  } as unknown as ReturnType<ManagerDeps['getQueueClient']>

  const routerDeps = createTestManagerDeps({
    requestRustInvoke,
    getQueueClient: () => queueClient
  })
  const game = new wiring.routers[runner](appName, routerDeps)
  game.getGameInfo = () =>
    (testCase.titleless ? {} : { title: TITLE }) as unknown as GameInfo
  // The router starts the add here; what it does inside is the shortcut goldens' business.
  game.addShortcuts = () =>
    answer(
      { shortcuts: appName },
      testCase.shortcuts
    ) as unknown as Promise<void>

  const handlers: Record<string, Handler> = {}
  const library = { [runner]: { getGame: () => game } }
  wiring.register({
    ipc: {
      handle: (channel: string, handler: Handler) => {
        handlers[channel] = handler
      }
    },
    managers: { library },
    host: {
      requestRustInvoke,
      sendFrontendMessage: (name: string, ...args: unknown[]) => {
        effects.push({ frontend: name, args: structuredClone(args) })
        return true
      },
      notifications: {
        show: (notification: { title: string; body: string }) => {
          effects.push({
            notify: { title: notification.title, body: notification.body }
          })
        }
      },
      appState: { raiseMainWindowForInAppDialog: () => undefined },
      dialogs: {}
    },
    appRuntime: { events: { emit: () => true } }
  } as never)

  const request = {
    appName,
    path,
    runner,
    platform,
    winePrefix: testCase.winePrefix,
    wineVersion: testCase.wineVersion,
    wineCrossoverBottle: testCase.wineCrossoverBottle,
    engineOverride: testCase.engineOverride
  }

  const importGame = handlers['importGame']
  if (!importGame) throw new Error('importGame was not registered')
  let answered: unknown
  try {
    answered = await importGame(undefined, request)
  } catch {
    answered = { rejected: true }
  }
  expect(unexpected).toEqual([])

  return {
    input: {
      ...request,
      title,
      engineSettings: wiring.engineSettings({
        runner,
        appName,
        engineOverride: testCase.engineOverride
      })
    },
    effects,
    answer: answered
  }
}

/** `GAMELIB_WRITE_IMPORT_GOLDEN=1` writes the goldens, anything else compares. */
function importGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_IMPORT_GOLDEN === '1' ? 'write' : 'compare'
}

const options = () => ({ root: FIXTURES_ROOT, mode: importGoldenMode() })

export function writeOrCompareImportGolden(
  id: string,
  golden: ImportGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, options())
}

export function syncImportManifest(
  ids: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, ids, floor, options())
}

export function assertImportManifest(
  ids: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, ids, floor, options())
}
