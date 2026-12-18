/**
 * The recorder for the Phase 98.1 engine/Wine fact goldens (98.1-02).
 *
 * An oracle test drives the REAL TypeScript behind the ten engine/Wine channels and records what it did as a golden under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/wine_facts/<channel>/<runner>-<host>-<case>.json`: the real
 * `registerEngineWineResolvers`, its deps built as `sidecar/handlers.ts` builds them (`engineSourceFrom`,
 * `gatherGameCommandFacts`, `resolveWinetricksTarget`, `steamEngineStateFacts`), the real global and per-game configs and
 * the five production library managers `createStoreManagers` builds. Nothing in that chain is replaced: only what it reads
 * from outside is scripted (the settings documents and a temp filesystem tree, the Rust-fed mirrors and stores, the
 * `requestRustInvoke` answers, the default Wine installation and the host OS flags). The Rust fact gatherer (98.1-12 to
 * 98.1-14) is held to these values.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_WINE_FACTS_GOLDEN=1` writes the goldens from the TypeScript and the
 * default mode compares against them, so a hand edit of a golden fails the compare run.
 *
 * Every case runs in its own temp root; a golden names it `{root}` (and the repo `{repo}`), with forward slashes, so no
 * golden carries a path of the recording machine.
 */
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, join } from 'path'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import { createGlobalConfig } from 'backend/config'
import { createGameConfigs } from 'backend/game_config'
import {
  currentGameConfigVersion,
  currentGlobalConfigVersion
} from 'backend/constants/others'
import { createStoreManagers } from 'backend/storeManagers'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import { registerEngineWineResolvers } from 'backend/sidecar/engineWineResolvers'
import { resolveWinetricksTarget } from 'backend/services/winetricksTarget'
import { gatherGameCommandFacts } from 'backend/services/gameCommandFacts'
import { createTestServices } from 'backend/testUtils/testServices'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import type { AppPaths } from 'backend/process/context'
import type { BootServices, ManagerDeps } from 'backend/services/types'
import type { WineInstallation } from 'common/types'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'wine_facts'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

const FIXTURES_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

const FAMILY_DIR = join(FIXTURES_ROOT, 'golden', FAMILY)

/** `GAMELIB_WRITE_WINE_FACTS_GOLDEN=1` writes the goldens, anything else compares. */
function goldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_WINE_FACTS_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

/** The ten engine and Wine channels `registerEngineWineResolvers` registers. */
export const WINE_CHANNELS = [
  'toggleDXVK',
  'toggleDXVKNVAPI',
  'toggleVKD3D',
  'winetricksApply',
  'winetricksAvailable',
  'winetricksInstalled',
  'getEngineState',
  'runWineCommand',
  'runWineCommandForGame',
  'callTool'
] as const

export type WineChannel = (typeof WINE_CHANNELS)[number]

export type RunnerWord = 'legendary' | 'gog' | 'nile' | 'sideload' | 'steam'

export type HostOs = 'darwin' | 'linux' | 'win32'

/** The default Wine installation the factory defaults carry; a fixed path, so no host value reaches a golden. */
export const WINE: WineInstallation = {
  bin: '/opt/oracle/wine/bin/wine',
  name: 'wine',
  type: 'wine',
  wineserver: '/opt/oracle/wine/bin/wineserver'
}

/** The stored global settings of every case, under a case's own `global` keys. */
const BASE_GLOBAL = {
  language: 'fr',
  enableEsync: false,
  winePrefix: '~/Games/Prefixes/global',
  wineCrossoverBottle: 'GlobalBottle'
}

/** One entry of the temp tree; `path` starts with `{root}/`. */
export interface TreeEntry {
  path: string
  type: 'dir' | 'file'
  /** A file's content; `x` when absent. */
  text?: string
}

/** What one scripted Rust op answers: a value or a rejection. */
export type RustScript = { answer: unknown } | { error: string }

/** The inputs read from outside. Every string carrying a path names the temp root as `{root}`. */
export interface Scenario {
  /** Keys of the stored global `config.json` over the base ones. */
  global?: Record<string, unknown>
  /** The entry of `GamesConfig/<app>.json`, by app name. */
  games?: Record<string, object>
  legendary?: object[]
  gog?: object[]
  nile?: object[]
  sideload?: object[]
  steam?: { library: object[]; metadata?: Record<string, object> }
  tree?: TreeEntry[]
  /** The answer per Rust op. An op a case calls without a script fails the oracle's test. */
  rust?: Record<string, RustScript>
}

export interface WineFactsCase {
  /** The golden's file name, `<runner>-<host>-<case>`, unique within its channel. */
  id: string
  description: string
  channel: WineChannel
  /** A runner, or a word no runner is. */
  runner: string
  host: HostOs
  /** The renderer's positional args exactly as the channel takes them. */
  args: unknown[]
  scenario: Scenario
}

