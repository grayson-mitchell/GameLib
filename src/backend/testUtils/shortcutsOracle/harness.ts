/**
 * The recorder for the Phase 98.1 shortcut goldens (98.1-03).
 *
 * An oracle test drives the REAL TypeScript behind the six shortcut channels and records what it did as a golden under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/shortcuts/<channel>/<runner>-<host>-<case>.json`: the real
 * `registerShortcutsResolvers`, its deps built as `sidecar/handlers.ts` builds them, the real `resolve*` functions and
 * `shortcutInputs`, the real global config and the five production library managers `createStoreManagers` builds. Nothing in
 * that chain is replaced: only what it reads from outside is scripted (the settings documents and a temp filesystem tree,
 * the Rust-fed mirrors and stores, the `requestRustInvoke` answers, the GOG lookups among them, and the host OS). The Rust
 * input builder (98.1-15) is held to these values.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_SHORTCUTS_GOLDEN=1` writes the goldens from the TypeScript and the
 * default mode compares against them, so a hand edit of a golden fails the compare run.
 *
 * Every case runs in its own temp root; a golden names it `{root}`, with forward slashes, so no golden carries a path of
 * the recording machine. Warnings and errors are recorded as fixed categories, never as their text.
 *
 * The test registers the resolvers ([`RegisterResolvers`]): `shortcutsResolvers.ts` and `humbleshortcuts/shortcuts.ts` are
 * scheduled shims whose importers are a census (`humbleShortcutsShimSchedule`), and a helper under `testUtils/` is not one
 * of them.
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
import { currentGlobalConfigVersion } from 'backend/constants/others'
import { createStoreManagers } from 'backend/storeManagers'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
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

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'shortcuts'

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

/** `GAMELIB_WRITE_SHORTCUTS_GOLDEN=1` writes the goldens, anything else compares. */
function goldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_SHORTCUTS_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

/** The six channels `registerShortcutsResolvers` registers. */
export const SHORTCUT_CHANNELS = [
  'shortcutsExists',
  'addShortcut',
  'removeShortcut',
  'addToSteam',
  'removeFromSteam',
  'isAddedToSteam'
] as const

export type ShortcutChannel = (typeof SHORTCUT_CHANNELS)[number]

export type RunnerWord = 'legendary' | 'gog' | 'nile' | 'sideload' | 'steam'

export type HostOs = 'darwin' | 'linux' | 'win32'

/** The stored global settings of every case, under a case's own `global` keys. */
const BASE_GLOBAL = {
  language: 'en',
  addDesktopShortcuts: true,
  addStartMenuShortcuts: false,
  addSteamShortcuts: false,
  defaultSteamPath: '{root}/steam'
}

/** One file of the temp tree; `path` starts with `{root}/`. */
export interface TreeEntry {
  path: string
  type: 'dir' | 'file'
}

/** What one scripted Rust op answers: a value or a rejection. */
export type RustScript = { answer: unknown } | { error: string }

/** The inputs read from outside. Every string carrying a path names the temp root as `{root}`. */
export interface Scenario {
  /** Keys of the stored global `config.json` over the base ones; a `null` value removes the base key. */
  global?: Record<string, unknown>
  legendary?: object[]
  gog?: object[]
  nile?: object[]
  sideload?: object[]
  steam?: { library: object[]; metadata?: Record<string, object> }
  tree?: TreeEntry[]
  /** The answer per Rust op. An op a case calls without a script fails the oracle's test. */
  rust?: Record<string, RustScript>
}

export interface ShortcutsCase {
  /** The golden's file name, `<runner>-<host>-<case>`, unique within its channel. */
  id: string
  description: string
  channel: ShortcutChannel
  runner: RunnerWord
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
  level: 'warning' | 'error'
  category: string
}

export interface ShortcutsGolden {
  kind: 'shortcuts'
  channel: ShortcutChannel
  runner: RunnerWord
  host: HostOs
  description: string
  args: unknown[]
  scenario: Scenario
  effects: Effect[]
  /** The resolved value, `nothing` for a handle that resolves `undefined`, or the message it rejected with. */
  reply: { value: unknown } | { nothing: true } | { threw: string }
  /** The warnings and errors it logged, by category. */
  logs: LogLine[]
}

