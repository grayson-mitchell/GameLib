/**
 * The bottle rig for the per-game bridge bottle lifecycle oracle (Phase 96-11): fixture bottle trees under the fake
 * HOME, a scripted engine host over `fakeBottleRust.ts`, a scripted `spawnAsync` and the per-call bottle-name census.
 *
 * Nothing here touches CrossOver or a process. Every bottle is a directory inside the profile's fake HOME, every engine
 * op (`engine_bottle_*`, the CrossOver bin-dir lookup) is answered by a scripted function the harness records, and the
 * two programs the lifecycle spawns itself (`cxbottle --create` and `wineserver -k`) are answered by scripted replies
 * that, at most, write or delete a fixture directory (T-96-24). The census (`bottleNamesTouched`) and the tree digest
 * (`treeDigest`) are what the oracle uses to prove a sibling `GameLibSteamBridge-<otherId>` bottle was never named and
 * never changed (T-96-25).
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync
} from 'fs'
import { basename, join, relative, sep } from 'path'
import {
  RUST_ENGINE_BOTTLE_CANCEL_CREATE,
  RUST_ENGINE_BOTTLE_CREATE_FALLBACK,
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_BOTTLE_RECONCILE_MARKER,
  RUST_ENGINE_BOTTLE_RECORD_CROSSOVER,
  RUST_ENGINE_BOTTLE_RECORD_PINNED,
  RUST_ENGINE_BOTTLE_REMOVE_CREATED,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR
} from 'common/types/sidecarTransport'
import type { GameSettings } from 'common/types'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { BottleLifecycleDeps } from 'backend/storeManagers/steam/bridgeBottleLifecycle'
import { createFakeBottleRust } from 'backend/testUtils/fakeBottleRust'
import {
  seedFiles,
  type GoldenStep,
  type RecordedRust,
  type SteamBridgeOracleProfile
} from './harness'
import { seedBridgeBottle } from './fixtureTrees'

/** A CrossOver `bin` directory that does not exist on disk: the engine host answers for it. */
export const CROSSOVER_BIN_DIR =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

/** The per-game bottle name of an app. */
export const bridgeBottleNameOf = (appId: string): string =>
  `GameLibSteamBridge-${appId}`

/** `<HOME>/Library/Application Support/CrossOver/Bottles`: where the per-game bottles live. */
export const bottlesRootOf = (home: string): string =>
  join(home, 'Library', 'Application Support', 'CrossOver', 'Bottles')

const PLAIN_BOTTLE_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]*$/

/** A bottle name is one plain segment before any fixture directory is written or removed for it. */
function plainBottleDir(home: string, name: unknown): string {
  if (typeof name !== 'string' || !PLAIN_BOTTLE_NAME.test(name)) {
    throw new Error(`bottleRig: ${JSON.stringify(name)} is not a plain name`)
  }
  return join(bottlesRootOf(home), name)
}

/** Writes the two files that make a bottle directory a provisioned one, as `cxbottle --create` leaves it. */
function writeCreatedBottle(home: string, name: unknown): void {
  const dir = plainBottleDir(home, name)
  mkdirSync(join(dir, 'drive_c'), { recursive: true })
  writeFileSync(join(dir, 'cxbottle.conf'), '[Bottle]\n')
  writeFileSync(join(dir, 'drive_c', '.gamelib-fixture'), 'created\n')
}

/**
 * Seeds one fixture bottle per id (`cxbottle.conf`, the app manifest and one game file, through `seedBridgeBottle`),
 * then re-baselines the profile so the first recorded step does not report them as created. Returns the `seed.files`
 * a golden case holds (path relative to `<HOME>`, content), so a Rust replay seeds the same tree.
 */
export function seedBridgeBottles(
  profile: SteamBridgeOracleProfile,
  ids: readonly string[]
): Record<string, string> {
  for (const id of ids) {
    seedBridgeBottle(profile.home, id, {
      installdir: `Game${id}`,
      files: { 'game.bin': `game data of ${id}\n` }
    })
  }
  seedFiles(profile, {})
  const files: Record<string, string> = {}
  const walk = (dir: string): void => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else {
        const rel = relative(profile.home, full).split(sep).join('/')
        files[rel] = readFileSync(full, 'utf8')
          .split(profile.home)
          .join('<HOME>')
      }
    }
  }
  walk(bottlesRootOf(profile.home))
  return Object.fromEntries(
    Object.entries(files).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  )
}

