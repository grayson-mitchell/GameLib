/**
 * The rig the GOG launch and hooks oracles run over (92-10, D-13, D-18): the real `GOGGame.launch`, reached the way
 * production reaches it (`answerFunnelHook`, `registerLaunchManagerHooks`, the real `buildLaunchHooks`), inside
 * `withGogOracleProfile`, with the launcher's steps, the process runner, the wine command runner and `spawnAsync` as
 * scripted, call-recording fakes. `harness.ts` is untouched: this is the family helper both oracle files share.
 *
 * What a case records (`rig.record()`):
 *   - `launcherCalls`: every launcher step (`prepareLaunch`, `prepareWineLaunch`, `setupWrapperEnvVars`, `setupEnvVars`,
 *     `getKnownFixesEnvVariables`, `setupWrappers`, `verifyWinePrefix`) and `commandRunner.getWinePath`, in call order, each
 *     with its arguments (a log writer as its target, a game as its app name and runner);
 *   - `wineCommands` and `spawnAsync`: the REDmod deploy, by the way each platform runs it;
 *   - `runnerCalls`, `reply`, `delivered`, `execResults` and `rust`: the gogdl calls and the other Rust channels, as the
 *     harness records them, with each runner call's `env` cut down to the pairs GameLib added (T-92-46: `process.env` is
 *     never recorded whole, so no host variable reaches a golden);
 *   - `comet`: `{ spawn, lines, unregister, kill, writer }` for the Galaxy helper the launch starts;
 *   - `statusUpdates`, `dialogs`, `bus` (every other frontend message), `logs` (every `backend/logger` line, with the
 *     timeline length it was written at), `writerLines` (every line a per-game or runner log writer sent) and `storeWrites`;
 *   - one ordered `timeline` of short labels across all of the above, so a port can hold the cross-source order too.
 * A dialog carries the English text a player reads (the shipped catalogs through a real i18next), not the key the jest
 * mock would answer. Every string goes through the profile's path normaliser, and an Error's stack frames are dropped from a
 * recorded line (their paths and line numbers are not behaviour).
 *
 * Isolation (D-18, T-92-46): a fresh fake HOME per case (the harness's), nothing spawned. `PATH` points at an empty folder of
 * the profile (so `umu-run` is never found on the host) and `GAMEID` is removed from `process.env` for the length of a case;
 * both come back afterwards. The platform is the harness's.
 *
 * The token guard (T-92-45): the synthetic `gogdl auth` reply carries two sentinel tokens. `guardTokens` writes them as
 * `<TOKEN>` in the comet `--access-token`/`--refresh-token` argv slots, in that reply and in the scripted comet chunks, and
 * anywhere else throws `token leaked into <field>`.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import * as i18nextModule from 'i18next'
import * as logger from 'backend/logger'
import LogWriter from 'backend/logger/targetWriter'
import { launchManagerCallUnion } from 'common/types/ipc/sidecarInternal'
import {
  answerFunnelHook,
  type FunnelHookDeps
} from 'backend/launchrust/funnelHooks'
import { registerLaunchManagerHooks } from 'backend/launchrust/runner'
import { buildLaunchHooks } from 'backend/storeManagers'
import gogSetup from 'backend/storeManagers/gog/setup'
import gogPresence from 'backend/storeManagers/gog/presence'
import { prepareWineLaunch as prepareWineLaunchAdapter } from 'backend/launchAdapters'
import { getCometBin } from 'backend/utils'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import type { ChildHandle } from 'backend/process/types'
import type { Launcher } from 'backend/launchrust/launcher'
import type { ManagerDeps } from 'backend/services/types'
import type {
  AppSettings,
  GameInfo,
  GameSettings,
  LaunchOption
} from 'common/types'
import type { GogGameInfo, GogInstallPlatform } from 'common/types/gog'
import type { LogFrameTarget } from 'common/types/sidecarTransport'
import {
  withGogOracleProfile,
  type GogOracleProfile,
  type OraclePlatform
} from './harness'
import { subcommandOf, type RunnerScriptStep } from './scriptedRunner'
import type { HttpScriptStep } from './scriptedHttp'

/**
 * `buildLaunchHooks` plus the GOG arm the TypeScript had when the goldens were recorded. 92.1-12 removed that arm from production
 * (the Rust funnel routes every GOG hook to `GogHooks`, so the sidecar is never asked for them), but the oracles record what the
 * deployed TypeScript did, so the recorder carries the bodies itself until 92.1-16 deletes it with the TypeScript it drives.
 */
