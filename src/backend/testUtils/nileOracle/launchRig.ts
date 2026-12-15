/**
 * The rig the nile (and, by parameter, the sideload) launch and hooks oracles run over (92.2-10, D-13, D-16, D-18):
 * the real manager `launch`, reached the way production reaches it (`answerFunnelHook` through the handler
 * `registerLaunchManagerHooks` registers, over the real `buildLaunchHooks`), inside `withNileOracleProfile`, with the
 * launcher's steps, the wine command runner and `spawnAsync` as call-recording fakes. Nothing is mocked as a module: the
 * spies record and pass through (or answer a seam). Forked from the GOG launch rig (`867a79c73e^`), minus comet, the HTTP
 * seam and the token guard (nile's launch holds no credential: its own auth config does).
 *
 * What a case records (`rig.record()`):
 *   - `launcherCalls`: every launcher step (`prepareLaunch`, `prepareWineLaunch`, `setupWrapperEnvVars`, `setupEnvVars`,
 *     `getKnownFixesEnvVariables`, `setupWrappers`) in call order, each with its arguments (a log writer as its target);
 *   - `wineCommands` and `spawnAsync`: what `stop` runs to end the wine server, by the way each wine kind does it;
 *   - `runnerCalls`, `reply`, `delivered`, `execResults` and `rust`: the runner calls and the other Rust channels as the
 *     nile harness records them, each runner call's `env` cut down to the pairs GameLib added (`process.env` is never
 *     recorded whole, so no host variable reaches a golden);
 *   - `statusUpdates`, `dialogs`, `bus` (every other frontend message), `logs` (every `backend/logger` line, with the
 *     timeline length it was written at), `writerLines` (every line a per-game log writer sent), `settingWrites` (what the
 *     global and game config were asked to store) and one ordered `timeline` of short labels across all of it.
 * A dialog carries the English text a player reads (the shipped catalogs through a real i18next), not the key the jest mock
 * would answer. Every string goes through the profile's path normaliser and an Error's stack frames are dropped.
 *
 * Isolation (D-18): a fresh fake HOME per case, nothing spawned. `PATH` points at an empty folder of the profile (so
 * `umu-run` is never found on the host) and `GAMEID` is removed from `process.env` for the length of a case; both come back.
 *
 * Reuse (92.2-12): `runner` names the runner the funnel frames carry and `seed` seeds that runner's game and manager; the
 * default is nile's (a `library.json` and an `installed.json` in the nile config dir).
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import * as i18nextModule from 'i18next'
import * as logger from 'backend/logger'
import { launchManagerCallUnion } from 'common/types/ipc/sidecarInternal'
import {
  answerFunnelHook,
  type FunnelHookDeps
} from 'backend/launchrust/funnelHooks'
import { registerLaunchManagerHooks } from 'backend/launchrust/runner'
import { buildLaunchHooks } from 'backend/storeManagers'
import { prepareWineLaunch as prepareWineLaunchAdapter } from 'backend/launchAdapters'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import { deriveNilePaths } from 'backend/storeManagers/nile/constants'
import type { Launcher } from 'backend/launchrust/launcher'
import type LogWriter from 'backend/logger/targetWriter'
import type { ManagerDeps } from 'backend/services/types'
import type {
  AppSettings,
  GameInfo,
  GameSettings,
  LaunchOption,
  Runner
} from 'common/types'
import type { LogFrameTarget } from 'common/types/sidecarTransport'
import type {
  NileInstallMetadataInfo,
  NileLibraryEntry
} from 'common/types/nile'
import {
  withNileOracleProfile,
  type NileOracleProfile,
  type OraclePlatform
} from './harness'
import {
  createNileCaseRig,
  type NileCaseRig,
  type NileRunnerStep
} from './scriptedRunner'

type Json = Record<string, unknown>

/** The Amazon app the cases launch unless a case says otherwise. */
export const LAUNCH_APP = 'amzn1.adg.product.oracle0001'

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
  /** The known-fix env the prepare reports (a sideload launch merges it into the wine settings). */
  knownFixEnv?: Record<string, string>
}