/** A bottle directory with no `cxbottle.conf`: present on disk, never provisioned. Returns its `seed.files` entry. */
export function seedBareBottleDir(
  profile: SteamBridgeOracleProfile,
  appId: string
): Record<string, string> {
  const dir = plainBottleDir(profile.home, bridgeBottleNameOf(appId))
  mkdirSync(join(dir, 'drive_c'), { recursive: true })
  writeFileSync(join(dir, 'drive_c', '.gamelib-bare'), 'bare\n')
  seedFiles(profile, {})
  return {
    [`${relative(profile.home, join(dir, 'drive_c', '.gamelib-bare'))
      .split(sep)
      .join('/')}`]: 'bare\n'
  }
}

/**
 * A sorted, path-and-size listing of `dir` (a directory is `path/`, a file `path size`), so a test can prove a bottle
 * unchanged by comparing two listings. A missing directory lists as `[]`.
 */
export function treeDigest(dir: string): string[] {
  const out: string[] = []
  const walk = (current: string): void => {
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const full = join(current, entry.name)
      const rel = relative(dir, full).split(sep).join('/')
      if (entry.isDirectory()) {
        out.push(`${rel}/`)
        walk(full)
      } else {
        out.push(`${rel} ${statSync(full).size}`)
      }
    }
  }
  if (existsSync(dir)) walk(dir)
  return out.sort()
}

/**
 * Every bottle name a step named to an engine: the `bottleName` of each recorded Rust request, any
 * `GameLibSteamBridge-<id>` spelled in a Rust request or a spawn's argv, and the `WINEPREFIX` bottle of each spawn.
 * Sorted, unique.
 */
export function bottleNamesTouched(
  step: Pick<GoldenStep, 'rust' | 'spawns'>,
  prefixes: readonly string[]
): string[] {
  const names = new Set<string>(prefixes)
  const collect = (value: unknown): void => {
    if (Array.isArray(value)) value.forEach(collect)
    else if (value && typeof value === 'object') {
      for (const [key, inner] of Object.entries(value)) {
        if (key === 'bottleName' && typeof inner === 'string') names.add(inner)
        collect(inner)
      }
    }
  }
  collect(step.rust.map((r: RecordedRust) => r.args))
  const text = JSON.stringify([step.rust, step.spawns.map((s) => s.argv)])
  for (const match of text.match(/GameLibSteamBridge-[0-9A-Za-z_]+/g) ?? []) {
    names.add(match)
  }
  return [...names].sort()
}

/** The engine channels the lifecycle can reach, each scripted so none rejects as unscripted. */
const ENGINE_CHANNELS = [
  RUST_ENGINE_BOTTLE_CANCEL_CREATE,
  RUST_ENGINE_BOTTLE_CREATE_FALLBACK,
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_BOTTLE_RECONCILE_MARKER,
  RUST_ENGINE_BOTTLE_RECORD_CROSSOVER,
  RUST_ENGINE_BOTTLE_RECORD_PINNED,
  RUST_ENGINE_BOTTLE_REMOVE_CREATED,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR
] as const

export interface EngineHostScript {
  /** Answers per channel, by name; each wins over the default. */
  others?: Record<string, (arg: unknown) => unknown>
  /** Where CrossOver is: a path, or `null` for "not installed". Default {@link CROSSOVER_BIN_DIR}. */
  crossoverBinDir?: string | null
  /**
   * Fires inside the `engine_bottle_create_fallback` reply, before it answers (a case aborts the step's controller
   * here, so the cancel call is recorded mid-create). Answers `true` when it aborted: the creation then answers the
   * cancelled outcome Rust answers (`provision-aborted`) and writes no bottle.
   */
  onCreateFallback?: () => boolean
}

