/**
 * The rig the GOG save-path, presence, playtime and achievements oracles run over (92-12, D-13, D-18): the real
 * `getDefaultSavePath` over the real `GOGLibraryManager`, the real `GOGGame.syncSaves`, `getAchievements`,
 * `updateGOGPlaytime` and `getGOGPlaytime`, the real `syncQueuedPlaytime` and the real presence module, inside
 * `withGogOracleProfile`, with HTTP scripted by `scriptedHttp.ts` and the runner scripted by `scriptedRunner.ts`.
 * `harness.ts` is untouched: this is the helper both oracle files of the plan share, and 92.1 deletes it with the
 * rest of `gogOracle/`.
 *
 * What a case records (`rig.record()`, on top of what `profile.takeRecorded()` holds):
 *   - `http`: every exchange in the shape Rust's `Replay` reads, with the response body inline (`response.body`);
 *   - `log`: every `backend/logger` line, `[level, prefix, text]` (an Error as its message, any other object as JSON, so a
 *     request config an error carries is seen by the token guard), path-normalised;
 *   - `stores`: `{ before, after }`, the parsed content of each file of `gog_store/` and `store_cache/` the case changed
 *     (an absent file is `null`); `before` is taken when the rig is built, or at `rig.mark()`;
 *   - `onlineRegistrations`: how many callbacks the case handed `runOnceWhenOnline`;
 *   - one ordered `timeline` of short labels across all of the above (`advance +<ms>`, `http <METHOD> <host><path>`,
 *     `log <level>`, `online-callback`, `store <file>`, `step <label>`).
 *
 * Isolation (D-18): a fresh fake HOME per case (the harness's), nothing spawned, no network. `HOME`, `USERPROFILE`,
 * `APPDATA`, `LOCALAPPDATA` and `XDG_CONFIG_HOME` of `process.env` and `os.homedir()` point inside the case's profile for its length (the
 * jest containment root would otherwise be what `$HOME` and `%USERPROFILE%` expand to); all are put back afterwards.
 * `appInfo.version` is `0.0.0-oracle`.
 *
 * The token guard (T-92-55): the cached credentials carry two sentinel tokens. A sentinel in any recorded field throws
 * `token leaked into <field>`. If it fires on a line the TypeScript logged, STOP: that is a security finding, not a test
 * failure to patch around.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync
} from 'fs'
import { dirname, join } from 'path'
import * as logger from 'backend/logger'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import type { TestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import type {
  GOGCredentials,
  GogGameInfo,
  GogInstallPlatform
} from 'common/types/gog'
import type { AppSettings, GameSettings } from 'common/types'
import type { RunnerScriptStep } from './scriptedRunner'
import {
  withGogOracleProfile,
  type GogOracleProfile,
  type GogOracleProfileOptions,
  type OraclePlatform
} from './harness'

type Json = Record<string, unknown>

/** The sentinel access token the cached credentials carry. */
export const ACCESS_SENTINEL = 'gamelib-oracle-access-token'

/** The sentinel refresh token the cached credentials carry. */
const REFRESH_SENTINEL = 'gamelib-oracle-refresh-token'

/** The cached credentials: sentinel tokens, the placeholder user id (92-05). */
const CREDENTIALS: GOGCredentials = {
  access_token: ACCESS_SENTINEL,
  expires_in: 3600,
  token_type: 'bearer',
  scope: '',
  session_id: REFRESH_SENTINEL,
  refresh_token: REFRESH_SENTINEL,
  user_id: '<USER_ID>',
  loginType: 0
}

const USER_DATA = {
  userId: '<USER_ID>',
  username: '<USERNAME>',
  galaxyUserId: '<GALAXY_USER_ID>'
}

/** The Galaxy client id a seeded game's `.info` file and manifest carry (a placeholder, not a real id). */
export const CLIENT_ID = '10000000000000001'

/** The title of the real 92-07 capture the save-sync transcripts were taken of. */
export const SAVES_APP = '1313144493'

