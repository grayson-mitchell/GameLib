/**
 * The recorder of the Phase 98.3 bridge driver goldens (98.3-01).
 *
 * The test beside it drives the real TypeScript drivers (the bridge install, verify, update, the download hand-off and
 * the demoted native orphan) through this rig and records what each did under
 * `src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/<family>/<case>.json`; the Rust orchestrator is held to
 * those recordings. No golden is typed by hand: `GAMELIB_WRITE_BRIDGE_DRIVER_GOLDEN=1` writes them from the TypeScript,
 * and every other run compares. Temporary: each family's part is deleted in the plan that deletes its TypeScript.
 *
 * The case shape is the crate loader's (`tests/common/mod.rs`): `{ family, case, tag, platform, seed: { config, library,
 * stores, files }, steps: [{ op, input, result, rust, emits, bus, opens, spawns, files, atMs, notifies? }] }`.
 * `rust` is one ordered list: the rustInvoke calls with their args and replies, and between them the pseudo-entries for
 * what the driver asked of something that is not a channel (`lease_acquire`, `lease_release`, `restore_pin_engine`, the
 * hand-off's collaborators and Stop). Paths under the profile are spelled `<HOME>`, random cancel ids `<id-N>` and the
 * current built-in engine pin `<CURRENT_PIN>`.
 *
 * Two-profile rule: isolated only. Every case runs on a fresh `createFakeHomeProfile()` with every `AppPaths` root under
 * it, the platform is macOS on every host, the Rust side is scripted per case (an unscripted channel rejects by name) and
 * nothing is spawned. There is no real-profile arm: a recording must not depend on what the operator has installed.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  realpathSync,
  writeFileSync
} from 'fs'
import { dirname, join, relative } from 'path'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import enginePins from 'common/enginePins.json'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createInertTestSteamUser,
  createTestSteamUser
} from 'backend/testUtils/testSteamUser'
import {
  createTestManagerDeps,
  createTestManagers,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import type { GoldenMode } from 'backend/testUtils/goldenIo'
import type { RequestRustInvoke } from 'backend/host'
import type { ManagerDeps } from 'backend/services/types'
import type { GameInfo, Runner } from 'common/types'

/** The repo root. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** The fixtures root of the crate that replays these families; `goldenIo` adds `golden/<family>`. */
export const FIXTURES_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures'
)

/** `GAMELIB_WRITE_BRIDGE_DRIVER_GOLDEN=1` writes the goldens, anything else compares. */
export function bridgeDriverGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_BRIDGE_DRIVER_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

/** The options every `goldenIo` call of this recorder takes. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return { root: FIXTURES_ROOT, mode: bridgeDriverGoldenMode() }
}

/** The synthetic app every driver case is about. */
export const APP_ID = '730'
export const TITLE = 'Oracle Game'

export interface RecordedRust {
  channel: string
  args: unknown[]
  reply?: unknown
  reject?: string
}

/** A scripted reply: a value, or a function of the call's args (it may throw, or return a promise). */
export type Reply = unknown

export interface GoldenStep {
  op: string
  input: unknown
  result: unknown
  rust: RecordedRust[]
  emits: { channel: string; args: unknown[] }[]
  bus: { event: string; payload: unknown }[]
  opens: string[]
  spawns: never[]
  files: { created: string[]; removed: string[] }
  atMs: number
  notifies?: { title: string; body: string }[]
}

export interface GoldenSeed {
  config: Record<string, unknown>
  library: Record<string, unknown> | null
  stores: Record<string, unknown>
  files: Record<string, string>
}

export interface GoldenCase {
  family: string
  case: string
  tag: 'none'
  platform: 'darwin'
  seed: GoldenSeed
  steps: GoldenStep[]
}

/**
 * The members of `SteamGameHandle` the drivers read. Typed here, and cast by the recorder test, so this file imports no
 * module the deletion schedules count: the product code (`installBridgeGame` through `installBottleOrBridge`, and the
 * rest) is imported by the recorder test alone.
 */