/** What the channel did, in order: a Rust call, a renderer push or a backend bus event. */
export type Effect =
  | { rust: string; args: unknown[] }
  | { push: string; args: unknown[] }
  | { event: string; payload: unknown }

interface LogLine {
  level: 'info' | 'warning' | 'error' | 'debug'
  prefix: string
  text: string
}

export interface WineFactsGolden {
  kind: 'wine_facts'
  channel: WineChannel
  runner: string
  host: HostOs
  description: string
  args: unknown[]
  scenario: Scenario
  effects: Effect[]
  /** The resolved value (`null` for a void) or the message it rejected with (a `TypeError` by name only). */
  reply: { value: unknown } | { threw: string }
  logs: LogLine[]
}

const flush = (): Promise<void> => new Promise((r) => setImmediate(r))

const jsonClone = <T>(value: T): T =>
  JSON.parse(JSON.stringify(value ?? null)) as T

/** Rewrites every string of a JSON value. */
function mapStrings<T>(value: T, map: (text: string) => string): T {
  if (typeof value === 'string') return map(value) as T
  if (Array.isArray(value)) {
    return value.map((entry: unknown) => mapStrings(entry, map)) as T
  }
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        map(k),
        mapStrings(v, map)
      ])
    ) as T
  }
  return value
}

const withRoot = <T>(value: T, root: string): T =>
  mapStrings(value, (text) => text.split('{root}').join(root))

/** The temp root and the repo back to their tokens; a tokenised path is written with forward slashes on every host. */
function tokenise(root: string): (text: string) => string {
  return (text) => {
    const out = text.split(root).join('{root}').split(REPO_ROOT).join('{repo}')
    return out === text ? text : out.split('\\').join('/')
  }
}

function errorText(error: unknown): string {
  // A TypeError's message is the engine's wording of the compiled code, not the program's behaviour.
  if (error instanceof TypeError) return 'TypeError'
  return error instanceof Error ? error.message : String(error)
}

function textOf(message: unknown): string {
  const one = (part: unknown): string => {
    if (typeof part === 'string') return part
    if (part instanceof Error) return errorText(part)
    if (part === undefined) return 'undefined'
    return JSON.stringify(part)
  }
  return Array.isArray(message) ? message.map(one).join(' ') : one(message)
}

/** The profile's roots; `createTestAppPaths` derives every one under `root`. */
const pathsUnder = (root: string): AppPaths => createTestAppPaths(root)

const steamRootUnder = (root: string): string => join(root, 'steam-root')

/** The config documents and the tree, written before anything that reads them exists. */
function seedDisk(scenario: Scenario, paths: AppPaths): void {
  const file = (path: string, text: string) => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  mkdirSync(paths.gamesConfigPath, { recursive: true })
  file(
    paths.configPath,
    JSON.stringify({
      defaultSettings: { ...BASE_GLOBAL, ...scenario.global },
      version: currentGlobalConfigVersion
    })
  )
  for (const [app, entry] of Object.entries(scenario.games ?? {})) {
    file(
      join(paths.gamesConfigPath, `${app}.json`),
      JSON.stringify({
        [app]: entry,
        version: currentGameConfigVersion,
        explicit: true
      })
    )
  }
  for (const entry of scenario.tree ?? []) {
    if (entry.type === 'dir') mkdirSync(entry.path, { recursive: true })
    else file(entry.path, entry.text ?? 'x')
  }
}

/**
 * The production managers and the ten resolvers over the scripted inputs. Every Rust call, push and bus event is added to
 * `effects`.
 */