const SAVES_TITLE = 'Capture Title'

/** What a seeded game looks like. */
export interface SessionGameSeed {
  appName?: string
  title?: string
  /** The install's platform (default `osx`); `none` stores an install record with no platform. */
  platform?: GogInstallPlatform | 'none'
  /** Whether the install record carries an install path (default true). */
  installPath?: boolean
  /** Whether the install folder exists on disk (default true). */
  folder?: boolean
  /** The `goggame-<id>.info` file: with a client id (default), without one, malformed, or absent. */
  info?: 'client-id' | 'no-client-id' | 'malformed' | 'none'
  /** The gogdl manifest: a v2 one with a client id, a v1 one, a malformed one, or none (default). */
  manifest?: 'v2' | 'v1' | 'malformed' | 'none'
  /** The per-game settings the config registry answers. */
  gameSettings?: Partial<GameSettings>
}

export interface SessionRigOptions {
  platform: OraclePlatform
  /** A signed-in user (default true): `isLoggedIn` and `userData` are stored. */
  signedIn?: boolean
  /** Whether the online monitor says online (default true). */
  online?: boolean
  /** The global settings the config answers. */
  settings?: Partial<AppSettings>
  /**
   * `cached` (default) puts the sentinel credentials in the credential cache. `none` makes every `gogdl auth` the case
   * asks for fail, so the credentials are undefined.
   */
  creds?: 'cached' | 'none'
  /** Files written under `userData` before the rig starts, as the profile takes them. */
  seedFiles?: GogOracleProfileOptions['seedFiles']
}

export interface SessionRig {
  readonly profile: GogOracleProfile
  /** Adds a labelled step to the timeline. */
  step(label: string): void
  /** Lets every pending promise chain and timer callback of the current turn settle. */
  settle(): Promise<void>
  /** Moves the profile's fake clock by `ms`, then lets what that fired settle. */
  advance(ms: number): Promise<void>
  /** Flips the online monitor (which runs the callbacks queued for it). */
  setOnline(online: boolean): void
  /** The next `isOnline()` answer is false, then the monitor answers as it was set (a connection that drops for one check). */
  flickerOffline(): void
  /** Empties the credential cache and makes every `gogdl auth` that follows fail, so the credentials are undefined. */
  dropCredentials(): void
  /** Seeds an installed game and returns its install folder. */
  seedGame(seed?: SessionGameSeed): string
  /** Makes the stores' current content the `before` of the record (call it after seeding stores). */
  mark(): void
  /** Runs `run` and returns what it answered or threw. */
  outcome(
    run: () => Promise<unknown>
  ): Promise<{ answer?: unknown; threw?: string }>
  /** What the case recorded, normalised and token-guarded. */
  record(): Json
  /** `record()` as a golden body for `meta`. */
  golden(meta: {
    family: string
    id: string
    platform: OraclePlatform
    entry: string
    input: Json
    outcome: { answer?: unknown; threw?: string }
    replyNote: string
    extra?: Json
  }): Json
}

/** Every `gogdl auth` fails (a synthetic answer, D-05): the credentials are undefined. */
const failingAuth = (): RunnerScriptStep => ({
  subcommand: 'auth',
  repeat: true,
  reply: { source: 'synthetic', chunks: [], exit: { code: 1, signal: null } }
})

/** A JSON-safe copy: a non-finite number is its name, `undefined` is dropped. */
function plain<T>(value: T): T {
  return JSON.parse(
    JSON.stringify(value, (_key, v: unknown) =>
      typeof v === 'number' && !Number.isFinite(v) ? String(v) : v
    ) ?? 'null'
  ) as T
}

/** An Error's text without its stack frames (their paths and line numbers are not behaviour). */
const withoutFrames = (text: string): string =>
  text
    .split('\n')
    .filter((line) => !/^\s+at /.test(line))
    .join('\n')