/**
 * Scripts every engine channel on the profile's Rust seam over `fakeBottleRust.ts`: the harness records each request,
 * the fake answers it. The two channels whose real effect is on the bottle directory also touch the fixture: the
 * fallback creation writes the new bottle's files and the created-bottle discard removes its directory (inside the
 * Bottles root, one plain name), so a recorded step's `files` shows what Rust would have done.
 */
export function scriptEngineHost(
  profile: SteamBridgeOracleProfile,
  script: EngineHostScript = {}
): void {
  const binDir =
    script.crossoverBinDir === undefined
      ? CROSSOVER_BIN_DIR
      : script.crossoverBinDir
  const others: Record<string, (arg: unknown) => unknown> = {
    [RUST_ENGINE_BOTTLE_CREATE_FALLBACK]: (arg) => {
      if (script.onCreateFallback?.()) {
        return {
          status: 'error',
          errorCode: 'provision-aborted',
          error: 'bottle creation cancelled'
        }
      }
      writeCreatedBottle(
        profile.home,
        (arg as { bottleName?: unknown }).bottleName
      )
      return { status: 'done', createdHere: true }
    },
    [RUST_ENGINE_BOTTLE_REMOVE_CREATED]: (arg) => {
      const name = (arg as { bottleName?: unknown }).bottleName
      // Rust's safety guard refuses a name that is not one plain segment and answers `false` (the contract of
      // `removeCreatedBottleDir`); the fixture removes nothing for it.
      if (typeof name !== 'string' || !PLAIN_BOTTLE_NAME.test(name)) {
        return false
      }
      rmSync(plainBottleDir(profile.home, name), {
        recursive: true,
        force: true
      })
      return true
    },
    ...script.others
  }
  const fake = createFakeBottleRust({
    others,
    crossoverBinDir: () => binDir ?? undefined
  })
  for (const channel of ENGINE_CHANNELS) {
    profile.scriptRust(channel, (args: unknown) =>
      (fake.requestRustInvoke as (c: string, a: unknown) => unknown)(
        channel,
        args
      )
    )
  }
}

export interface BottleSpawnScript {
  /** `cxbottle --create`: writes the bottle (default), writes nothing, is killed by its cap, or cannot start. */
  create?: 'creates' | 'no-conf' | 'times-out' | 'throws'
  /** `wineserver -k`: completes (default), is killed by its cap, or cannot start. */
  kill?: 'ok' | 'times-out' | 'throws'
  /**
   * Fires inside the `cxbottle --create` reply, after the bottle is written (a case aborts the step's controller here).
   * Answers `true` when it aborted: the spawn then answers the code a killed spawn answers (`null`, no cap hit).
   */
  onCreate?: () => boolean
}

/**
 * The `spawnAsync` the lifecycle is handed. Every run goes through the profile's recorded helper-run seam
 * (`argv` and the timeout), with the `WINEPREFIX` bottle of the run kept apart (the full environment is never
 * recorded, it carries the developer's own). A `cxbottle --create` run writes the fixture bottle the way CrossOver
 * would, and any program but those two is refused by name.
 */
export function createBottleSpawn(
  profile: SteamBridgeOracleProfile,
  script: BottleSpawnScript = {}
): { spawnAsync: SpawnAsync; prefixes: string[] } {
  const prefixes: string[] = []
  const handler =
    (cwdHome: string) =>
    (argv: string[]): unknown => {
      const program = basename(argv[0] ?? '')
      if (program === 'cxbottle' && argv.includes('--create')) {
        const mode = script.create ?? 'creates'
        if (mode === 'throws') throw new Error('spawn cxbottle ENOENT')
        if (mode === 'times-out') {
          return { code: null, stdout: '', stderr: '', timedOut: true }
        }
        if (mode === 'no-conf') {
          return { code: 1, stdout: '', stderr: 'cxbottle: scripted failure' }
        }
        writeCreatedBottle(cwdHome, argv[argv.indexOf('--bottle') + 1])
        if (script.onCreate?.()) {
          return { code: null, stdout: '', stderr: '' }
        }
        return { code: 0, stdout: '', stderr: '' }
      }
      if (program === 'wineserver' && argv[argv.length - 1] === '-k') {
        const mode = script.kill ?? 'ok'
        if (mode === 'throws') throw new Error('spawn wineserver ENOENT')
        if (mode === 'times-out') {
          return { code: null, stdout: '', stderr: '', timedOut: true }
        }
        return { code: 0, stdout: '', stderr: '' }
      }
      throw new Error(`bottleRig: unscripted program ${argv.join(' ')}`)
    }
  const spawnAsync: SpawnAsync = async (command, args, options) => {
    const prefix = options?.env?.WINEPREFIX
    if (prefix) prefixes.push(basename(prefix))
    profile.scriptSpawn(handler(profile.home))
    return (await profile.runHelper(
      [command, ...args],
      options?.timeout
    )) as Awaited<ReturnType<SpawnAsync>>
  }
  return { spawnAsync, prefixes }
}