export interface DriverHandle {
  readonly appId: string
  readonly deps: ManagerDeps
  getGameInfo(): GameInfo
  findGameInfo(): GameInfo
  restorePinEngine: (pin: unknown) => Promise<null>
}

export interface DriverRig {
  readonly home: string
  readonly deps: ManagerDeps
  readonly handle: DriverHandle
  /** The ordered calls of the current step. */
  readonly rust: RecordedRust[]
  /** Every `logWarning` of the current step, as one line each. */
  readonly warnings: string[]
  /** The toasts of the current step. */
  readonly notifies: { title: string; body: string }[]
  readonly requestRustInvoke: RequestRustInvoke
  /** Scripts a channel. Several replies are used in order, the last one repeating. */
  script(channel: string, ...replies: Reply[]): void
  /** Appends a pseudo-entry: something the driver asked for that is not a rustInvoke channel. */
  note(channel: string, args: unknown[], reply?: unknown): RecordedRust
  /** The next lease answers this refusal word instead of a lease. */
  refuseLease(reason: string): void
  /** Writes the app's own bridge bottle (`cxbottle.conf`), which makes it ready. */
  seedReadyBottle(appId?: string): void
  /** Writes the `steam_metadata.<appId>` entry. */
  seedMetadata(entry: Record<string, unknown>, appId?: string): void
  metadataEntry(appId?: string): unknown
  /** The frames of one status the driver itself sent in the current step. */
  statusFrames(status: string): number
  /** Closes the step: everything recorded since the last one, normalised. */
  step(op: string, input: unknown, result: unknown): GoldenStep
  /** The case, with what the rig seeded. */
  goldenCase(
    family: string,
    caseId: string,
    config: Record<string, unknown>,
    steps: GoldenStep[]
  ): GoldenCase
}

export interface DriverRigOptions {
  /** `isAppleSiliconMac`; default true. */
  appleSilicon?: boolean
  /** The library mirror could not be read, so the known installs are unreadable. */
  libraryUnreadable?: boolean
  /** The bottle settings store could not be read, so no removal fact can be built. */
  removalFactsUnreadable?: boolean
}

const plain = <T>(value: T): T =>
  value === undefined ? (null as T) : (JSON.parse(JSON.stringify(value)) as T)

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

/** Another installed title, so the removal facts carry a known install that is not the app's own. */
function otherGame(home: string): GameInfo {
  return {
    app_name: 'other-title',
    runner: 'gog',
    is_installed: true,
    install: { install_path: join(home, 'Games', 'Other Title') }
  } as unknown as GameInfo
}

function listFiles(root: string): string[] {
  const out: string[] = []
  const walk = (dir: string): void => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else out.push(`<HOME>/${relative(root, full).split('\\').join('/')}`)
    }
  }
  walk(root)
  return out.sort()
}

/** `<HOME>` for the profile root, and `<id-N>` for each random cancel id in order of first appearance. */
function createNormaliser(home: string): <T>(value: T) => T {
  const ids = new Map<string, string>()
  const real = realpathSync(home)
  return <T>(value: T): T => {
    let text = JSON.stringify(value)
    for (const spelling of [real, home])
      text = text.split(spelling).join('<HOME>')
    // The shipped pin moves with a release; the replay substitutes its own.
    text = text.split(enginePins.current.id).join('<CURRENT_PIN>')
    text = text.replace(
      /(?:ee-)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g,
      (id) => {
        const known = ids.get(id) ?? `<id-${ids.size + 1}>`
        ids.set(id, known)
        return known
      }
    )
    return JSON.parse(text) as T
  }
}

