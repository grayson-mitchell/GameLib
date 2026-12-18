/**
 * The recorder for the Phase 98 game-channel goldens (98-10).
 *
 * An oracle test drives the REAL TypeScript the game page's eight channels use over a table of cases and records what it did as a
 * golden under `src-tauri/crates/gamelib-app/tests/fixtures/golden/game/<channel>/<case>.json`: the real registrations
 * (`registerGameDetailsFlows`, `registerSettingsFlows`'s `isNative`), the real `gamedetails/dispatch.ts` bodies and the five production
 * library managers `createStoreManagers` builds (`GogRouterLibrary`, `LegendaryRouterLibrary`, `NileRouterLibrary`,
 * `SideloadRouterLibrary`, `SteamLibraryManager`). Nothing in that chain is replaced: only what the routers read from outside is scripted
 * (the Rust-fed mirrors and stores, the `requestRustInvoke` answers, a temp filesystem tree and the host OS flags). The Rust port
 * (`gamelib_app::game`, `src-tauri/src/game_native.rs`, and 98-11 and 98-12's) is held to those bytes by `tests/golden_game.rs`.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_GAME_GOLDEN=1` writes the goldens from the TypeScript and the default mode compares
 * against them, so a hand edit of a golden fails the compare run. `deltas.json` is written by a person: it names a deliberate Rust
 * difference with its reason.
 *
 * A temp root is built under the OS temp dir for every case; every path the golden carries names it `{root}` so the goldens do not carry
 * the machine's temp directory.
 */
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'fs'
import { readdirSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { dirname, join } from 'path'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import { createStoreManagers } from 'backend/storeManagers'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import { registerGameDetailsFlows } from 'backend/sidecar/gameDetailsFlowRegistration'
import { registerSettingsFlows } from 'backend/sidecar/settingsFlowRegistration'
import { createTestServices } from 'backend/testUtils/testServices'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import type { GameDetailsFlowDeps } from 'backend/sidecar/gameDetailsFlowRegistration'
import type { ManagerDeps } from 'backend/services/types'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'game'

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

/** `GAMELIB_WRITE_GAME_GOLDEN=1` writes the goldens, anything else compares. */
export function gameGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_GAME_GOLDEN === '1' ? 'write' : 'compare'
}

/** The eight game channels Phase 98 serves from Rust, in the order the plans port them. */
export const GAME_CHANNELS = [
  'getGameInfo',
  'getExtraInfo',
  'getInstallInfo',
  'getLaunchOptions',
  'isGameAvailable',
  'changeInstallPath',
  'changeGameVersionPinnedStatus',
  'isNative'
] as const

export type GameChannel = (typeof GAME_CHANNELS)[number]

export type RunnerWord = 'legendary' | 'gog' | 'nile' | 'sideload' | 'steam'

export type HostOs = 'darwin' | 'linux' | 'win32'

/** One entry of the temp tree a case's install paths point into; `path` is relative to the temp root. */
export interface TreeEntry {
  path: string
  type: 'dir' | 'file'
}

/**
 * What one scripted Rust call answers: a value, a rejection, or (the attach call only) the game info back with its title replaced, so a
 * reply that went through the override call differs from the one that did not.
 */
export type RustScript =
  | { answer: unknown }
  | { error: string }
  | { transform: 'override-title' }

/** The inputs the routers read from outside. Every string carrying a path may name the temp root as `{root}`. */
export interface Scenario {
  host?: HostOs
  legendary?: { games: object[]; allGames?: string[] }
  gog?: object[]
  nile?: object[]
  sideload?: object[]
  steam?: { library: object[]; metadata?: Record<string, object> }
  tree?: TreeEntry[]
  rust?: Record<string, RustScript>
}

export interface GameCase {
  /** The golden's file name: a plain name, unique within its channel. */
  id: string
  description: string
  channel: GameChannel
  runner: RunnerWord
  /** The renderer's positional args exactly as the channel takes them (`isGameAvailable`, `changeInstallPath` and `isNative` take one object). */
  args: unknown[]
  scenario: Scenario
}

export interface LogLine {
  level: 'info' | 'warning' | 'error' | 'debug'
  prefix: string
  text: string
}

export interface RustCall {
  channel: string
  args: unknown[]
}