/** The answers of the launcher's steps; a step not given answers the quiet default. */
export interface LauncherScript {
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

/** What a game's install looks like in the seeded library. */
export interface LaunchGameSeed {
  appName?: string
  title?: string
  /** Whether the install record carries an install path at all (default true). */
  installPath?: boolean
  /** Whether the game is installed at all (default true). */
  installed?: boolean
}

/** What a seeding callback is given (a runner other than nile seeds its own library). */
export interface SeedContext {
  profile: NileOracleProfile
  rig: NileCaseRig
  appName: string
  game: LaunchGameSeed
}

export interface LaunchRigOptions {
  platform: OraclePlatform
  /** The runner the funnel frames carry (default `nile`). */
  runner?: Runner
  game?: LaunchGameSeed
  /** The game's stored settings (`GameConfigs.get(app).config`). */
  gameSettings?: Partial<GameSettings>
  /** The global settings (`config.getSettings()`). */
  settings?: Partial<AppSettings>
  launcher?: LauncherScript
  /** The runner steps the case scripts (the launch itself, and what a real wine prepare asks). */
  runnerSteps?: readonly NileRunnerStep[]
  /** What the known-fix launch-overrides channel answers: a value, or a rejection with this text. */
  knownFix?: { value: unknown } | { rejects: string }
  /** What the umu id channel answers. */
  umuId?: { id: string | null } | { rejects: string }
  /** The settings the engine registry overlays on the stored ones (default none). */
  engineOverlay?: Partial<GameSettings>
  /** Extra Rust channels (the real wine prepare's begin and finish, for one). */
  channels?: Readonly<Record<string, (args: unknown[]) => unknown>>
  /** Puts an umu runner in the profile at `paths.defaultUmuPath` (and none on `PATH`). */
  umuInstalled?: boolean
  /** Whether the process was started with `--no-gui`. */
  cliNoGui?: boolean
  /** Seeds the game and puts the runner's manager in place; default: nile's `library.json` and `installed.json`. */
  seed?: (context: SeedContext) => string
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

/** What one op answered, or what it threw. */
export interface Outcome {
  answer?: unknown
  threw?: string
}

/** What a golden's body starts with, and what the case was given. */
export interface GoldenMeta {
  family: string
  id: string
  platform: OraclePlatform
  entry: string
  /** What the case was given; it is path-normalised into the body. */
  input: Json
  outcome: Outcome
  replyNote: string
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

/** The repo root: this file is `src/backend/testUtils/nileOracle/launchRig.ts`. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/**
 * A real i18next over the shipped English catalogs. The backend's own `i18next` import is the jest auto-mock (it answers
 * the key), so a dialog would record `box.error.launchAborted` and not the text a player reads; the rig points the mock's
 * `t` at this instance for the length of a case.
 */
export async function englishTranslator(): Promise<{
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

/** The pieces of a launch rig a family test reads and drives. */
export interface LaunchRig {
  readonly profile: NileOracleProfile
  readonly caseRig: NileCaseRig
  /** The seeded game's install folder (inside the profile). */
  readonly installPath: string
  /** Where the umu runner is. */
  readonly umuPath: string
  /** Writes a file into the profile (its folder is made). */
  put(path: string, text: string): void
  exists(path: string): boolean
  /** `answerFunnelHook` `launch`, through the real `buildLaunchHooks`. */
  launch(input?: LaunchInput): Promise<Outcome>
  /** One `launchManagerCall` through the real `registerLaunchManagerHooks` handler. */
  hook(op: string, payload: unknown): Promise<Outcome>
  /** Runs `run` and answers what it returned or threw, as `launch` and `hook` do. */
  call(run: () => unknown): Promise<Outcome>
  /** The funnel deps both of the above run over. */
  funnelDeps(): FunnelHookDeps
  /** The manager under test's game, as the funnel gets it. */
  game(
    appName?: string
  ): ReturnType<ManagerDeps['libraryManagers']['nile']['getGame']>
  /** Lets work a fire-and-forget call started settle. */
  settle(): Promise<void>
  /** One timeline step. */
  step(event: string): void
  /** Everything observed so far, normalised and ready to be part of a golden's body. */
  record(): Json
  /** The whole golden body of a case: the shared base shape, then what the rig observed. */
  golden(meta: GoldenMeta): Json
}

/** Seeds nile's `library.json` and `installed.json`; returns the install path. */
function seedNileGame({ profile, rig, appName, game }: SeedContext): string {
  const title = game.title ?? 'Oracle App'
  const installPath = join(profile.home, 'Games', title)
  const entry: NileLibraryEntry = {
    id: appName,
    product: {
      id: appName,
      title,
      productDetail: {
        iconUrl: 'https://example.invalid/icon.png',
        details: {
          backgroundUrl1: '',
          backgroundUrl2: '',
          developer: 'Synthetic Dev',
          esrbRatins: '',
          gameModes: [],
          genres: ['Synthetic'],
          keywords: [],
          legacyProductIds: [],
          logoUrl: '',
          otherDevelopers: [],
          pegiRating: '',
          pgCrownImageUrl: '',
          publisher: 'Synthetic Pub',
          releaseDate: '2020-01-01',
          screenshots: [],
          shortDescription: 'A synthetic game',
          trailerImageUrl: '',
          uskRating: '',
          videos: [],
          websites: { official: null, steam: null, support: null, gog: null }
        }
      }
    }
  }
  const installed: NileInstallMetadataInfo[] =
    game.installed === false
      ? []
      : [
          {
            id: appName,
            version: '1.0.0',
            path: game.installPath === false ? '' : installPath,
            size: 1024
          }
        ]
  const dir = deriveNilePaths(profile.paths).nileConfigPath
  writeFileSync(join(dir, 'library.json'), JSON.stringify([entry]))
  writeFileSync(join(dir, 'installed.json'), JSON.stringify(installed))
  mkdirSync(installPath, { recursive: true })
  rig.manager.refreshInstalled()
  return installPath
}

/** Runs `fn` over the rig of one case. The profile, the env and every spy are put back afterwards. */
export async function withNileLaunchRig<T>(
  fn: (rig: LaunchRig) => Promise<T> | T,
  options: LaunchRigOptions
): Promise<T> {
  return withNileOracleProfile(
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
    { platform: options.platform }
  )
}

async function buildRig(
  profile: NileOracleProfile,
  options: LaunchRigOptions,
  env: { baseline: Record<string, string> },
  spies: jest.SpyInstance[]
): Promise<LaunchRig> {
  const normalise = (text: string): string => profile.normalise(text)
  const watch = <S extends jest.SpyInstance>(spy: S): S => {
    spies.push(spy)
    return spy
  }
  const runnerName: Runner = options.runner ?? 'nile'
  const seed = options.game ?? {}
  const appName = seed.appName ?? LAUNCH_APP

  const timeline: string[] = []
  const launcherCalls: Json[] = []
  const wineCommands: Json[] = []
  const spawnCalls: Json[] = []
  const statusUpdates: unknown[] = []
  const dialogs: unknown[] = []
  const bus: Json[] = []
  const writerLines: Json[] = []
  const logs: Json[] = []
  const settingWrites: Json[] = []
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
    },
    // `stop` ends the run Rust tracks for the game; it answers the count it ended.
    launch_tracked_kill: () => 1,
    ...options.channels
  }
  const caseRig = createNileCaseRig(
    profile,
    options.runnerSteps ?? [
      {
        label: 'synthetic: the game exits cleanly',
        match: (parts) => parts[0] === 'launch',
        reply: { stdout: '', stderr: '' }
      }
    ],
    { settings: options.settings, channels }
  )
  const { deps } = caseRig
  const put = (path: string, text: string): void => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  const umuPath = deps.paths.defaultUmuPath
  if (options.umuInstalled) put(umuPath, '#!/bin/sh\n')
  const installPath = (options.seed ?? seedNileGame)({
    profile,
    rig: caseRig,
    appName,
    game: seed
  })