export function buildOracleLaunchHooks(
  deps: ManagerDeps
): ReturnType<typeof buildLaunchHooks> {
  return {
    ...buildLaunchHooks(deps),
    gog: {
      prepareLaunch: async (appName) => {
        await gogSetup(deps, appName)
        deps.sendFrontendMessage('gameStatusUpdate', {
          appName,
          runner: 'gog',
          status: 'launching'
        })
      },
      setPresence: async (appName) => {
        gogPresence.setCurrentGame(deps, appName)
        await gogPresence.setPresence(deps)
      },
      clearPresence: async () => {
        gogPresence.setCurrentGame(deps, '')
        await gogPresence.setPresence(deps)
      }
    }
  }
}

type Json = Record<string, unknown>

/** The GOG app the cases launch unless a case says otherwise. */
export const LAUNCH_APP = '1000000001'

/** Cyberpunk 2077's GOG id: the one title REDmod applies to. */
export const CYBERPUNK_APP = '1423049311'

/** The sentinel access token the synthetic `gogdl auth` reply carries. */
export const ACCESS_SENTINEL = 'gamelib-oracle-access-token'

/** The sentinel refresh token the synthetic `gogdl auth` reply carries. */
export const REFRESH_SENTINEL = 'gamelib-oracle-refresh-token'

/** What `launcher.prepareLaunch` answers. */
interface PrepareAnswer {
  success: boolean
  failureReason?: string
  mangoHudCommand?: string[]
  gameModeBin?: string
  gameScopeCommand?: string[]
}

/** What `launcher.prepareWineLaunch` answers. */
interface PrepareWineAnswer {
  success: boolean
  failureReason?: string
  envVars?: Record<string, string>
}

/** The answers of the launcher's steps; a step not given answers the quiet default. */
interface LauncherScript {
  prepareLaunch?: PrepareAnswer
  /** An answer, or `real`: the real adapter over the case's scripted begin and finish replies. */
  prepareWineLaunch?: PrepareWineAnswer | 'real'
  setupWrapperEnvVars?: Record<string, string>
  setupEnvVars?: Record<string, string>
  getKnownFixesEnvVariables?: Record<string, string>
  setupWrappers?: string[]
  /** A step that rejects with this text (after its call is recorded), by step name. */
  throws?: Partial<Record<string, string>>
}

/** One piece of comet's output. */
interface CometChunk {
  pipe: 'stdout' | 'stderr'
  text: string
}

/** What a game's install looks like in the seeded library. */
interface LaunchGameSeed {
  appName?: string
  title?: string
  /** The install's platform; `undefined` seeds an install record with no platform. */
  platform?: GogInstallPlatform
  /** Whether the install folder exists on disk (default true). */
  folder?: boolean
  /** Whether the install record carries an install path at all (default true). */
  installPath?: boolean
  cyberpunk?: { modsEnabled: boolean; modsToLoad: string[] }
}

export interface LaunchRigOptions {
  platform: OraclePlatform
  game?: LaunchGameSeed
  /** The game's stored settings (`GameConfigs.get(app).config`). */
  gameSettings?: Partial<GameSettings>
  /** The global settings (`config.getSettings()`). */
  settings?: Partial<AppSettings>
  /** Whether the GOG account is signed in with stored user data (default false). */
  user?: boolean | 'no-username'
  launcher?: LauncherScript
  /** What the known-fix launch-overrides channel answers: a value, or a rejection with this text. */
  knownFix?: { value: unknown } | { rejects: string }
  /** What the umu id channel answers. */
  umuId?: { id: string | null } | { rejects: string }
  /** The settings the engine registry overlays on the stored ones (default none). */
  engineOverlay?: Partial<GameSettings>
  /** Puts an umu runner in the profile at `paths.defaultUmuPath` (and none on `PATH`). */
  umuInstalled?: boolean
  /** Whether the process was started with `--no-gui`. */
  cliNoGui?: boolean
  /** What comet's output is, fed to its stdout and stderr handlers when it is spawned. */
  cometChunks?: readonly CometChunk[]
  /** What `commandRunner.getWinePath` answers (default: rejects, unscripted). */
  winePath?: string
  /** What the REDmod deploy answers (wine command, or `spawnAsync` on Windows). */
  deploy?: { stdout: string; stderr: string }
  /** Whether the harness counts the host online (default true). */
  online?: boolean
}

/** What one funnel `launch` call carries (the shell's own frame). */
export interface LaunchInput {
  appName?: string
  launchArguments?: LaunchOption
  args?: string[]
  skipVersionCheck?: boolean
  /** The log hand-off the funnel sends (default: enabled, rotation owed). */
  log?: { disabled: boolean; rotate: boolean }
}

/** What a golden's body starts with, and what the case was given. */
interface GoldenMeta {
  family: string
  id: string
  platform: OraclePlatform
  entry: string
  /** What the case was given; it is path-normalised into the body. */
  input: Json
  outcome: Outcome
  replyNote: string
}