/** One logged argument as text: an Error is its message; any other object is its JSON, cycles cut. */
function logText(part: unknown): string {
  if (part instanceof Error) return part.message
  if (typeof part === 'string') return part
  if (part !== null && typeof part === 'object') {
    const seen = new WeakSet<object>()
    try {
      return JSON.stringify(part, (_key, v: unknown) => {
        if (v !== null && typeof v === 'object') {
          if (seen.has(v)) return '[Circular]'
          seen.add(v)
        }
        return v
      })
    } catch {
      return '[unserialisable]'
    }
  }
  return String(part as string | number | boolean | null | undefined)
}

const SNAPSHOT_DIRS = ['gog_store', 'store_cache'] as const

function walk(dir: string, base: string, out: Map<string, string>): void {
  if (!existsSync(dir)) return
  for (const name of readdirSync(dir).sort()) {
    const full = join(dir, name)
    if (statSync(full).isDirectory()) walk(full, `${base}/${name}`, out)
    else out.set(`${base}/${name}`, readFileSync(full, 'utf8'))
  }
}

/** The text of every file under the two store folders, by path relative to `userData`. */
function snapshot(userData: string): Map<string, string> {
  const files = new Map<string, string>()
  for (const dir of SNAPSHOT_DIRS) walk(join(userData, dir), dir, files)
  return files
}

function parsed(text: string | undefined): unknown {
  if (text === undefined) return null
  try {
    return JSON.parse(text) as unknown
  } catch {
    return text
  }
}

/** The fields of `body` that carry a sentinel are an error: names the first one. */
function guardTokens<T extends Json>(body: T): T {
  const needles = [ACCESS_SENTINEL, REFRESH_SENTINEL]
  for (const [field, value] of Object.entries(body)) {
    const text = JSON.stringify(value) ?? ''
    if (needles.some((needle) => text.includes(needle))) {
      throw new Error(`token leaked into ${field}`)
    }
  }
  return body
}

/** Runs `fn` over the rig of one case. The environment, the home directory and every spy are put back afterwards. */
export async function withGogSessionRig<T>(
  fn: (rig: SessionRig) => Promise<T> | T,
  options: SessionRigOptions
): Promise<T> {
  return withGogOracleProfile(
    async (profile) => {
      const restores: Array<() => void> = []
      try {
        return await fn(buildRig(profile, options, restores))
      } finally {
        for (const restore of restores.reverse()) restore()
      }
    },
    {
      platform: options.platform,
      settings: options.settings,
      online: options.online,
      seedFiles: options.seedFiles
    }
  )
}

/** Points the home variables and `os.homedir()` at the profile; returns the restore. */
function redirectHome(profile: GogOracleProfile): () => void {
  const touched = new Map<string, string | undefined>()
  for (const [key, value] of Object.entries(profile.fake.env)) {
    if (
      ![
        'HOME',
        'USERPROFILE',
        'APPDATA',
        'LOCALAPPDATA',
        'XDG_CONFIG_HOME'
      ].includes(key)
    ) {
      continue
    }
    touched.set(key, process.env[key])
    process.env[key] = value
  }
  // The jest containment mock of `os` is a plain object, so `homedir` can be spied on; the real module's is not configurable.
  const osMock = jest.requireMock<{ homedir: () => string }>('os')
  const homedir = jest.spyOn(osMock, 'homedir').mockReturnValue(profile.home)
  return () => {
    homedir.mockRestore()
    for (const [key, value] of touched) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  }
}