export interface GameGolden {
  kind: 'game_channel'
  channel: GameChannel
  runner: RunnerWord
  description: string
  host: HostOs
  args: unknown[]
  scenario: Scenario
  /** What the channel answered: the resolved value (`null` for a void) or the message it rejected with. */
  reply: { value: unknown } | { threw: string }
  /** Every `requestRustInvoke` call the case made, in order. */
  rust: RustCall[]
  /** Every log line the case wrote, in order. */
  logs: LogLine[]
  /**
   * `getGameInfo` goldens only (FROZEN, 98-10): what the runner's real `Game.getGameInfo()` answered (`null` when the dispatch never asked
   * it), and for Epic what the account-set check answered. The recorder no longer writes them; the Rust replay reads them.
   */
  routerInfo?: unknown
  hasGame?: boolean | null
}

const flush = (): Promise<void> => new Promise((r) => setImmediate(r))

/** The one production library map and the registrations over it, for one case. */
export interface World {
  library: ReturnType<typeof createStoreManagers>['library']
  calls: RustCall[]
}

const jsonClone = <T>(value: T): T =>
  JSON.parse(JSON.stringify(value ?? null)) as T

/** Replaces `from` with `to` in every string of `value` (the temp root in, `{root}` out, and back). */
function swapRoot<T>(value: T, from: string, to: string): T {
  return JSON.parse(
    JSON.stringify(value ?? null)
      .split(JSON.stringify(from).slice(1, -1))
      .join(JSON.stringify(to).slice(1, -1))
  ) as T
}

function textOf(message: unknown): string {
  const one = (part: unknown): string => {
    if (typeof part === 'string') return part
    if (part instanceof Error) return part.message
    if (part === undefined) return 'undefined'
    return JSON.stringify(part)
  }
  return Array.isArray(message) ? message.map(one).join(' ') : one(message)
}

/** The scripted `requestRustInvoke`: records each call and answers from the case's script. */
function scriptedRust(
  scenario: Scenario,
  calls: RustCall[]
): ManagerDeps['requestRustInvoke'] {
  const fn = (channel: string, args: unknown[]): Promise<unknown> => {
    calls.push({ channel, args: jsonClone(args) })
    const script = scenario.rust?.[channel]
    if (!script) {
      // The Steam auth-trigger note a game page makes answers an empty object, as Rust does.
      if (channel.startsWith('steamsvc_note')) return Promise.resolve({})
      return Promise.reject(new Error(`unscripted rustInvoke: ${channel}`))
    }
    if ('error' in script) return Promise.reject(new Error(script.error))
    if ('transform' in script) {
      const first = args[0] as { gameInfo: Record<string, unknown> }
      return Promise.resolve({ ...first.gameInfo, title: 'Overridden title' })
    }
    return Promise.resolve(script.answer)
  }
  return fn as unknown as ManagerDeps['requestRustInvoke']
}