/** Registers the six resolvers on `ipc` over `services`, as `handlers.ts` does. */
export type RegisterResolvers = (
  ipc: ReturnType<typeof createIpcRegistry>,
  services: BootServices
) => void

/** The log lines the channels are known to write, by their fixed opening words. */
const LOG_CATEGORIES: Array<[opening: string, category: string]> = [
  ['Could not read the GOG executable for', 'gog-executable-lookup-failed'],
  [
    'Could not read the GOG product API icon for',
    'gog-product-icon-lookup-failed'
  ],
  ['Could not get game info for', 'game-info-missing'],
  ['SteamGame.getGameInfo(): double cache miss', 'steam-library-miss'],
  ['Could not find game with id', 'game-not-in-library']
]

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

/** The temp root back to its token; a tokenised path is written with forward slashes on every host. */
function tokenise(root: string): (text: string) => string {
  return (text) => {
    const out = text.split(root).join('{root}')
    return out === text ? text : out.split('\\').join('/')
  }
}

function categoryOf(message: unknown): string {
  const first = Array.isArray(message) ? (message as unknown[])[0] : message
  const text = typeof first === 'string' ? first : String(first)
  const known = LOG_CATEGORIES.find(([opening]) => text.startsWith(opening))
  return known ? known[1] : `other: ${text}`
}

const pathsUnder = (root: string): AppPaths => createTestAppPaths(root)

const steamRootUnder = (root: string): string => join(root, 'steam-root')

/** The config document and the tree, written before anything that reads them exists. */
function seedDisk(scenario: Scenario, paths: AppPaths, root: string): void {
  const file = (path: string, text: string) => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  mkdirSync(paths.gamesConfigPath, { recursive: true })
  const settings = Object.fromEntries(
    Object.entries({
      ...withRoot(BASE_GLOBAL, root),
      ...scenario.global
    }).filter(([, value]) => value !== null)
  )
  file(
    paths.configPath,
    JSON.stringify({
      defaultSettings: settings,
      version: currentGlobalConfigVersion
    })
  )
  for (const entry of scenario.tree ?? []) {
    if (entry.type === 'dir') mkdirSync(entry.path, { recursive: true })
    else file(entry.path, 'x')
  }
}

/**
 * The production managers, and the services the resolvers are registered over, on the scripted inputs. Every Rust call,
 * push and bus event is added to `effects`.
 */
function buildWorld(scenario: Scenario, root: string, effects: Effect[]) {
  const paths = pathsUnder(root)
  seedDisk(scenario, paths, root)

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

  const services: BootServices = {
    ...fakes,
    managers,
    host: { ...fakes.host, sendFrontendMessage, requestRustInvoke }
  }
  services.appRuntime.events.on('gameStatusUpdate', (payload: unknown) => {
    effects.push({ event: 'gameStatusUpdate', payload: jsonClone(payload) })
  })
  return services
}

/** The five production library managers a case runs over, built from nothing: for the "no fake manager" test. */
export function productionLibrary(): ReturnType<
  typeof createStoreManagers