/** What one op answered, or what it threw. */
export interface Outcome {
  answer?: unknown
  threw?: string
}

/** The JSON a golden holds: `undefined` fields dropped, a non-finite number as its name, deep copy. */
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

/** The repo root: this file is `src/backend/testUtils/gogOracle/launchRig.ts`. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/**
 * A real i18next over the shipped English catalogs, set up as the sidecar's boot sets it. The backend's own `i18next` import
 * is the jest auto-mock (it answers the key), so a dialog would record `box.error.launchAborted` and not the text a player
 * reads; the rig points the mock's `t` at this instance for the length of a case.
 */
async function englishTranslator(): Promise<{
  t: (...args: unknown[]) => unknown
}> {
  const actual = jest.requireActual<typeof import('i18next')>('i18next')
  const instance = actual.createInstance()
  const catalog = (name: string): Record<string, unknown> =>
    JSON.parse(
      readFileSync(join(REPO_ROOT, 'public', 'locales', 'en', name), 'utf8')
    ) as Record<string, unknown>
  await instance.init({
    lng: 'en',
    fallbackLng: 'en',
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation',
    resources: {
      en: {
        translation: catalog('translation.json'),
        gamelib: catalog('gamelib.json')
      }
    },
    returnEmptyString: false,
    returnNull: false
  })
  return { t: instance.t.bind(instance) as (...args: unknown[]) => unknown }
}

/** Runs a case under a quiet `process.env`; `restore` puts every variable it touched back. */
function quietEnv(emptyBin: string): {
  baseline: Record<string, string>
  restore: () => void
} {
  const touched = new Map<string, string | undefined>()
  const set = (key: string, value: string | undefined): void => {
    if (!touched.has(key)) touched.set(key, process.env[key])
    if (value === undefined) delete process.env[key]
    else process.env[key] = value
  }
  set('GAMEID', undefined)
  set('PATH', emptyBin)
  const baseline = Object.fromEntries(
    Object.entries(process.env).filter(
      (entry): entry is [string, string] => entry[1] !== undefined
    )
  )
  return {
    baseline,
    restore: () => {
      for (const [key, value] of touched) {
        if (value === undefined) delete process.env[key]
        else process.env[key] = value
      }
    }
  }
}

/** The pieces of a golden's `launch` rig a family test reads and drives. */
export interface LaunchRig {
  readonly profile: GogOracleProfile
  /** The seeded game's install folder (inside the profile). */
  readonly installPath: string
  /** Where the umu runner is, and where comet's placeholder is. */
  readonly umuPath: string
  /** Adds runner steps. */
  script(steps: readonly RunnerScriptStep[]): void
  /** Adds HTTP answers. */
  scriptHttp(steps: readonly HttpScriptStep[]): void
  /** Answers the named Rust channels. */
  scriptRust(
    channels: Readonly<Record<string, (args: unknown[]) => unknown>>
  ): void
  /** Writes a file into the profile (its folder is made). */
  put(path: string, text: string): void
  exists(path: string): boolean
  /** `answerFunnelHook` `launch`, through the real `buildLaunchHooks` (with the GOG arm the oracle recorded, `buildOracleLaunchHooks`). */
  launch(input?: LaunchInput): Promise<Outcome>
  /** One `launchManagerCall` through the real `registerLaunchManagerHooks` handler. */
  hook(op: string, payload: unknown): Promise<Outcome>
  /** Runs `run` and answers what it returned or threw, as `launch` and `hook` do. */
  call(run: () => unknown): Promise<Outcome>
  /** The funnel deps both of the above run over. */
  funnelDeps(): FunnelHookDeps
  /** Lets work a fire-and-forget call started settle. */
  settle(): Promise<void>
  /** One timeline step. */
  step(event: string): void
  /** Everything observed so far, normalised and ready to be part of a golden's body. */
  record(): Json
  /** The whole golden body of a case: the shared base shape, then what the rig observed. */
  golden(meta: GoldenMeta): Json
}

/** The child a scripted comet hands its output callbacks: it has no process behind it. */
const NO_CHILD: ChildHandle = {
  pid: undefined,
  exitCode: null,
  signalCode: null,
  kill: () => false
}

/** The synthetic `gogdl auth` stdout: the sentinel tokens, the placeholder user id. */
export const AUTH_REPLY_STDOUT = `${JSON.stringify({
  access_token: ACCESS_SENTINEL,
  expires_in: 3600,
  token_type: 'bearer',
  scope: '',
  session_id: REFRESH_SENTINEL,
  refresh_token: REFRESH_SENTINEL,
  user_id: '<USER_ID>',
  loginType: 0
})}\n`

/** The seeded user: placeholders only, no real name or id. */
const USER_DATA = {
  userId: '<USER_ID>',
  username: '<USERNAME>',
  galaxyUserId: '<GALAXY_USER_ID>'
}