/** Builds the production managers over the scripted inputs, exactly as `createStoreManagers.test.ts` builds them. */
function buildWorld(scenario: Scenario, calls: RustCall[]) {
  const rust = scriptedRust(scenario, calls)
  const fakes = createTestServices({
    steamSession: createTestSteamSession({ requestRustInvoke: rust })
  })
  const built = createStoreManagers({
    sendFrontendMessage: fakes.host.sendFrontendMessage,
    requestRustInvoke: rust,
    stores: fakes.stores,
    commandRunner: fakes.commandRunner,
    spawnAsync: fakes.spawnAsync,
    runner: fakes.runner,
    clock: fakes.clock,
    getQueueClient: () => {
      throw new Error('unscripted call: getQueueClient')
    },
    config: fakes.config,
    gameConfigs: fakes.gameConfigs,
    paths: fakes.paths,
    appInfo: fakes.appInfo,
    dialogs: fakes.host.dialogs,
    openExternal: fakes.host.openExternal,
    notifications: fakes.host.notifications,
    appState: fakes.host.appState,
    imageTools: fakes.host.imageTools,
    onlineMonitor: fakes.onlineMonitor,
    steamLaunchRuntime: fakes.steamLaunchRuntime,
    steamInstallRuntime: fakes.steamInstallRuntime,
    gogRuntime: fakes.gogRuntime,
    legendaryRuntime: fakes.legendaryRuntime,
    nileRuntime: fakes.nileRuntime,
    infoCaches: fakes.infoCaches,
    aborts: fakes.aborts,
    appRuntime: fakes.appRuntime,
    miscRuntime: fakes.miscRuntime,
    windowRaiser: fakes.windowRaiser,
    steamSession: fakes.steamSession,
    steamBottle: fakes.steamBottle,
    steamUser: fakes.steamUser,
    loginWindowSeam: fakes.loginWindowSeam
  })

  // The Rust-fed inputs, seeded the way the shell's boot snapshots seed them.
  if (scenario.legendary) {
    const games = scenario.legendary.games
    fakes.legendaryRuntime.mirror.applySnapshot({
      rev: 1,
      games,
      installed: [],
      allGames:
        scenario.legendary.allGames ??
        games.map((g) => (g as { app_name: string }).app_name)
    } as never)
  }
  if (scenario.gog) {
    fakes.gogRuntime.mirror.applySnapshot({
      rev: 1,
      games: scenario.gog,
      installed: [],
      missingInstallFolders: []
    } as never)
  }
  if (scenario.nile) {
    fakes.nileRuntime.mirror.applySnapshot({
      rev: 1,
      entries: scenario.nile,
      installed: []
    } as never)
  }
  // The stores persist under one per-process user-data folder, so every case resets what it reads: a leftover entry of an earlier case
  // would change which way a later one goes.
  fakes.stores.sideload.libraryStore.set(
    'games',
    (scenario.sideload ?? []) as never
  )
  fakes.stores.steam.steamMetadataStore.clear()
  if (scenario.steam) {
    let rev = 1
    for (const entry of scenario.steam.library) {
      fakes.steamSession.libraryState.library.applyReply(
        rev++,
        (entry as { app_name: string }).app_name,
        entry as never
      )
    }
    for (const [appId, meta] of Object.entries(scenario.steam.metadata ?? {})) {
      fakes.stores.steam.steamMetadataStore.set(appId, meta as never)
    }
  }

  const ipc = createIpcRegistry()
  registerGameDetailsFlows({
    ipc,
    onlineMonitor: fakes.onlineMonitor,
    managers: { library: built.library },
    aborts: fakes.aborts,
    requestRustInvoke: rust,
    paths: fakes.paths,
    stores: fakes.stores,
    miscRuntime: fakes.miscRuntime
  } as unknown as GameDetailsFlowDeps)
  registerSettingsFlows({
    ipc,
    managers: { library: built.library },
    stores: fakes.stores,
    config: fakes.config,
    gameConfigs: fakes.gameConfigs,
    appInfo: fakes.appInfo,
    paths: fakes.paths,
    runner: fakes.runner,
    steamSession: fakes.steamSession,
    sendFrontendMessage: fakes.host.sendFrontendMessage
  } as never)
  return { built, ipc }
}

/** The five production library managers a case runs over, built from scripted inputs and nothing else: for the "no fake manager" test. */
export function productionLibrary(): World['library'] {
  const calls: RustCall[] = []
  return buildWorld({}, calls).built.library
}

function buildTree(root: string, tree: TreeEntry[]): void {
  for (const entry of tree) {
    const at = join(root, entry.path)
    if (entry.type === 'dir') {
      mkdirSync(at, { recursive: true })
    } else {
      mkdirSync(dirname(at), { recursive: true })
      writeFileSync(at, 'x')
    }
  }
}

/** Runs one case through the real registrations and records the reply, the Rust calls and the log lines. */
export async function runGameCase(testCase: GameCase): Promise<GameGolden> {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-game-oracle-'))
  const host: HostOs = testCase.scenario.host ?? 'linux'
  const calls: RustCall[] = []
  const logs: LogLine[] = []
  const restores: Array<() => void> = []
  try {
    buildTree(root, testCase.scenario.tree ?? [])
    const scenario = swapRoot(testCase.scenario, '{root}', root)
    const args = swapRoot(testCase.args, '{root}', root)

    for (const level of ['info', 'warning', 'error', 'debug'] as const) {
      const name = {
        info: 'logInfo',
        warning: 'logWarning',
        error: 'logError',
        debug: 'logDebug'
      }[level] as 'logInfo' | 'logWarning' | 'logError' | 'logDebug'
      const spy = jest
        .spyOn(logger, name)
        .mockImplementation((message: unknown, prefix?: unknown) => {
          logs.push({
            level,
            prefix: typeof prefix === 'string' ? prefix : '',
            text: textOf(message)
          })
        })
      restores.push(() => spy.mockRestore())
    }
    for (const [flag, on] of [
      ['isMac', host === 'darwin'],
      ['isWindows', host === 'win32'],
      ['isLinux', host === 'linux']
    ] as const) {
      const replaced = jest.replaceProperty(environment, flag, on)
      restores.push(() => replaced.restore())
    }

    const { ipc } = buildWorld(scenario, calls)

    let reply: GameGolden['reply']
    try {
      const listeners = ipc.getListeners(testCase.channel)
      const handler = ipc.getHandler(testCase.channel)
      if (handler) {
        const value = await handler(undefined, ...args)
        reply = { value: swapRoot(value ?? null, root, '{root}') }
      } else if (listeners.length === 1 && listeners[0]) {
        listeners[0](undefined, ...args)
        reply = { value: null }
      } else {
        throw new Error(`no registration for ${testCase.channel}`)
      }
    } catch (error) {
      reply = {
        threw: swapRoot(
          error instanceof Error ? error.message : String(error),
          root,
          '{root}'
        )
      }
    }
    // A fire-and-forget body (the pinned-status send) finishes on later ticks.
    await flush()
    await flush()

    const golden: GameGolden = {
      kind: 'game_channel',
      channel: testCase.channel,
      runner: testCase.runner,
      description: testCase.description,
      host,
      args: testCase.args,
      scenario: testCase.scenario,
      reply,
      rust: swapRoot(calls, root, '{root}'),
      logs: swapRoot(logs, root, '{root}')
    }
    return golden
  } finally {
    for (const restore of restores.reverse()) restore()
    rmSync(root, { recursive: true, force: true })
  }
}