  // --- per-game settings, and what is written to them ----------------------------------------
  const gameConfigs = createTestGameConfigs({
    [appName]: options.gameSettings ?? {}
  })
  const realGet = gameConfigs.get.bind(gameConfigs)
  gameConfigs.get = (name) => {
    const config = realGet(name)
    if (!(config as { recorded?: boolean }).recorded) {
      const setSetting = config.setSetting.bind(config)
      ;(config as { recorded?: boolean }).recorded = true
      config.setSetting = ((key: string, value: unknown) => {
        settingWrites.push({ scope: 'game', appName: name, key, value })
        step(`setting game ${key}`)
        return setSetting(key as never, value as never)
      }) as typeof config.setSetting
    }
    return config
  }
  Object.assign(deps, { gameConfigs })
  const config = deps.config
  const globalSetSetting = config.setSetting.bind(config)
  config.setSetting = ((key: string, value: unknown, ...rest: unknown[]) => {
    settingWrites.push({ scope: 'global', key, value })
    step(`setting global ${key}`)
    return (globalSetSetting as (...a: unknown[]) => unknown)(
      key,
      value,
      ...rest
    )
  }) as typeof config.setSetting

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
    launchHooks: buildLaunchHooks(deps),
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
      )
  }
  Object.assign(deps, { launcher: launcher as unknown as Launcher })