/** Runs `fn` over a fresh rig and disposes the profile, the platform and the log spy, whatever `fn` did. */
export async function withDriverRig<T>(
  fn: (rig: DriverRig) => Promise<T>,
  options: DriverRigOptions = {}
): Promise<T> {
  const fake = createFakeHomeProfile({ prefix: 'gamelib-bridgedriver-oracle-' })
  const replaced = [
    jest.replaceProperty(environment, 'isMac', true),
    jest.replaceProperty(environment, 'isLinux', false),
    jest.replaceProperty(environment, 'isWindows', false),
    jest.replaceProperty(
      environment,
      'isAppleSiliconMac',
      options.appleSilicon ?? true
    )
  ]
  const warnings: string[] = []
  const warnSpy = jest.spyOn(logger, 'logWarning').mockImplementation(((
    message: unknown
  ) => {
    const parts = Array.isArray(message) ? message : [message]
    warnings.push(parts.map((part) => messageOf(part)).join(' '))
  }) as typeof logger.logWarning)
  try {
    return await fn(createRig(fake.root, warnings, options))
  } finally {
    warnSpy.mockRestore()
    for (const r of replaced) r.restore()
    fake.dispose()
  }
}

function createRig(
  home: string,
  warnings: string[],
  options: DriverRigOptions
): DriverRig {
  const userData = join(home, 'userData')
  mkdirSync(userData, { recursive: true })
  const paths = createTestAppPaths(home, {
    userHome: home,
    appRoot: join(home, 'app'),
    heroicInstallPath: join(home, 'Games', 'GameLib'),
    defaultWinePrefixDir: join(home, 'Games', 'GameLib', 'Prefixes'),
    defaultWinePrefix: join(home, 'Games', 'GameLib', 'Prefixes', 'default'),
    sharedWinePrefix: join(home, 'Games', 'GameLib', 'Prefixes', 'shared'),
    publicDir: join(home, 'app', 'public'),
    exe: join(home, 'GameLib'),
    userData,
    appData: join(home, 'appData')
  })

  const rust: RecordedRust[] = []
  const emits: GoldenStep['emits'] = []
  const bus: GoldenStep['bus'] = []
  const notifies: { title: string; body: string }[] = []
  const scripts = new Map<string, Reply[]>()
  const seedFiles: Record<string, string> = {}
  const seededStores: Record<string, unknown> = {}
  let refusal: string | null = null
  const normalise = createNormaliser(home)

  const note = (
    channel: string,
    args: unknown[],
    reply?: unknown
  ): RecordedRust => {
    const entry: RecordedRust = { channel, args: plain(args) }
    if (reply !== undefined) entry.reply = plain(reply)
    rust.push(entry)
    return entry
  }

  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    const entry = note(channel, args)
    const queue = scripts.get(channel)
    if (!queue) {
      entry.reject = `unscripted rust channel: ${channel}`
      return Promise.reject(new Error(entry.reject))
    }
    const script = queue.length > 1 ? queue.shift() : queue[0]
    let produced: unknown
    try {
      produced =
        typeof script === 'function'
          ? (script as (a: unknown[]) => unknown)(args)
          : script
    } catch (error) {
      entry.reject = messageOf(error)
      return Promise.reject(new Error(entry.reject))
    }
    return Promise.resolve(produced).then(
      (reply) => {
        entry.reply = plain(reply)
        return reply
      },
      (error: unknown) => {
        entry.reject = messageOf(error)
        throw error
      }
    )
  }) as unknown as RequestRustInvoke

  const stores = createTestStores({}, createTestStoreRoot(userData))
  const config = createTestGlobalConfig({})

  const libraryGames: Partial<Record<Runner, GameInfo[]>> = {
    gog: [otherGame(home)]
  }
  const reader = (runner: Runner) => ({
    getListOfGames: () => {
      if (options.libraryUnreadable) throw new Error('library unreadable')
      return libraryGames[runner] ?? []
    }
  })
  const libraryManagers = createTestManagers({
    library: {
      legendary: reader('legendary'),
      gog: reader('gog'),
      nile: reader('nile'),
      sideload: reader('sideload'),
      steam: reader('steam')
    }
  }).library

  const realBottle = createTestSteamBottle({
    stores,
    config,
    paths
  })
  const steamBottle = options.removalFactsUnreadable
    ? {
        ...realBottle,
        configStore: () => {
          throw new Error('bottle settings unreadable')
        },
        persistedWineBins: () => []
      }
    : realBottle

  const steamUser = createInertTestSteamUser({
    acquireAuthenticated: (request: unknown) => {
      const reason = refusal
      note(
        'lease_acquire',
        [request],
        reason ? { ok: false, reason } : { ok: true }
      )
      return Promise.resolve(
        reason
          ? { ok: false, reason }
          : {
              ok: true,
              release: () => {
                note('lease_release', [])
              }
            }
      )
    }
  })

  const deps = createTestManagerDeps({
    paths,
    stores,
    config,
    libraryManagers,
    steamBottle,
    steamUser: steamUser as unknown as ReturnType<typeof createTestSteamUser>,
    steamSession: createTestSteamSession(),
    aborts: createTestAbortRegistry(),
    requestRustInvoke,
    sendFrontendMessage: (channel: string, ...args: unknown[]) => {
      emits.push({ channel, args: plain(args) })
      return true
    },
    appRuntime: {
      events: {
        emit: (event: string, payload?: unknown) => {
          bus.push({ event, payload: plain(payload) })
          return true
        }
      }
    } as unknown as ManagerDeps['appRuntime'],
    notifications: {
      show: (toast: { title?: string; body?: string }) => {
        notifies.push({ title: toast.title ?? '', body: toast.body ?? '' })
      }
    } as unknown as ManagerDeps['notifications']
  })

  const gameInfo = {
    app_name: APP_ID,
    runner: 'steam',
    title: TITLE,
    is_installed: false,
    install: {}
  } as unknown as GameInfo

  const handle: DriverHandle = {
    appId: APP_ID,
    deps,
    getGameInfo: () => gameInfo,
    findGameInfo: () => gameInfo,
    restorePinEngine: (pin) => {
      note('restore_pin_engine', [pin])
      return Promise.resolve(null)
    }
  }

  let fileBaseline = listFiles(home)
  const seed = (rel: string, content: string): void => {
    const file = join(home, ...rel.split('/'))
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, content.split('<HOME>').join(home))
    seedFiles[rel] = content
    fileBaseline = listFiles(home)
  }

  return {
    home,
    deps,
    handle,
    rust,
    warnings,
    notifies,
    requestRustInvoke,
    script: (channel, ...replies) => {
      scripts.set(channel, replies)
    },
    note,
    refuseLease: (reason) => {
      refusal = reason
    },
    seedReadyBottle: (appId = APP_ID) => {
      seed(
        `Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-${appId}/cxbottle.conf`,
        '[Bottle]\n'
      )
    },
    seedMetadata: (entry, appId = APP_ID) => {
      stores.steam.steamMetadataStore.set(
        appId,
        entry as unknown as Parameters<
          typeof stores.steam.steamMetadataStore.set
        >[1]
      )
      seededStores.steam_metadata = {
        ...(seededStores.steam_metadata as Record<string, unknown>),
        [appId]: entry
      }
      fileBaseline = listFiles(home)
    },
    metadataEntry: (appId = APP_ID) =>
      stores.steam.steamMetadataStore.get(appId) ?? null,
    statusFrames: (status) =>
      emits.filter(
        (e) =>
          e.channel === 'gameStatusUpdate' &&
          (e.args[0] as { status?: string }).status === status
      ).length,
    step: (op, input, result) => {
      const before = fileBaseline
      fileBaseline = listFiles(home)
      const toasts = notifies.splice(0)
      warnings.splice(0)
      return normalise({
        op,
        input: plain(input),
        result: plain(result),
        rust: rust.splice(0),
        emits: emits.splice(0),
        bus: bus.splice(0),
        opens: [],
        spawns: [] as never[],
        files: {
          created: fileBaseline.filter((f) => !before.includes(f)),
          removed: before.filter((f) => !fileBaseline.includes(f))
        },
        atMs: 0,
        ...(toasts.length > 0 ? { notifies: toasts } : {})
      })
    },
    goldenCase: (family, caseId, caseConfig, steps) =>
      normalise({
        family,
        case: caseId,
        tag: 'none' as const,
        platform: 'darwin' as const,
        seed: {
          config: caseConfig,
          library: options.libraryUnreadable
            ? null
            : (plain(libraryGames) as Record<string, unknown>),
          stores: seededStores,
          files: seedFiles
        },
        steps
      })
  }
}