/** The golden's location: `game/<channel>/<case>.json`. */
function goldenFamily(channel: GameChannel): string {
  return `${FAMILY}/${channel}`
}

export function writeOrCompareGameGolden(
  channel: GameChannel,
  id: string,
  golden: unknown
): void {
  writeOrCompareGolden(goldenFamily(channel), id, golden, {
    root: FIXTURES_ROOT,
    mode: gameGoldenMode()
  })
}

interface GameManifest {
  count: number
  floor: number
  channels: Record<string, number>
}

const manifestPath = (): string =>
  join(FIXTURES_ROOT, 'golden', FAMILY, 'MANIFEST.json')

const caseFiles = (channel: GameChannel): string[] => {
  const dir = join(FIXTURES_ROOT, 'golden', goldenFamily(channel))
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => name.slice(0, -'.json'.length))
    .sort()
}

/** Write mode: records the manifest and drops goldens no case produces. Compare mode does nothing. */
export function syncGameManifest(
  idsByChannel: Record<GameChannel, readonly string[]>,
  defaultFloor: number
): void {
  if (gameGoldenMode() !== 'write') return
  const channels: Record<string, number> = {}
  let count = 0
  for (const channel of GAME_CHANNELS) {
    const ids = idsByChannel[channel]
    channels[channel] = ids.length
    count += ids.length
    const keep = new Set(ids)
    for (const id of caseFiles(channel)) {
      if (!keep.has(id)) {
        rmSync(
          join(FIXTURES_ROOT, 'golden', goldenFamily(channel), `${id}.json`)
        )
      }
    }
  }
  let floor = defaultFloor
  if (existsSync(manifestPath())) {
    const existing = JSON.parse(
      readFileSync(manifestPath(), 'utf8')
    ) as GameManifest
    floor = Math.max(existing.floor, defaultFloor)
  }
  mkdirSync(dirname(manifestPath()), { recursive: true })
  const manifest: GameManifest = { count, floor, channels }
  writeFileSync(manifestPath(), `${JSON.stringify(manifest, null, 2)}\n`)
}

/** The vacuous-pass guard: the case tables are at or above `minFloor` and the folders hold exactly one golden per case. */
export function assertGameManifest(
  idsByChannel: Record<GameChannel, readonly string[]>,
  minFloor: number
): void {
  const all = GAME_CHANNELS.flatMap((channel) =>
    idsByChannel[channel].map((id) => `${channel}/${id}`)
  )
  assertAtOrAboveFloor('game oracle cases', all.length, minFloor)
  expect(new Set(all.map((id) => id.toLowerCase())).size).toBe(all.length)
  for (const channel of GAME_CHANNELS) {
    expect(idsByChannel[channel].length).toBeGreaterThan(0)
  }
  if (gameGoldenMode() !== 'compare') return
  const manifest = JSON.parse(
    readFileSync(manifestPath(), 'utf8')
  ) as GameManifest
  assertAtOrAboveFloor('game oracle manifest floor', manifest.floor, minFloor)
  expect(manifest.count).toBe(all.length)
  for (const channel of GAME_CHANNELS) {
    expect(manifest.channels[channel]).toBe(idsByChannel[channel].length)
    expect(caseFiles(channel)).toEqual([...idsByChannel[channel]].sort())
  }
}
