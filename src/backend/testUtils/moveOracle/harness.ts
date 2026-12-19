/**
 * The recorder for the Phase 98.2 move goldens (98.2-18).
 *
 * It drives the REAL registered `moveInstall` handler over the REAL router of each runner (`LegendaryRouterGame`,
 * `GogRouterGame`, `NileRouterGame`, `SideloadRouterGame`, `SteamRouterGame`, so Steam's `gameMaintenance.moveInstall` and
 * `moveNative.ts` run too) with a recording fake as the Rust transport, and records
 * `{ description, input, tree, effects, answer, texts }` per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/move/<runner>--<case>.json`. `effects` is every observable call in order:
 * a status, a dialog, a notification, a log line and a Rust request (with the reply it was given). The Rust port
 * (`gamelib_app::move_game`) is held to those bytes by `tests/golden_move.rs`. No expected value is typed by hand:
 * `GAMELIB_WRITE_MOVE_GOLDEN=1` writes the goldens from the TypeScript, and the default mode compares against them.
 *
 * Nothing here can move or delete anything of the user's: each case has its own temporary root, the Rust transport is a fake
 * that moves nothing, the only files on disk are the ones the case's `tree` builds under that root, and every non-Steam path
 * is a name under `/gamelib-golden` that is never touched.
 *
 * A dialog's and a notification's text is its translation key, followed by the interpolated values when it has any; `texts`
 * holds the inline default each key was asked with.
 *
 * Replaced after being checked: the temporary root is `<HOME>`, the protected roots are `<protectedRoots>` once they equal
 * `protectedRootsFor`, and the Steam poll roots are `<pollRoots:native>` once they equal `pollRootsFor`. `steamlib_reconcile`
 * is recorded as its mode alone (its roots are host facts the Rust shell derives itself, 98.2-17) and its reply as the
 * install path the pass left the game with.
 */
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, join } from 'path'
import type { GameInfo, Runner } from 'common/types'
import type { Game } from 'common/types/game_manager'
import type { ManagerDeps } from 'backend/services/types'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { pollRootsFor } from 'backend/storeManagers/steam/pollRust/rustSteamPoll'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestAppRuntime } from 'backend/testUtils/testAppRuntime'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  nextSteamLibraryTestRev,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { isStore } from 'common/storeCapabilities'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'move'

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

/** Outside the bridge allowlist, so no host reads the Mac-only bridge-authoritative rule. */
export const STEAM_APP_ID = '999000111'

/** A rejected Rust request. */
export class Reject {
  constructor(readonly message: string) {}
}

/** The move is cancelled while the request is running: the app's abort controller is called, then the request rejects. */
export class Cancel {
  constructor(readonly message: string) {}
}

/** One thing a case puts under its temporary root; every path starts with `<HOME>`. */
export type TreeEntry =
  | { dir: string }
  | { file: string }
  | { link: string; to: string }
  /** Made read-only (0500) after everything else is built. */
  | { readOnly: string }

export interface SteamLibrary {
  path: string
  steamappsDir: string
  isPrimary: boolean
}

export interface MoveCase {
  runner: Runner
  /** The case's name; the golden is `<runner>--<name>`. */
  name: string
  description: string
  /** The folder the renderer asks the move to. */
  path: string
  /** The host the Steam arm sees; `darwin` unless named. */
  platform?: 'darwin' | 'linux'
  tree?: TreeEntry[]
  /** Steam's registered libraries, as the shim answers them. */
  libraries?: SteamLibrary[]
  /** The game's recorded install path; `null` when the library entry has none. */
  installPath?: string | null
  /** The install path the reconcile leaves the game with; `null` when it changes nothing. */
  reconciledPath?: string | null
  /** The abort registry fails when the move asks it, which is what the TS `catch` covers. */
  registryThrows?: boolean
  /** Per channel, the replies in call order; a channel asked more often than scripted gets the default. */
  replies?: Record<string, unknown[]>
}

export const caseId = (testCase: MoveCase): string =>
  `${testCase.runner}--${testCase.name}`