  // --- the command runner's wine member, spawnAsync and the Rust channels --------------------
  const commandRunner = deps.commandRunner
  commandRunner.runWineCommand = ((args: { commandParts: string[] }) => {
    wineCommands.push(plain(args) as Json)
    step(`wine ${args.commandParts.join(' ')}`)
    return Promise.resolve({ stdout: '', stderr: '' })
  }) as unknown as typeof commandRunner.runWineCommand
  Object.assign(deps, {
    spawnAsync: ((bin: string, args: string[], opts?: Json) => {
      spawnCalls.push(plain({ bin, args, opts }) as Json)
      step(`spawnAsync ${bin}`)
      return Promise.resolve({ stdout: '', stderr: '', code: 0 })
    }) as unknown as ManagerDeps['spawnAsync']
  })
  const realCallRunner = commandRunner.callRunner.bind(commandRunner)
  commandRunner.callRunner = ((...args: Parameters<typeof realCallRunner>) => {
    step(`runner ${String(args[0]?.[0])}`)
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
    launchHooks: buildLaunchHooks(deps),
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
    caseRig,
    installPath,
    umuPath,
    put,
    exists: (path) => existsSync(path),
    launch: (input = {}) =>
      outcome(() => {
        const name = input.appName ?? appName
        const call = launchManagerCallUnion.parse([
          'launch',
          {
            runner: runnerName,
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
                runner: runnerName,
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
    game: (name) =>
      (
        deps.libraryManagers as unknown as Record<
          string,
          { getGame: (id: string) => never }
        >
      )[runnerName]!.getGame(name ?? appName),
    settle: () => new Promise((resolve) => setImmediate(resolve)),
    step,
    record() {
      const runnerCalls = caseRig.runner.calls.map((call) => ({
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
          delivered: caseRig.runner.delivered.map((pieces) => [...pieces]),
          rust: caseRig.runner.invocations
            .filter(([channel]) => channel !== 'launch_runner_kill')
            .map(([channel, args]) => ({ channel, args })),
          statusUpdates,
          dialogs,
          bus,
          logs,
          writerLines,
          settingWrites,
          timeline
        })
      ) as Json
    },
    golden(meta) {
      const rest = rig.record()
      return {
        family: meta.family,
        case: meta.id,
        platform: meta.platform,
        entry: meta.entry,
        input: profile.normaliseValue(meta.input),
        reply: profile.normaliseValue(
          caseRig.script.map((scripted) => ({
            label: scripted.label,
            ...(scripted.reply ? { result: scripted.reply } : {})
          }))
        ),
        runnerCalls: rest.runnerCalls,
        delivered: rest.delivered,
        result: {
          returned: profile.normaliseValue(meta.outcome.answer ?? null)
        },
        rust: rest.rust,
        threw: meta.outcome.threw ?? null,
        replyNote: meta.replyNote,
        launcherCalls: rest.launcherCalls,
        wineCommands: rest.wineCommands,
        spawnAsync: rest.spawnAsync,
        statusUpdates: rest.statusUpdates,
        dialogs: rest.dialogs,
        bus: rest.bus,
        logs: rest.logs,
        writerLines: rest.writerLines,
        settingWrites: rest.settingWrites,
        timeline: rest.timeline
      }
    }
  }
  return rig
}