/** Seeds the game, its install record and (when asked) the signed-in user; returns the install path. */
function seedGame(
  profile: GogOracleProfile,
  seed: LaunchGameSeed,
  user: LaunchRigOptions['user']
): string {
  const appName = seed.appName ?? LAUNCH_APP
  const title = seed.title ?? 'Oracle Quest'
  const folderName = title
  const installPath = join(profile.home, 'Games', folderName)
  const withInstallPath = seed.installPath !== false
  const install: Partial<GogGameInfo['install']> = {
    ...(seed.platform === undefined ? {} : { platform: seed.platform }),
    ...(withInstallPath ? { install_path: installPath } : {}),
    appName,
    executable: '',
    install_size: '1 GB',
    is_dlc: false,
    version: '1.0',
    language: 'en-US',
    buildId: '1000',
    installedDLCs: [],
    installedWithDLCs: false,
    ...(seed.cyberpunk ? { cyberpunk: seed.cyberpunk } : {})
  }
  const entry: GogGameInfo = {
    runner: 'gog',
    app_name: appName,
    title,
    art_cover: '',
    art_square: '',
    folder_name: folderName,
    install,
    is_installed: true,
    canRunOffline: false
  }
  if (seed.folder !== false && withInstallPath) {
    mkdirSync(installPath, { recursive: true })
  }
  const { gog: gogStores } = profile.deps.stores
  gogStores.installedGamesStore.set('installed', [
    install as Parameters<typeof gogStores.installedGamesStore.set>[1][number]
  ])
  profile.gog.refreshInstalled()
  profile.seedLibrary([entry])
  if (user) {
    gogStores.configStore.set('isLoggedIn', true)
    if (user === 'no-username') {
      gogStores.configStore.set('userData', {
        userId: USER_DATA.userId,
        galaxyUserId: USER_DATA.galaxyUserId
      } as never)
    } else {
      gogStores.configStore.set('userData', USER_DATA)
    }
  }
  return installPath
}

/** Creates the comet placeholder every platform's resolver looks for, inside the profile. */
function seedCometPlaceholders(profile: GogOracleProfile): void {
  const publicDir = profile.paths.publicDir
  for (const [platform, name] of [
    ['darwin', 'comet'],
    ['linux', 'comet'],
    ['win32', 'comet.exe']
  ] as const) {
    const target = join(publicDir, 'bin', process.arch, platform, name)
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, '')
  }
}

/** Runs `fn` over the rig of one case. The profile, the env and every spy are put back afterwards. */
export async function withGogLaunchRig<T>(
  fn: (rig: LaunchRig) => Promise<T> | T,
  options: LaunchRigOptions
): Promise<T> {
  return withGogOracleProfile(
    async (profile) => {
      const emptyBin = join(profile.home, 'empty-bin')
      mkdirSync(emptyBin, { recursive: true })
      const env = quietEnv(emptyBin)
      const spies: jest.SpyInstance[] = []
      try {
        return await fn(await buildRig(profile, options, env, spies))
      } finally {
        for (const spy of spies.reverse()) spy.mockRestore()
        env.restore()
      }
    },
    {
      platform: options.platform,
      settings: options.settings,
      online: options.online
    }
  )
}