function buildWorld(scenario: Scenario, root: string, effects: Effect[]) {
  const paths = pathsUnder(root)
  seedDisk(scenario, paths)

  const requestRustInvoke = ((op: string, args: unknown[]) => {
    effects.push({ rust: op, args: jsonClone(args) })
    const script = scenario.rust?.[op]
    if (!script)
      return Promise.reject(new Error(`unscripted rustInvoke: ${op}`))
    if ('error' in script) return Promise.reject(new Error(script.error))
    return Promise.resolve(script.answer)
  }) as unknown as ManagerDeps['requestRustInvoke']
  const sendFrontendMessage = ((channel: string, ...args: unknown[]) => {
    effects.push({ push: channel, args: jsonClone(args) })
  }) as ManagerDeps['sendFrontendMessage']

  const storeRoot = createTestStoreRoot(paths.appFolder)
  const config = createGlobalConfig({
    root: storeRoot,
    paths,
    requestRustInvoke
  })
  const gameConfigs = createGameConfigs({ config, root: storeRoot, paths })
  const fakes = createTestServices({
    storeRoot,
    config,
    gameConfigs,
    paths,
    steamSession: createTestSteamSession({ requestRustInvoke })
  })
  const managers = createStoreManagers({
    stores: fakes.stores,
    storeRoot,
    commandRunner: fakes.commandRunner,
    spawnAsync: fakes.spawnAsync,
    runner: fakes.runner,
    clock: fakes.clock,
    getQueueClient: () => {
      throw new Error('unscripted call: getQueueClient')
    },
    config,
    gameConfigs,
    paths,
    appInfo: fakes.appInfo,
    dialogs: fakes.host.dialogs,
    sendFrontendMessage,
    requestRustInvoke,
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
    const games = scenario.legendary
    fakes.legendaryRuntime.mirror.applySnapshot({
      rev: 1,
      games,
      installed: [],
      allGames: games.map((g) => (g as { app_name: string }).app_name)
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

  // The services `handlers.ts` hands the registration, with its `toolSlices` / `engineSourceFrom` slice.
  const services: BootServices = {
    ...fakes,
    managers,
    host: { ...fakes.host, sendFrontendMessage, requestRustInvoke }
  }
  const engineSource = {
    libraryManagers: services.managers.library,
    config: services.config,
    gameConfigs: services.gameConfigs,
    appInfo: services.appInfo,
    dialogs: services.host.dialogs,
    sendFrontendMessage: services.host.sendFrontendMessage,
    appState: services.host.appState,
    notifications: services.host.notifications,
    onlineMonitor: services.onlineMonitor,
    requestRustInvoke: services.host.requestRustInvoke,
    storeRoot: services.storeRoot,
    paths: services.paths,
    aborts: services.aborts,
    appRuntime: services.appRuntime,
    steamBottle: services.steamBottle,
    steamLaunchRuntime: services.steamLaunchRuntime
  }
  const ipc = createIpcRegistry()
  registerEngineWineResolvers({
    ipc,
    gameConfigs: services.gameConfigs,
    config: services.config,
    managers: services.managers,
    sendFrontendMessage: services.host.sendFrontendMessage,
    appRuntime: services.appRuntime,
    requestRustInvoke: services.host.requestRustInvoke,
    winetricksTarget: (runner, appName, opts) =>
      resolveWinetricksTarget(engineSource, runner, appName, opts),
    gameCommandFacts: (runner, appName, opts) =>
      gatherGameCommandFacts(engineSource, runner, appName, opts),
    steamEngineStateFacts: async (appId) => {
      const { steamEngineStateFacts } =
        await import('backend/storeManagers/steam/engine/steamEngineDeps')
      return steamEngineStateFacts(
        { stores: services.stores, paths: services.paths },
        appId
      )
    }
  })
  services.appRuntime.events.on('gameStatusUpdate', (payload: unknown) => {
    effects.push({ event: 'gameStatusUpdate', payload: jsonClone(payload) })
  })
  return { managers, ipc }
}

/** The five production library managers a case runs over, built from nothing: for the "no fake manager" test. */
export function productionLibrary(): ReturnType<
  typeof createStoreManagers
>['library'] {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-wine-facts-'))
  try {
    return buildWorld({}, root, []).managers.library
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
}

/** Replaces the host inputs for one case and returns the restores. */
function injectHost(host: HostOs, root: string): Array<() => void> {
  const restores: Array<() => void> = []
  for (const [flag, on] of [
    ['isMac', host === 'darwin'],
    ['isWindows', host === 'win32'],
    ['isLinux', host === 'linux'],
    ['isFlatpak', false]
  ] as const) {
    const replaced = jest.replaceProperty(environment, flag, on)
    restores.push(() => replaced.restore())
  }
  // The shell sets the Steam root on every sidecar spawn; the fallback would read the real host OS.
  const saved = (
    ['GAMELIB_STEAM_ROOT_DEFAULT', 'PROGRAMFILES(X86)'] as const
  ).map((key) => [key, process.env[key]] as const)
  process.env.GAMELIB_STEAM_ROOT_DEFAULT = steamRootUnder(root)
  delete process.env['PROGRAMFILES(X86)']
  restores.push(() => {
    for (const [key, value] of saved) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  })
  return restores
}

/** Runs one case through the real registration and records the reply, every effect and the log lines. */
export async function runWineFactsCase(
  testCase: WineFactsCase
): Promise<WineFactsGolden> {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-wine-facts-'))
  const effects: Effect[] = []
  const logs: LogLine[] = []
  const restores = injectHost(testCase.host, root)
  try {
    for (const [level, name] of [
      ['info', 'logInfo'],
      ['warning', 'logWarning'],
      ['error', 'logError'],
      ['debug', 'logDebug']
    ] as const) {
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

    const { ipc } = buildWorld(withRoot(testCase.scenario, root), root, effects)
    const handler = ipc.getHandler(testCase.channel)
    if (!handler) throw new Error(`no registration for ${testCase.channel}`)

    let reply: WineFactsGolden['reply']
    try {
      const value = await handler(undefined, ...withRoot(testCase.args, root))
      reply = { value: jsonClone(value) }
    } catch (error) {
      reply = { threw: errorText(error) }
    }
    // A fire-and-forget body finishes on later ticks.
    await flush()
    await flush()

    return mapStrings<WineFactsGolden>(
      {
        kind: 'wine_facts',
        channel: testCase.channel,
        runner: testCase.runner,
        host: testCase.host,
        description: testCase.description,
        args: testCase.args,
        scenario: testCase.scenario,
        effects,
        reply,
        logs
      },
      tokenise(root)
    )
  } finally {
    for (const restore of restores.reverse()) restore()
    rmSync(root, { recursive: true, force: true })
  }
}

export function writeOrCompareWineFactsGolden(
  testCase: WineFactsCase,
  golden: WineFactsGolden
): void {
  writeOrCompareGolden(`${FAMILY}/${testCase.channel}`, testCase.id, golden, {
    root: FIXTURES_ROOT,
    mode: goldenMode()
  })
}

/** The case ids of each channel, sorted. */
function idsByChannel(cases: readonly WineFactsCase[]) {
  return Object.fromEntries(
    WINE_CHANNELS.map((channel) => [
      channel,
      cases
        .filter((c) => c.channel === channel)
        .map((c) => c.id)
        .sort()
    ])
  ) as Record<WineChannel, string[]>
}

const goldensIn = (channel: string): string[] => {
  const dir = join(FAMILY_DIR, channel)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => name.slice(0, -'.json'.length))
    .sort()
}

/** What the replay needs to rebuild a case's roots from the `{root}` token. */
function manifestRoots() {
  const paths = pathsUnder('{root}')
  return mapStrings(
    {
      userHome: paths.userHome,
      appFolder: paths.appFolder,
      configPath: paths.configPath,
      gamesConfigPath: paths.gamesConfigPath,
      toolsPath: paths.toolsPath,
      steamRootDefault: steamRootUnder('{root}')
    },
    (text) => text.split('\\').join('/')
  )
}

const manifestPath = join(FAMILY_DIR, 'MANIFEST.json')

interface Manifest {
  count: number
  floor: number
  channels: Record<string, number>
}

/**
 * Write mode: records the counts, the floor (never lowered), the roots and the default Wine, and removes goldens no case
 * produces. Compare mode does nothing.
 */
export function syncWineFactsManifest(
  cases: readonly WineFactsCase[],
  floor: number
): void {
  if (goldenMode() !== 'write') return
  const ids = idsByChannel(cases)
  for (const channel of WINE_CHANNELS) {
    const keep = new Set(ids[channel])
    for (const id of goldensIn(channel)) {
      if (!keep.has(id)) rmSync(join(FAMILY_DIR, channel, `${id}.json`))
    }
  }
  const committed = existsSync(manifestPath)
    ? (JSON.parse(readFileSync(manifestPath, 'utf8')) as Manifest)
    : undefined
  mkdirSync(FAMILY_DIR, { recursive: true })
  writeFileSync(
    manifestPath,
    `${JSON.stringify(
      {
        count: cases.length,
        floor: Math.max(committed?.floor ?? 0, floor),
        channels: Object.fromEntries(
          WINE_CHANNELS.filter((c) => ids[c].length > 0).map((c) => [
            c,
            ids[c].length
          ])
        ),
        roots: manifestRoots(),
        defaultWine: WINE,
        baseGlobal: BASE_GLOBAL
      },
      null,
      2
    )}\n`
  )
}

/** The vacuous-pass guard: at or above the floor, unique ids, and exactly one golden on disk per case. */
export function assertWineFactsManifest(
  cases: readonly WineFactsCase[],
  minFloor: number
): void {
  assertAtOrAboveFloor('wine_facts oracle cases', cases.length, minFloor)
  const ids = idsByChannel(cases)
  for (const channel of WINE_CHANNELS) {
    // A case-insensitive disk would fold two ids that differ only in case into one file.
    expect(new Set(ids[channel].map((id) => id.toLowerCase())).size).toBe(
      ids[channel].length
    )
  }
  if (goldenMode() !== 'compare') return
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as Manifest
  assertAtOrAboveFloor(
    'wine_facts oracle manifest floor',
    manifest.floor,
    minFloor
  )
  expect(manifest.count).toBe(cases.length)
  for (const channel of WINE_CHANNELS) {
    expect(manifest.channels[channel] ?? 0).toBe(ids[channel].length)
    expect(goldensIn(channel)).toEqual(ids[channel])
  }
}

/** An empty case list must fail the floor guard. */
export function expectEmptyWineFactsCasesToFail(minFloor: number): void {
  expect(() => assertWineFactsManifest([], minFloor)).toThrow(
    /below the floor|at or above/
  )
}