/** The modules one host platform loads; the test builds it in an isolated registry. */
export interface MoveStack {
  registerInstallFlows: (deps: never) => void
  routers: Record<Runner, new (appName: string, deps: ManagerDeps) => Game>
  logger: typeof import('backend/logger')
  i18next: { t: (...args: never[]) => unknown }
}

export type MoveStacks = Record<'darwin' | 'linux', MoveStack>

export interface MoveGolden {
  description: string
  input: Record<string, unknown>
  tree: TreeEntry[]
  effects: Record<string, unknown>[]
  answer: unknown
  texts: Record<string, string | null>
}

/** A deep copy with every `from` in every string replaced by `to`. */
function replaceAll<T>(value: T, from: string, to: string): T {
  if (typeof value === 'string') {
    return value.split(from).join(to) as T
  }
  if (Array.isArray(value)) {
    return value.map((item: unknown) =>
      replaceAll<unknown>(item, from, to)
    ) as T
  }
  if (value && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value).map(([key, item]): [string, unknown] => [
        key,
        replaceAll<unknown>(item, from, to)
      ])
    ) as T
  }
  return value
}

/** Builds the case's tree and answers the paths it made read-only. */
function build(tree: TreeEntry[], root: string): string[] {
  const readOnly: string[] = []
  for (const raw of tree) {
    const entry = replaceAll(raw, '<HOME>', root)
    if ('dir' in entry) {
      mkdirSync(entry.dir, { recursive: true })
    } else if ('file' in entry) {
      mkdirSync(dirname(entry.file), { recursive: true })
      writeFileSync(entry.file, '')
    } else if ('link' in entry) {
      mkdirSync(dirname(entry.link), { recursive: true })
      symlinkSync(entry.to, entry.link)
    } else {
      readOnly.push(entry.readOnly)
    }
  }
  for (const path of readOnly) chmodSync(path, 0o500)
  return readOnly
}

const cleanMove = { status: 'done' }

const movedByHelper = {
  kind: 'ok',
  tracked: true,
  finished: true,
  installState: 4,
  folderIndex: 1
}

/** A native ACF as the Rust reader answers it: enough to say Steam lists the game. */
const nativeAcf = (root: string) => ({
  steamappsDir: join(root, 'Steam', 'steamapps'),
  buildid: '100',
  targetBuildId: null,
  stateFlags: 4,
  bytesToDownload: 0,
  bytesDownloaded: 0,
  scheduledAutoUpdate: 0,
  betaKey: null
})

interface ScriptContext {
  testCase: MoveCase
  root: string
}

function defaultReply(channel: string, context: ScriptContext): unknown {
  switch (channel) {
    case 'gog_move_install':
    case 'legendary_move_install':
    case 'nile_move_install':
      return cleanMove
    case 'steampoll_read_running_app_id':
      return 0
    case 'steampoll_acf_read_update':
      return nativeAcf(context.root)
    case 'steaminstall_library_targets':
      return replaceAll(
        context.testCase.libraries ?? [],
        '<HOME>',
        context.root
      )
    case 'steaminstall_helper_request':
      return movedByHelper
    case 'steaminstall_cancel':
      return true
    case 'steamlib_reconcile':
      return null
    default:
      return new Reject(`unscripted:${channel}`)
  }
}

interface Line {
  level: 'error' | 'warning' | 'info'
  message: string
  error?: string
}

/** A logged message as the golden holds it: the text, and the error's message when one rode along. */
function lineOf(level: Line['level'], message: unknown): Line {
  if (!Array.isArray(message)) return { level, message: String(message) }
  const [text, error] = message as [string, unknown]
  return {
    level,
    message: text,
    ...(error === undefined
      ? {}
      : {
          error: error instanceof Error ? error.message : JSON.stringify(error)
        })
  }
}

export async function runMoveCase(
  testCase: MoveCase,
  stacks: MoveStacks
): Promise<MoveGolden> {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'gamelib-move-oracle-')))
  let readOnly: string[] = []
  try {
    readOnly = build(testCase.tree ?? [], root)
    return await record(testCase, stacks, root)
  } finally {
    for (const path of readOnly) chmodSync(path, 0o700)
    rmSync(root, { recursive: true, force: true })
  }
}