async function buildRig(
  profile: GogOracleProfile,
  options: LaunchRigOptions,
  env: { baseline: Record<string, string> },
  spies: jest.SpyInstance[]
): Promise<LaunchRig> {
  const { deps } = profile
  const normalise = (text: string): string => profile.normalise(text)
  const watch = <S extends jest.SpyInstance>(spy: S): S => {
    spies.push(spy)
    return spy
  }

  seedCometPlaceholders(profile)
  const seed = options.game ?? {}
  const appName = seed.appName ?? LAUNCH_APP
  const installPath = seedGame(profile, seed, options.user)
  const umuPath = deps.paths.defaultUmuPath
  const put = (path: string, text: string): void => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  if (options.umuInstalled) put(umuPath, '#!/bin/sh\n')

  const timeline: string[] = []
  const launcherCalls: Json[] = []
  const wineCommands: Json[] = []
  const spawnCalls: Json[] = []
  const statusUpdates: unknown[] = []
  const dialogs: unknown[] = []
  const bus: Json[] = []
  const writerLines: Json[] = []
  const logs: Json[] = []
  const storeWrites: Json[] = []
  const cometState: {
    spawn?: { cmd: string; argv: string[]; id: string }
    lines: string[]
    unregister: boolean
    kill: boolean
    writer?: { runner: string; disableLogs: boolean }
  } = { lines: [], unregister: false, kill: false }
  const step = (event: string): void => {
    timeline.push(event)
  }

  // --- what is scripted on the profile -------------------------------------------------------
  const channels: Record<string, (args: unknown[]) => unknown> = {
    engine_launch_settings_get: (args) => {
      const { stored } = (args[0] ?? {}) as { stored: Json }
      return { ...stored, ...options.engineOverlay }
    },
    knownfix_launch_overrides: () => {
      const answer = options.knownFix
      if (answer && 'rejects' in answer) throw new Error(answer.rejects)
      return answer ? answer.value : { launchArgs: [], exeOverride: null }
    },
    info_umu_get: () => {
      const answer = options.umuId
      if (answer && 'rejects' in answer) throw new Error(answer.rejects)
      return answer ? answer.id : null
    }
  }
  profile.scriptRust(channels)

  // --- per-game settings ---------------------------------------------------------------------
  Object.assign(deps, {
    gameConfigs: createTestGameConfigs({
      [appName]: options.gameSettings ?? {}
    })
  })

  // --- store writes (after the seed, so only the case's own writes are recorded) -------------
  const { gog: gogStores } = deps.stores
  const recordedStores: Array<[string, object, Array<'set' | 'delete'>]> = [
    ['installedGamesStore', gogStores.installedGamesStore, ['set']],
    ['configStore', gogStores.configStore, ['set', 'delete']],
    ['syncStore', gogStores.syncStore, ['set']],
    ['playtimeSyncQueue', gogStores.playtimeSyncQueue, ['set', 'delete']]
  ]
  for (const [store, target, ops] of recordedStores) {
    for (const op of ops) {
      const original = (target as Record<string, (...a: unknown[]) => unknown>)[
        op
      ]?.bind(target)
      if (!original) continue
      const spy = watch(
        jest.spyOn(
          target as Record<string, (...a: unknown[]) => unknown>,
          op
        ) as unknown as jest.SpyInstance
      )
      spy.mockImplementation(((...args: unknown[]) => {
        const key = typeof args[0] === 'string' ? args[0] : undefined
        storeWrites.push({
          store,
          op,
          ...(key === undefined ? {} : { key }),
          ...(op === 'set'
            ? { value: plain(profile.normaliseValue(structuredClone(args[1]))) }
            : {})
        })
        step(`store.${store}.${op}${key === undefined ? '' : ` ${key}`}`)
        return original(...args)
      }) as never)
    }
  }

  // --- the launcher's steps ------------------------------------------------------------------
  const script = options.launcher ?? {}
  const targetOf = (writer: LogWriter): LogFrameTarget => writer.target
  const record = <R>(name: string, args: unknown, answer: R): R => {
    launcherCalls.push({ step: name, args: plain(args) })
    step(`launcher.${name}`)
    const thrown = script.throws?.[name]
    if (thrown !== undefined) throw new Error(thrown)
    return answer
  }
  const launcherDeps = {
    requestRustInvoke: ((...args: Parameters<typeof deps.requestRustInvoke>) =>
      deps.requestRustInvoke(...args)) as typeof deps.requestRustInvoke,
    libraryManagers: deps.libraryManagers,
    launchHooks: buildOracleLaunchHooks(deps),
    config: deps.config
  }
  const launcher = {
    prepareLaunch: (
      gameSettings: GameSettings,
      logWriter: LogWriter,
      gameInfo: GameInfo
    ) =>
      Promise.resolve(
        record(
          'prepareLaunch',
          { gameSettings, logWriter: targetOf(logWriter), gameInfo },
          script.prepareLaunch ?? { success: true }
        )
      ),
    prepareWineLaunch: async (
      game: { getGameInfo: () => GameInfo },
      logWriter: LogWriter
    ) => {
      const info = game.getGameInfo()
      const answer = record(
        'prepareWineLaunch',
        {
          game: { appName: info.app_name, runner: info.runner },
          logWriter: targetOf(logWriter)
        },
        script.prepareWineLaunch ?? { success: true, envVars: {} }
      )
      if (answer === 'real') {
        return prepareWineLaunchAdapter(launcherDeps, game as never, logWriter)
      }
      return answer
    },
    setupWrapperEnvVars: (wrapperEnv: unknown) =>
      Promise.resolve(
        record(
          'setupWrapperEnvVars',
          { wrapperEnv },
          script.setupWrapperEnvVars ?? {}
        )
      ),
    setupEnvVars: (gameSettings: GameSettings, install?: string) =>
      Promise.resolve(
        record(
          'setupEnvVars',
          { gameSettings, installPath: install },
          script.setupEnvVars ?? {}
        )
      ),
    getKnownFixesEnvVariables: (name: string, runner: string) =>
      Promise.resolve(
        record(
          'getKnownFixesEnvVariables',
          { appName: name, runner },
          script.getKnownFixesEnvVariables ?? {}
        )
      ),
    setupWrappers: (
      gameSettings: GameSettings,
      mangoHudCommand?: string[],
      gameModeBin?: string,
      gameScopeCommand?: string[]
    ) =>
      Promise.resolve(
        record(
          'setupWrappers',
          { gameSettings, mangoHudCommand, gameModeBin, gameScopeCommand },
          script.setupWrappers ?? []
        )
      ),
    verifyWinePrefix: (gameSettings: GameSettings) =>
      Promise.resolve(
        record(
          'verifyWinePrefix',
          { gameSettings },
          { res: { stdout: '', stderr: '', fullCommand: '' } }
        )
      )
  }

  // --- the process runner (comet) ------------------------------------------------------------
  const cometBin = getCometBin({
    config: deps.config,
    paths: deps.paths
  })
  const cometCmd = join(cometBin.dir, cometBin.bin)
  const scripted = createScriptedRunner([{ cmd: cometCmd, repeat: true }])
  const runner = {
    ...scripted,
    spawnLongLived: (
      cmd: string,
      argv: readonly string[],
      opts: Parameters<typeof scripted.spawnLongLived>[2]
    ) => {
      cometState.spawn = { cmd, argv: [...argv], id: opts.id }
      step(`comet spawn ${opts.id}`)
      const handle = scripted.spawnLongLived(cmd, argv, opts)
      for (const chunk of options.cometChunks ?? []) {
        if (chunk.pipe === 'stdout') opts.onStdout?.(chunk.text, NO_CHILD)
        else opts.onStderr?.(chunk.text, NO_CHILD)
      }
      return {
        ...handle,
        unregister: () => {
          cometState.unregister = true
          step('comet unregister')
          handle.unregister()
        },
        kill: (signal?: NodeJS.Signals | number) => {
          cometState.kill = true
          step('comet kill')
          return handle.kill(signal as NodeJS.Signals | undefined)
        }
      }
    }
  }
  Object.assign(deps, {
    launcher: launcher as unknown as Launcher,
    runner: runner as unknown as ManagerDeps['runner']
  })
  watch(
    jest.spyOn(logger, 'getRunnerLogWriter').mockImplementation(((
      name: string,
      settings: { disableLogs: boolean }
    ) => {
      if (name !== 'comet') {
        return new LogWriter(
          { kind: 'runner', runner: name as 'gog' },
          settings.disableLogs
        )
      }
      cometState.writer = { runner: name, disableLogs: settings.disableLogs }
      return {
        writeString: (text: string) => {
          cometState.lines.push(text)
          step('comet log')
        }
      } as unknown as LogWriter
    }) as never) as unknown as jest.SpyInstance
  )

  // --- the command runner's wine members, the runner's order and the Rust channels -----------
  const commandRunner = deps.commandRunner
  commandRunner.getWinePath = ((args: Json) => {
    launcherCalls.push({ step: 'commandRunner.getWinePath', args: plain(args) })
    step('commandRunner.getWinePath')
    if (options.winePath === undefined) {
      return Promise.reject(new Error('unscripted getWinePath call'))
    }
    return Promise.resolve(options.winePath)
  }) as unknown as typeof commandRunner.getWinePath
  commandRunner.runWineCommand = ((args: { commandParts: string[] }) => {
    wineCommands.push(plain(args) as Json)
    step(`wine ${args.commandParts.join(' ')}`)
    return Promise.resolve({
      stdout: options.deploy?.stdout ?? '',
      stderr: options.deploy?.stderr ?? ''
    })
  }) as unknown as typeof commandRunner.runWineCommand
  Object.assign(deps, {
    spawnAsync: ((bin: string, args: string[], opts?: Json) => {
      spawnCalls.push(plain({ bin, args, opts }) as Json)
      step(`spawnAsync ${bin}`)
      return Promise.resolve({
        stdout: options.deploy?.stdout ?? '',
        stderr: options.deploy?.stderr ?? '',
        code: 0
      })
    }) as unknown as ManagerDeps['spawnAsync']
  })
  const realCallRunner = commandRunner.callRunner.bind(commandRunner)
  commandRunner.callRunner = ((...args: Parameters<typeof realCallRunner>) => {
    step(`runner ${subcommandOf(args[0])}`)
    return realCallRunner(...args)
  }) as typeof realCallRunner
  const realRust = deps.requestRustInvoke
  Object.assign(deps, {
    requestRustInvoke: ((...args: Parameters<typeof realRust>) => {
      step(`rust ${String(args[0])}`)
      return realRust(...args)
    }) as typeof realRust
  })

  // --- what reaches the renderer ------------------------------------------------------------
  Object.assign(deps, {
    sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
      if (channel === 'gameStatusUpdate') {
        statusUpdates.push(plain(args[0]))
        const status = args[0] as { status?: string }
        step(`frontend gameStatusUpdate ${String(status.status)}`)
      } else if (channel === 'showDialog') {
        const [title, message, type, buttons, ackId] = args
        dialogs.push(plain({ title, message, type, buttons, ackId }))
        step(`frontend showDialog ${String(title)}`)
      } else {
        bus.push(plain({ channel, args }))
        step(`frontend ${channel}`)
      }
      return true
    }) as ManagerDeps['sendFrontendMessage']
  })
  watch(
    jest
      .spyOn(deps.appState, 'raiseMainWindowForInAppDialog')
      .mockImplementation(() => {
        step('appState.raiseMainWindowForInAppDialog')
      }) as unknown as jest.SpyInstance
  )
  const english = await englishTranslator()
  watch(
    jest
      .spyOn(
        i18nextModule as unknown as { t: (...args: unknown[]) => unknown },
        't'
      )
      .mockImplementation((...args: unknown[]) =>
        english.t(...args)
      ) as unknown as jest.SpyInstance
  )

  // --- the logs ----------------------------------------------------------------------------------
  const levels = {
    logDebug: 'debug',
    logInfo: 'info',
    logWarning: 'warning',
    logError: 'error'
  } as const
  for (const [fn, level] of Object.entries(levels)) {
    const spy = watch(
      jest.spyOn(
        logger as unknown as Record<string, (...a: unknown[]) => unknown>,
        fn
      ) as unknown as jest.SpyInstance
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
      logs.push({
        step: timeline.length,
        level,
        prefix,
        text: withoutFrames(
          Array.isArray(message) ? message.join(' ') : String(message)
        )
      })
    }) as never)
  }
  watch(
    jest.spyOn(logger, 'logLine').mockImplementation(((
      target: LogFrameTarget,
      rotate: boolean,
      level: string,
      prefix: string,
      message: unknown
    ) => {
      const text = withoutFrames(String(message))
      writerLines.push({ target, rotate, level, prefix, text })
      step(`writer ${level} ${text.split('\n')[0]}`)
    }) as never) as unknown as jest.SpyInstance
  )
  watch(
    jest.spyOn(logger, 'enqueueLogEntry').mockImplementation(((
      target: LogFrameTarget,
      rotate: boolean,
      entry: { raw?: string }
    ) => {
      writerLines.push({ target, rotate, raw: entry.raw })
      step('writer raw')
    }) as never) as unknown as jest.SpyInstance
  )
  watch(
    jest.spyOn(logger, 'flushLogForwarder').mockImplementation((() => {
      step('flushLogForwarder')
      return Promise.resolve()
    }) as never) as unknown as jest.SpyInstance
  )

  // --- the funnel ------------------------------------------------------------------------------------
  const funnelDeps = (): FunnelHookDeps => ({
    libraryManagers: deps.libraryManagers,
    launchHooks: buildOracleLaunchHooks(deps),
    config: deps.config,
    get gameConfigs() {
      return deps.gameConfigs
    },
    stores: deps.stores,
    isCLINoGui: options.cliNoGui ?? false
  })
  const funnel = funnelDeps()
  let managerCall:
    | ((event: unknown, ...args: unknown[]) => Promise<unknown>)
    | undefined
  registerLaunchManagerHooks(
    {
      handle: (_channel: string, handler: never) => {
        managerCall = handler
      }
    },
    funnel
  )

  const outcome = async (run: () => Promise<unknown>): Promise<Outcome> => {
    try {
      return { answer: plain(await run()) }
    } catch (error) {
      return { threw: normalise(withoutFrames(String(error))) }
    }
  }

  const rig: LaunchRig = {
    profile,
    installPath,
    umuPath,
    script: (steps) => profile.scriptRunner(steps),
    scriptHttp: (steps) => profile.scriptHttp(steps),
    scriptRust: (more) => profile.scriptRust(more),
    put,
    exists: (path) => existsSync(path),
    launch: (input = {}) =>
      outcome(() => {
        const name = input.appName ?? appName
        const call = launchManagerCallUnion.parse([
          'launch',
          {
            runner: 'gog',
            appName: name,
            ...(input.launchArguments
              ? { launchArguments: { ...input.launchArguments } }
              : {}),
            ...(input.args ? { args: input.args } : {}),
            ...(input.skipVersionCheck === undefined
              ? {}
              : { skipVersionCheck: input.skipVersionCheck }),
            log: {
              target: {
                kind: 'game',
                appName: name,
                runner: 'gog',
                type: 'launch'
              },
              disabled: input.log?.disabled ?? false,
              rotate: input.log?.rotate ?? true
            }
          }
        ])
        return answerFunnelHook(funnel, call as never)
      }),
    hook: (op, payload) =>
      outcome(() => {
        if (!managerCall) throw new Error('the hooks were not registered')
        return managerCall(undefined, op, payload)
      }),
    call: (run) => outcome(() => Promise.resolve().then(run)),
    funnelDeps,
    settle: () => new Promise((resolve) => setImmediate(resolve)),
    step,
    record() {
      const base = profile.takeRecorded()
      const runnerCalls = base.runnerCalls.map((call) => ({
        ...call,
        env: ((call.env ?? []) as Array<[string, string]>).filter(
          ([key, value]) => value !== normalise(env.baseline[key] ?? '\u0000')
        )
      }))
      return profile.normaliseValue(
        plain({
          launcherCalls,
          wineCommands,
          spawnAsync: spawnCalls,
          runnerCalls,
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
          comet: {
            spawn: cometState.spawn ?? null,
            lines: cometState.lines,
            unregister: cometState.unregister,
            kill: cometState.kill,
            writer: cometState.writer ?? null
          },
          statusUpdates,
          dialogs,
          bus,
          logs,
          writerLines,
          storeWrites,
          timeline
        })
      ) as Json
    },
    golden(meta) {
      const { execResults, ...rest } = rig.record()
      return {
        family: meta.family,
        case: meta.id,
        platform: meta.platform,
        entry: meta.entry,
        input: profile.normaliseValue(meta.input),
        reply: rest.reply,
        runnerCalls: rest.runnerCalls,
        delivered: rest.delivered,
        result: {
          returned: profile.normaliseValue(meta.outcome.answer ?? null),
          execResults
        },
        rust: rest.rust,
        http: rest.http,
        threw: meta.outcome.threw ?? null,
        replyNote: meta.replyNote,
        launcherCalls: rest.launcherCalls,
        wineCommands: rest.wineCommands,
        spawnAsync: rest.spawnAsync,
        comet: rest.comet,
        statusUpdates: rest.statusUpdates,
        dialogs: rest.dialogs,
        bus: rest.bus,
        logs: rest.logs,
        writerLines: rest.writerLines,
        storeWrites: rest.storeWrites,
        timeline: rest.timeline
      }
    }
  }
  return rig
}