function buildRig(
  profile: GogOracleProfile,
  options: SessionRigOptions,
  restores: Array<() => void>
): SessionRig {
  const { deps } = profile
  const normalise = (text: string): string => profile.normalise(text)
  restores.push(redirectHome(profile))

  Object.assign(deps, {
    appInfo: { ...deps.appInfo, version: '0.0.0-oracle' }
  })

  const timeline: string[] = []
  const logs: Array<[string, string | null, string]> = []
  let onlineRegistrations = 0
  let syncedExchanges = 0
  const step = (label: string): void => {
    timeline.push(label)
  }
  /** Moves the exchanges made since the last call into the timeline, in order. */
  const syncHttp = (): void => {
    const { exchanges } = profile.http
    for (; syncedExchanges < exchanges.length; syncedExchanges += 1) {
      const exchange = exchanges[syncedExchanges]
      if (!exchange) continue
      const url = new URL(exchange.request.url)
      timeline.push(
        `http ${exchange.request.method} ${url.host}${normalise(url.pathname)}`
      )
    }
  }

  // --- sign-in and credentials ---------------------------------------------------------------
  const { gog: gogStores } = deps.stores
  if (options.signedIn !== false) {
    gogStores.configStore.set('isLoggedIn', true)
    gogStores.configStore.set('userData', USER_DATA)
  }
  if ((options.creds ?? 'cached') === 'cached') {
    deps.gogRuntime.credentials.put(CREDENTIALS)
  } else {
    profile.scriptRunner([failingAuth()])
  }

  // --- the online monitor, so a registration is a recorded event ------------------------------
  const monitor = deps.onlineMonitor as TestOnlineMonitor
  const originalRun = monitor.runOnceWhenOnline.bind(monitor)
  const registrations = jest.spyOn(monitor, 'runOnceWhenOnline')
  restores.push(() => registrations.mockRestore())
  registrations.mockImplementation((callback) => {
    onlineRegistrations += 1
    syncHttp()
    step('online-callback registered')
    originalRun(callback)
  })

  // --- the logger ------------------------------------------------------------------------------
  const levels = {
    logDebug: 'debug',
    logInfo: 'info',
    logWarning: 'warning',
    logError: 'error'
  } as const
  for (const [fn, level] of Object.entries(levels)) {
    const spy = jest.spyOn(
      logger as unknown as Record<string, (...a: unknown[]) => unknown>,
      fn
    )
    spy.mockImplementation(((message: unknown, second?: unknown) => {
      const prefix =
        typeof second === 'string'
          ? second
          : typeof second === 'object' &&
              second !== null &&
              typeof (second as { prefix?: unknown }).prefix === 'string'
            ? (second as { prefix: string }).prefix
            : null
      const text = Array.isArray(message)
        ? message.map(logText).join(' ')
        : logText(message)
      syncHttp()
      logs.push([level, prefix, normalise(withoutFrames(text))])
      step(`log ${level}`)
    }) as never)
    restores.push(() => spy.mockRestore())
  }

  let before = snapshot(profile.userData)
  const mark = (): void => {
    before = snapshot(profile.userData)
  }

  const settle = async (): Promise<void> => {
    // Two turns: the first drains the microtasks a callback queued, the second the ones those queued.
    await new Promise((resolve) => setImmediate(resolve))
    await new Promise((resolve) => setImmediate(resolve))
    syncHttp()
  }

  const record = (): Json => {
    syncHttp()
    const base = profile.takeRecorded()
    const after = snapshot(profile.userData)
    const changed = [...new Set([...before.keys(), ...after.keys()])]
      .filter((file) => before.get(file) !== after.get(file))
      .sort()
    const stores = {
      before: Object.fromEntries(
        changed.map((file) => [file, parsed(before.get(file))])
      ),
      after: Object.fromEntries(
        changed.map((file) => [file, parsed(after.get(file))])
      )
    }
    return guardTokens(
      profile.normaliseValue(
        plain({
          runnerCalls: base.runnerCalls,
          reply: base.replies,
          delivered: base.delivered,
          execResults: base.execResults,
          rust: base.rust,
          http: base.http.map((exchange) => {
            const { bodyFile, ...response } = exchange.response
            return {
              ...exchange,
              response: {
                ...response,
                ...(bodyFile === undefined
                  ? {}
                  : {
                      body: profile.http.bodies.get(bodyFile)?.toString('utf8')
                    })
              }
            }
          }),
          log: logs,
          stores,
          onlineRegistrations,
          timeline
        })
      ) as Json
    )
  }

  const rig: SessionRig = {
    profile,
    step,
    settle,
    async advance(ms) {
      syncHttp()
      step(`advance +${ms}`)
      profile.advance(ms)
      await settle()
    },
    setOnline(online) {
      step(online ? 'online' : 'offline')
      monitor.setOnline(online)
    },
    flickerOffline() {
      step('offline for one check')
      const spy = jest.spyOn(monitor, 'isOnline').mockReturnValueOnce(false)
      restores.push(() => spy.mockRestore())
    },
    dropCredentials() {
      step('credentials dropped')
      deps.gogRuntime.credentials.clear()
      profile.scriptRunner([failingAuth()])
    },
    seedGame: (seed = {}) => seedGame(profile, seed),
    mark,
    outcome: async (run) => {
      try {
        return { answer: plain(await run()) }
      } catch (error) {
        return {
          threw: normalise(
            withoutFrames(
              error instanceof Error ? error.message : String(error)
            )
          )
        }
      }
    },
    record,
    golden(meta) {
      const { execResults, reply, ...rest } = record()
      return {
        family: meta.family,
        case: meta.id,
        platform: meta.platform,
        entry: meta.entry,
        input: profile.normaliseValue(meta.input),
        result: profile.normaliseValue(meta.outcome.answer ?? null),
        threw: meta.outcome.threw ?? null,
        reply,
        replyNote: meta.replyNote,
        ...rest,
        execResults,
        ...profile.normaliseValue(meta.extra ?? {})
      }
    }
  }
  return rig
}