>['library'] {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-shortcuts-'))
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
  // `shortcutInputs` reads `process.platform` itself.
  const platform = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', { value: host })
  restores.push(() => {
    if (platform) Object.defineProperty(process, 'platform', platform)
  })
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

/** Runs one case through the real registration and records the reply, every effect and the logged categories. */
export async function runShortcutsCase(
  testCase: ShortcutsCase,
  register: RegisterResolvers
): Promise<ShortcutsGolden> {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-shortcuts-'))
  const effects: Effect[] = []
  const logs: LogLine[] = []
  const restores = injectHost(testCase.host, root)
  try {
    for (const [level, name] of [
      ['warning', 'logWarning'],
      ['error', 'logError']
    ] as const) {
      const spy = jest
        .spyOn(logger, name)
        .mockImplementation((message: unknown, _options?: unknown) => {
          logs.push({ level, category: categoryOf(message) })
        })
      restores.push(() => spy.mockRestore())
    }

    const services = buildWorld(
      withRoot(testCase.scenario, root),
      root,
      effects
    )
    const ipc = createIpcRegistry()
    register(ipc, services)
    const handler = ipc.getHandler(testCase.channel)
    if (!handler) throw new Error(`no registration for ${testCase.channel}`)

    let reply: ShortcutsGolden['reply']
    try {
      const value = await handler(undefined, ...testCase.args)
      reply =
        value === undefined ? { nothing: true } : { value: jsonClone(value) }
    } catch (error) {
      reply = {
        threw: error instanceof Error ? error.message : String(error)
      }
    }
    // A fire-and-forget body finishes on later ticks.
    await flush()
    await flush()

    return mapStrings<ShortcutsGolden>(
      {
        kind: 'shortcuts',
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

export function writeOrCompareShortcutsGolden(
  testCase: ShortcutsCase,
  golden: ShortcutsGolden
): void {
  writeOrCompareGolden(`${FAMILY}/${testCase.channel}`, testCase.id, golden, {
    root: FIXTURES_ROOT,
    mode: goldenMode()
  })
}

/** The case ids of each channel, sorted. */
function idsByChannel(cases: readonly ShortcutsCase[]) {
  return Object.fromEntries(
    SHORTCUT_CHANNELS.map((channel) => [
      channel,
      cases
        .filter((c) => c.channel === channel)
        .map((c) => c.id)
        .sort()
    ])
  ) as Record<ShortcutChannel, string[]>
}

const goldensIn = (channel: string): string[] => {
  const dir = join(FAMILY_DIR, channel)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => name.slice(0, -'.json'.length))
    .sort()
}

const manifestPath = join(FAMILY_DIR, 'MANIFEST.json')

interface Manifest {
  count: number
  floor: number
  channels: Record<string, number>
}

/**
 * Write mode: records the counts, the floor (never lowered), the roots and the base settings, and removes goldens no case
 * produces. Compare mode does nothing.
 */
export function syncShortcutsManifest(
  cases: readonly ShortcutsCase[],
  floor: number
): void {
  if (goldenMode() !== 'write') return
  const ids = idsByChannel(cases)
  for (const channel of SHORTCUT_CHANNELS) {
    const keep = new Set(ids[channel])
    for (const id of goldensIn(channel)) {
      if (!keep.has(id)) rmSync(join(FAMILY_DIR, channel, `${id}.json`))
    }
  }
  const committed = existsSync(manifestPath)
    ? (JSON.parse(readFileSync(manifestPath, 'utf8')) as Manifest)
    : undefined
  const paths = pathsUnder('{root}')
  mkdirSync(FAMILY_DIR, { recursive: true })
  writeFileSync(
    manifestPath,
    `${JSON.stringify(
      {
        count: cases.length,
        floor: Math.max(committed?.floor ?? 0, floor),
        channels: Object.fromEntries(
          SHORTCUT_CHANNELS.filter((c) => ids[c].length > 0).map((c) => [
            c,
            ids[c].length
          ])
        ),
        roots: mapStrings(
          {
            userHome: paths.userHome,
            appFolder: paths.appFolder,
            configPath: paths.configPath,
            steamRootDefault: steamRootUnder('{root}')
          },
          (text) => text.split('\\').join('/')
        ),
        baseGlobal: BASE_GLOBAL
      },
      null,
      2
    )}\n`
  )
}

/** The vacuous-pass guard: at or above the floor, unique ids, and exactly one golden on disk per case. */
export function assertShortcutsManifest(
  cases: readonly ShortcutsCase[],
  minFloor: number
): void {
  assertAtOrAboveFloor('shortcuts oracle cases', cases.length, minFloor)
  const ids = idsByChannel(cases)
  for (const channel of SHORTCUT_CHANNELS) {
    // A case-insensitive disk would fold two ids that differ only in case into one file.
    expect(new Set(ids[channel].map((id) => id.toLowerCase())).size).toBe(
      ids[channel].length
    )
  }
  if (goldenMode() !== 'compare') return
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as Manifest
  assertAtOrAboveFloor(
    'shortcuts oracle manifest floor',
    manifest.floor,
    minFloor
  )
  expect(manifest.count).toBe(cases.length)
  for (const channel of SHORTCUT_CHANNELS) {
    expect(manifest.channels[channel] ?? 0).toBe(ids[channel].length)
    expect(goldensIn(channel)).toEqual(ids[channel])
  }
}

/** An empty case list must fail the floor guard. */
export function expectEmptyShortcutsCasesToFail(minFloor: number): void {
  expect(() => assertShortcutsManifest([], minFloor)).toThrow(
    /below the floor|at or above/
  )
}