async function record(
  testCase: MoveCase,
  stacks: MoveStacks,
  root: string
): Promise<MoveGolden> {
  const { runner } = testCase
  const isSteam = isStore(runner, 'steam')
  const platform = testCase.platform ?? 'darwin'
  const stack = stacks[platform]
  const appName = isSteam ? STEAM_APP_ID : 'own-app'
  const here = <T>(value: T): T => replaceAll(value, '<HOME>', root)
  const path = here(testCase.path)
  const installPath =
    testCase.installPath === undefined
      ? isSteam
        ? join(root, 'Steam', 'steamapps', 'common', 'Alpha')
        : '/gamelib-golden/games/own'
      : testCase.installPath === null
        ? null
        : here(testCase.installPath)

  const effects: Record<string, unknown>[] = []
  const texts: Record<string, string | null> = {}
  const unexpected: string[] = []
  const queues = new Map(
    Object.entries(testCase.replies ?? {}).map(([channel, replies]) => [
      channel,
      [...replies]
    ])
  )

  const info: GameInfo = {
    ...(steamGameInfoFixture({
      app_name: appName,
      title: TITLE,
      is_installed: true,
      art_cover: 'cover',
      art_square: 'square',
      install: installPath ? { install_path: installPath } : {}
    }) as unknown as GameInfo),
    runner
  }

  const baseAborts = createTestAbortRegistry()
  const aborts: ManagerDeps['aborts'] = testCase.registryThrows
    ? {
        ...baseAborts,
        has: () => {
          throw new Error('the abort registry failed')
        }
      }
    : baseAborts

  const requestRustInvoke = ((channel: string, args: unknown[] = []) => {
    // Reading a Steam library entry may start its metadata fetch: a side effect of the read, not of the move. It is left
    // unanswered, so it writes nothing.
    if (channel === 'steamlaunch_enrich') {
      return new Promise<never>(() => undefined)
    }
    const queue = queues.get(channel)
    const next = queue?.length ? queue.shift() : undefined
    // A copy would lose the class of a scripted rejection or cancel.
    const reply =
      next === undefined
        ? defaultReply(channel, { testCase, root })
        : next instanceof Reject || next instanceof Cancel
          ? next
          : here(next)
    let recordedArgs: unknown = structuredClone(args)
    if (channel === 'steamlib_reconcile') {
      recordedArgs = [{ mode: (args[0] as { mode: string }).mode }]
    }
    const recorded = { rust: channel, args: recordedArgs }
    if (reply instanceof Cancel) {
      const effect = { ...recorded, cancelled: true, reject: reply.message }
      effects.push(effect)
      aborts.call(appName)
      return Promise.reject(new Error(reply.message))
    }
    if (reply instanceof Reject) {
      if (reply.message.startsWith('unscripted:')) unexpected.push(channel)
      effects.push({ ...recorded, reject: reply.message })
      return Promise.reject(new Error(reply.message))
    }
    if (channel === 'steamlib_reconcile') {
      const moved = testCase.reconciledPath
        ? here(testCase.reconciledPath)
        : null
      effects.push({ ...recorded, reply: { installPath: moved } })
      return Promise.resolve({
        rev: nextSteamLibraryTestRev(),
        upserts: moved
          ? [{ ...info, runner: 'steam', install: { install_path: moved } }]
          : [],
        surfaced: [],
        flippedNative: [],
        complete: true,
        skipped: false
      })
    }
    effects.push({ ...recorded, reply })
    return Promise.resolve(reply)
  }) as ManagerDeps['requestRustInvoke']

  const paths = createTestAppPaths(root)
  const config = createTestGlobalConfig({
    defaultInstallPath: '/gamelib-golden/install-root',
    sharedWinePrefix: '/gamelib-golden/shared-prefix',
    defaultSteamPath: `'${join(root, 'Steam')}'`
  })
  const deps = createTestManagerDeps({
    paths,
    config,
    aborts,
    requestRustInvoke,
    steamBottle: { isSteamBottleProvisioned: () => false } as never
  })
  if (isSteam) {
    steamLibraryTestHandle(deps.steamSession.libraryState).set(
      appName,
      info as never
    )
  }

  const Router = stack.routers[runner]
  const game = new Router(appName, deps)
  if (!isSteam) game.getGameInfo = () => info

  let handler: ((...args: unknown[]) => Promise<unknown>) | undefined
  stack.registerInstallFlows({
    ipc: {
      handle: (channel: string, fn: typeof handler) => {
        if (channel === 'moveInstall') handler = fn
      }
    },
    config,
    appRuntime: createTestAppRuntime(),
    managers: { library: { [runner]: { getGame: () => game } } },
    host: {
      sendFrontendMessage: (name: string, ...payload: unknown[]) => {
        if (name === 'showDialog') {
          const [title, message, type] = payload as string[]
          effects.push({ frontend: name, title, message, type })
        } else {
          effects.push({
            frontend: name,
            payload: structuredClone(payload[0])
          })
        }
        return true
      },
      appState: { raiseMainWindowForInAppDialog: () => undefined },
      dialogs: {},
      notifications: {
        show: ({ title, body }: { title: string; body: string }) => {
          effects.push({ notify: { title, body } })
        }
      }
    }
  } as never)
  if (!handler) throw new Error('moveInstall was not registered')

  const translate = jest
    .spyOn(stack.i18next, 't')
    .mockImplementation((...args: unknown[]) => {
      const [key, second, third] = args as [string, unknown, unknown]
      texts[key] = typeof second === 'string' ? second : null
      const values = typeof second === 'object' ? second : third
      return values ? `${key} ${JSON.stringify(values)}` : key
    })
  const spies = (
    [
      ['logError', 'error'],
      ['logWarning', 'warning'],
      ['logInfo', 'info']
    ] as const
  ).map(([name, level]) =>
    jest.spyOn(stack.logger, name).mockImplementation((...args) => {
      effects.push({ log: lineOf(level, args[0]) })
    })
  )

  let answer: unknown
  try {
    const resolved = await handler(undefined, { appName, path, runner })
    answer = resolved ?? null
  } catch (error) {
    answer = { rejected: (error as Error).message }
  } finally {
    translate.mockRestore()
    spies.forEach((spy) => spy.mockRestore())
  }
  expect(unexpected).toEqual([])

  tokenise(effects, deps, appName)

  const golden: MoveGolden = {
    description: testCase.description,
    input: {
      runner,
      appName,
      path,
      title: TITLE,
      platform,
      installPath,
      userHome: paths.userHome,
      steamRoot: join(root, 'Steam')
    },
    tree: testCase.tree ?? [],
    effects,
    answer,
    texts
  }
  return replaceAll(golden, root, '<HOME>')
}