/** Writes the install folder, its `.info` file and the gogdl manifest, stores the install and returns the folder. */
function seedGame(profile: GogOracleProfile, seed: SessionGameSeed): string {
  const appName = seed.appName ?? SAVES_APP
  const title = seed.title ?? SAVES_TITLE
  const platform = seed.platform ?? 'osx'
  const installPath = join(profile.home, 'Games', title)
  const withInstallPath = seed.installPath !== false
  const put = (path: string, text: string): void => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  if (withInstallPath && seed.folder !== false) {
    mkdirSync(installPath, { recursive: true })
    const infoText =
      seed.info === 'malformed'
        ? '{ not json'
        : JSON.stringify({
            version: 1,
            gameId: appName,
            rootGameId: appName,
            standalone: true,
            ...(seed.info === 'no-client-id' ? {} : { clientId: CLIENT_ID }),
            name: title,
            playTasks: []
          })
    if (seed.info !== 'none') {
      const infoFile = join(
        platform === 'osx'
          ? join(installPath, 'Contents', 'Resources')
          : installPath,
        `goggame-${appName}.info`
      )
      put(infoFile, infoText)
    }
  }
  if (seed.manifest !== undefined && seed.manifest !== 'none') {
    const manifest =
      seed.manifest === 'malformed'
        ? '{ not json'
        : JSON.stringify(
            seed.manifest === 'v2'
              ? { version: 2, clientId: CLIENT_ID }
              : { version: 1 }
          )
    put(join(profile.gogdlConfigPath, 'manifests', appName), manifest)
  }
  const install = {
    ...(platform === 'none' ? {} : { platform }),
    ...(withInstallPath ? { install_path: installPath } : {}),
    appName,
    executable: '',
    install_size: '1 GB',
    is_dlc: false,
    version: '1.0',
    language: 'en-US',
    buildId: '1000',
    installedDLCs: [],
    installedWithDLCs: false
  }
  const entry: GogGameInfo = {
    runner: 'gog',
    app_name: appName,
    title,
    art_cover: '',
    art_square: '',
    folder_name: title,
    install: install as GogGameInfo['install'],
    is_installed: true,
    canRunOffline: false
  }
  const { gog: gogStores } = profile.deps.stores
  gogStores.installedGamesStore.set('installed', [
    install as Parameters<typeof gogStores.installedGamesStore.set>[1][number]
  ])
  profile.gog.refreshInstalled()
  profile.seedLibrary([entry])
  Object.assign(profile.deps, {
    gameConfigs: createTestGameConfigs({ [appName]: seed.gameSettings ?? {} })
  })
  return installPath
}