// ---------------------------------------------------------------------------------------------
// The token guard (T-92-45)
// ---------------------------------------------------------------------------------------------

/** The fields of a recorded case that may carry a sentinel in the places the guard rewrites. */
const REWRITTEN_FIELDS = new Set(['input', 'reply', 'delivered', 'comet'])

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/** A cut of a token: `<TOKEN:0-10>` is its first ten characters, `<TOKEN:10->` the rest. */
export interface TokenSplit {
  secret: string
  at: number
}

/** `text` with each sentinel written as `<TOKEN>` and each named split cut as its range. */
function tokenise(value: unknown, splits: readonly TokenSplit[]): unknown {
  if (typeof value === 'string') {
    let out = value
    for (const secret of [ACCESS_SENTINEL, REFRESH_SENTINEL]) {
      out = out.split(secret).join('<TOKEN>')
    }
    for (const { secret, at } of splits) {
      out = out
        .split(secret.slice(0, at))
        .join(`<TOKEN:0-${at}>`)
        .split(secret.slice(at))
        .join(`<TOKEN:${at}->`)
    }
    return out
  }
  if (Array.isArray(value)) return value.map((v) => tokenise(v, splits))
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        tokenise(v, splits)
      ])
    )
  }
  return value
}

/**
 * Writes the sentinels as `<TOKEN>` in the fields that may carry them (the synthetic `auth` reply and what it settled and
 * delivered, the scripted comet chunks, the comet argv and lines) and throws `token leaked into <field>` when a sentinel (or
 * a cut of one) is anywhere else, or survives the rewrite. If it fires on a TS log, writer or comet line, STOP: that is a
 * security finding.
 */
export function guardTokens<T extends Record<string, unknown>>(
  body: T,
  splits: readonly TokenSplit[] = []
): T {
  const guarded: Record<string, unknown> = {}
  const needles = [
    ACCESS_SENTINEL,
    REFRESH_SENTINEL,
    ...splits.flatMap(({ secret, at }) => [
      secret.slice(0, at),
      secret.slice(at)
    ])
  ]
  for (const [field, value] of Object.entries(body)) {
    // `result.execResults` is what each runner call settled with (the auth reply's stdout); the rest of `result` is not.
    const rewritten = REWRITTEN_FIELDS.has(field)
      ? tokenise(value, splits)
      : field === 'result' && isRecord(value) && 'execResults' in value
        ? { ...value, execResults: tokenise(value.execResults, splits) }
        : value
    const text = JSON.stringify(rewritten) ?? ''
    if (needles.some((needle) => text.includes(needle))) {
      throw new Error(`token leaked into ${field}`)
    }
    guarded[field] = rewritten
  }
  return guarded as T
}