/** Replaces the protected roots and the Steam poll roots with tokens, each only after it equals what the TS builds. */
function tokenise(
  effects: Record<string, unknown>[],
  deps: ManagerDeps,
  appName: string
): void {
  const walk = (value: unknown): void => {
    if (!value || typeof value !== 'object') return
    const record = value as Record<string, unknown>
    for (const [key, item] of Object.entries(record)) {
      if (key === 'protectedRoots') {
        expect(item).toEqual(protectedRootsFor(deps))
        record[key] = ['<protectedRoots>']
      } else if (key === 'roots') {
        expect(item).toEqual(pollRootsFor(deps, appName, 'native'))
        record[key] = '<pollRoots:native>'
      } else {
        walk(item)
      }
    }
  }
  walk(effects)
}

/** `GAMELIB_WRITE_MOVE_GOLDEN=1` writes the goldens, anything else compares. */
function moveGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_MOVE_GOLDEN === '1' ? 'write' : 'compare'
}

const options = () => ({ root: FIXTURES_ROOT, mode: moveGoldenMode() })

export function writeOrCompareMoveGolden(id: string, golden: MoveGolden): void {
  writeOrCompareGolden(FAMILY, id, golden, options())
}

/** Writes the manifest (write mode) and holds the family to its floor. */
export function holdToFloor(ids: readonly string[], floor: number): void {
  syncManifest(FAMILY, ids, floor, options())
  assertManifest(FAMILY, ids, floor, options())
}