export interface BottleDepsOptions {
  /** The settings the lifecycle's guard and the fallback creation read (`wineCrossoverBottle`, ...). */
  settings?: Partial<GameSettings>
  /** The Phase 17 bottle name the dedicated store holds, when a case has one. */
  storedBottleName?: string
  /** A registered DRM runner per appId: the `bin` directory its wineserver lives in. */
  drmRunnerBinDirs?: Record<string, string>
  spawn?: BottleSpawnScript
  engine?: EngineHostScript
}

/** The `BottleLifecycleDeps` over the profile: fixture HOME, scripted engine host, scripted spawn. */
export function createBottleDeps(
  profile: SteamBridgeOracleProfile,
  options: BottleDepsOptions = {}
): { deps: BottleLifecycleDeps; prefixes: string[] } {
  scriptEngineHost(profile, options.engine)
  const { spawnAsync, prefixes } = createBottleSpawn(profile, options.spawn)
  const drm = options.drmRunnerBinDirs ?? {}
  const deps = {
    spawnAsync,
    runner: {
      run: () => Promise.reject(new Error('bottleRig: no process runner'))
    },
    paths: { userHome: profile.home },
    requestRustInvoke: profile.requestRustInvoke,
    config: { getSettings: () => (options.settings ?? {}) as GameSettings },
    steamBottle: {
      configStore: () => ({
        get_nodefault: (key: string) =>
          key === 'bottleName' ? options.storedBottleName : undefined
      }),
      persistedWineBins: () => []
    },
    steamLaunchRuntime: {
      drmRunners: {
        getDrmBridgeRunner: (appId: string) =>
          appId in drm
            ? { runner: {}, form: 'fixture', kind: 'drm' }
            : undefined,
        drmRunnerBinDir: (appId: string) => drm[appId]
      }
    }
  } as unknown as BottleLifecycleDeps
  return { deps, prefixes }
}

/**
 * The `{ level, message }` list of `logInfo`, `logWarning` and `logError` calls since the last take, in call order
 * across the three. All three must be the `jest.fn()`s of the test's `backend/logger` mock.
 */
export function captureBottleLogs(mocks: {
  info: unknown
  warn: unknown
  error: unknown
}): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', mocks.info as jest.Mock<unknown, [unknown]>],
    ['warn', mocks.warn as jest.Mock<unknown, [unknown]>],
    ['error', mocks.error as jest.Mock<unknown, [unknown]>]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

/**
 * Virtual time for the settle cases: fakes `setTimeout`, `clearTimeout` and `Date` (the harness pinned `Date` only),
 * from the instant the harness left the clock at. Ticks, immediates and microtasks stay real, so a scripted engine
 * answer still lands. The harness's own disposer returns the real timers.
 */
export function useBottleVirtualTimers(): void {
  jest.useFakeTimers({
    now: Date.now(),
    doNotFake: [
      'hrtime',
      'nextTick',
      'performance',
      'queueMicrotask',
      'requestAnimationFrame',
      'cancelAnimationFrame',
      'requestIdleCallback',
      'cancelIdleCallback',
      'setImmediate',
      'clearImmediate',
      'setInterval',
      'clearInterval'
    ]
  })
}

/** Moves virtual time forward by `ms`, then lets the promise chains a fired timer started settle. */
export async function advanceBottleTime(ms: number): Promise<void> {
  await jest.advanceTimersByTimeAsync(ms)
  for (let i = 0; i < 3; i += 1) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}
