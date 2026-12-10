/**
 * The rig the legendary launch oracle runs over (91.1-05, D-13, D-16): the real `LegendaryGame.launch`
 * and `legendarySetup`, reached the way production reaches them (`answerFunnelHook`, `buildLaunchHooks`),
 * over `withLibraryRig`, with the launcher's eight steps, the wine command runner and `getWinePath` as
 * scripted, call-recording fakes.
 *
 * What a case records (see `record`):
 *   - `launcherCalls`: every launcher step (`prepareLaunch`, `prepareWineLaunch`, `setupWrapperEnvVars`,
 *     `setupEnvVars`, `getKnownFixesEnvVariables`, `setupWrappers`) and `commandRunner.getWinePath`, in call
 *     order, each with its arguments (a log writer as its target, a game as its app name and runner);
 *   - `wineCommands`: every `commandRunner.runWineCommand` (`legendarySetup`'s `reg add`, prerequisites and
 *     installers);
 *   - `runnerCalls`: the legendary runner calls in the shape the Rust replay records, with `env` reduced to
 *     the keys GameLib added (T-91.1-09: `process.env` is never recorded whole, so no host variable reaches
 *     a golden);
 *   - `statusUpdates`, `dialogs`, `logs` (every `backend/logger` line) and `writerLines` (every line the
 *     per-game log writer sent, `{ target, rotate, level, prefix, text }`, and the raw entries);
 *   - `rustInvocations`, `storeWrites`, `bus` and `timeline`, one ordered list of short labels across all of
 *     the above so a port can hold the cross-source order too.
 * A dialog carries the English text a player reads (the shipped catalogs through a real i18next, `englishTranslator`), not
 * the key the jest mock would answer. Every string goes through the profile's path normaliser. An Error's stack frames are dropped from a
 * recorded line (their paths and line numbers are not behaviour).
 *
 * Isolation (D-18): a fresh fake HOME per case, nothing spawned. The platform is injected per call
 * (`injectPlatform`), `isCLINoGui` is replaced for a `--no-gui` case, `PATH` points at an empty folder of the
 * profile (so `umu-run` is never found on the host) and `USE_FAKE_EPIC_EXE`, `LEGENDARY_WRAPPER_EXE`,
 * `GAMEID`, `SNAP` and `LEGENDARY_CONFIG_PATH` are removed from `process.env` for the length of the case.
 * All of it is restored afterwards.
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
import { legendarySetup } from 'backend/storeManagers/legendary/setup'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import * as environment from 'backend/constants/environment'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import type { ManagerDeps } from 'backend/services/types'
import type { Launcher } from 'backend/launchrust/launcher'
import type { GameInfo, GameSettings, LaunchOption } from 'common/types'
import type { LogFrameTarget } from 'common/types/sidecarTransport'
import {
  RUST_ENGINE_LAUNCH_SETTINGS_GET,
  RUST_INFO_UMU_GET,
  RUST_KNOWNFIX_LAUNCH_OVERRIDES
} from 'common/types/sidecarTransport'
import {
  withLibraryRig,
  type LibraryRig,
  type LibraryRigOptions
} from './libraryRig'

type Json = Record<string, unknown>

/** The legendary app the cases launch unless a case says otherwise. */
export const LAUNCH_APP = 'OracleLaunch'

/** What `launcher.prepareLaunch` answers. */
interface PrepareAnswer {
  success: boolean
  failureReason?: string
  mangoHudCommand?: string[]
  gameModeBin?: string
  gameScopeCommand?: string[]
  offlineMode?: boolean
}

/** What `launcher.prepareWineLaunch` answers. */
interface PrepareWineAnswer {
  success: boolean
  failureReason?: string
  envVars?: Record<string, string>
  knownFixEnv?: Record<string, string>
}

/** The answers of the launcher's steps; a step not given answers the quiet default. */
interface LauncherScript {
  prepareLaunch?: PrepareAnswer
  prepareWineLaunch?: PrepareWineAnswer
  setupWrapperEnvVars?: Record<string, string>
  setupEnvVars?: Record<string, string>
  getKnownFixesEnvVariables?: Record<string, string>
  setupWrappers?: string[]
  /** A step that rejects with this text (after its call is recorded), by step name. */
  throws?: Partial<Record<string, string>>
}

/** What the known-fix launch-overrides channel answers: a value, or a rejection with this text. */
type KnownFixAnswer = { value: unknown } | { rejects: string }

/** What the umu id channel answers: an id or `null`, or a rejection with this text. */
type UmuIdAnswer = { id: string | null } | { rejects: string }

export interface LaunchRigOptions extends Pick<
  LibraryRigOptions,
  'seedDir' | 'script' | 'settings' | 'setup' | 'processRunner' | 'spawn'
> {
  platform: OraclePlatform
  /** The per-game settings of every app a case touches, by app name. */
  gameSettings?: (rig: LibraryRig) => Record<string, Partial<GameSettings>>
  /** `configStore`'s `language`, the global store's answer. */
  globalLanguage?: string
  launcher?: LauncherScript
  /** What `commandRunner.getWinePath` answers, from the rig (a path inside the profile). */
  winePath?: (rig: LibraryRig) => string
  /** The text a `runWineCommand` rejects with, when its argv matches (the wine command is otherwise answered). */
  wineThrows?: (commandParts: readonly string[]) => string | undefined
  /** Puts the fake EPIC exe in the profile at `paths.fakeEpicExePath`. */
  fakeEpicExe?: boolean
  /** Puts an umu runner in the profile at `paths.defaultUmuPath` (and none on `PATH`). */
  umuInstalled?: boolean
  /** The settings the engine registry overlays on the stored ones (default: none, the stored ones come back). */
  engineOverlay?: Partial<GameSettings>
  knownFix?: KnownFixAnswer
  umuId?: UmuIdAnswer
  /**
   * The `legendary launch` call is recorded and answered from the script, and then rejects with this text, as a spawn
   * failure does (the funnel's exception path).
   */
  runnerThrows?: string
  /** Whether the process was started with `--no-gui`. */
  cliNoGui?: boolean
  /** Variables set on `process.env` for the case (restored afterwards), for example `USE_FAKE_EPIC_EXE`. */
  processEnv?: Record<string, string>
  /** Files written into the profile before the case runs; the key is a path from the rig. */
  files?: (rig: LibraryRig) => Record<string, string>
}

/** What a funnel `launch` call carries (the shell's own frame). */
export interface LaunchInput {
  appName: string
  launchArguments?: LaunchOption
  args?: string[]
  skipVersionCheck?: boolean
  /** The log hand-off the funnel sends (default: enabled, rotation owed). */
  log?: { disabled: boolean; rotate: boolean }
}

/** What one op answered, or what it threw (the funnel maps a throw to its own fixed failure). */
export interface Outcome {
  answer?: unknown
  threw?: string
}

export interface LaunchRig {
  readonly rig: LibraryRig
  readonly platform: OraclePlatform
  /** The path of the fake EPIC exe the paths name, and of the umu runner. */
  readonly fakeEpicExePath: string
  readonly umuPath: string
  /** `answerFunnelHook` `launch`. */
  launch(input: LaunchInput): Promise<Outcome>
  /** `answerFunnelHook` `launch_facts`. */
  facts(appName: string): Promise<Outcome>
  /** The `launchManagerCall` handler's `game_title`. */
  title(appName: string): Promise<Outcome>
  /** `legendarySetup`, what the hook production called before a wine launch (91.2-28: called directly, the hook is gone). */
  setup(appName: string): Promise<Outcome>
  exists(path: string): boolean
  /** Writes a file into the profile (its folder is made). */
  put(path: string, text: string): void
  /** The record of everything observed so far, normalised, ready to be a golden's body. */
  record(extra?: Json): Json
}

/** The JSON a golden holds: `undefined` fields dropped, a non-finite number as its name, deep copy. */
function plain(value: unknown): unknown {
  return JSON.parse(
    JSON.stringify(value, (_key, v: unknown) =>
      typeof v === 'number' && !Number.isFinite(v) ? String(v) : v
    ) ?? 'null'
  )
}

/** An Error's text without its stack frames (their paths and line numbers are not behaviour). */
const withoutFrames = (text: string): string =>
  text
    .split('\n')
    .filter((line) => !/^\s+at /.test(line))
    .join('\n')

/** The repo root: this file is `src/backend/testUtils/legendaryOracle/launchRig.ts`. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/**
 * A real i18next over the shipped English catalogs, set up as the sidecar's boot sets it (`ns: ['translation',
 * 'gamelib']`, `defaultNS: 'translation'`). The backend's own `i18next` import is the jest auto-mock (it answers
 * the key), so a dialog would record `box.error.launchAborted` and not the text a player reads; the rig points
 * the mock's `t` at this instance for the length of a case.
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

const KEYS_GAMELIB_READS = [
  'USE_FAKE_EPIC_EXE',
  'LEGENDARY_WRAPPER_EXE',
  'GAMEID',
  'SNAP',
  'LEGENDARY_CONFIG_PATH'
] as const

/** Runs a case under a quiet `process.env`; restores every variable it touched. */
function quietEnv(
  emptyBin: string,
  extra: Record<string, string>
): { baseline: Record<string, string>; restore: () => void } {
  const touched = new Map<string, string | undefined>()
  const set = (key: string, value: string | undefined): void => {
    if (!touched.has(key)) touched.set(key, process.env[key])
    if (value === undefined) delete process.env[key]
    else process.env[key] = value
  }
  for (const key of KEYS_GAMELIB_READS) set(key, undefined)
  set('PATH', emptyBin)
  for (const [key, value] of Object.entries(extra)) set(key, value)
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

export async function createLaunchRig<T>(
  options: LaunchRigOptions,
  fn: (rig: LaunchRig) => Promise<T> | T
): Promise<T> {
  return withLibraryRig(
    {
      seedDir: options.seedDir,
      epicOffline: false,
      bus: true,
      script: options.script ?? [],
      settings: options.settings,
      processRunner: options.processRunner,
      spawn: options.spawn,
      rustChannels: {
        [RUST_ENGINE_LAUNCH_SETTINGS_GET]: (args) => {
          const { stored } = (args[0] ?? {}) as { stored: Json }
          return { ...stored, ...options.engineOverlay }
        },
        [RUST_KNOWNFIX_LAUNCH_OVERRIDES]: () => {
          const answer = options.knownFix
          if (answer && 'rejects' in answer) throw new Error(answer.rejects)
          return answer ? answer.value : { launchArgs: [], exeOverride: null }
        },
        [RUST_INFO_UMU_GET]: () => {
          const answer = options.umuId
          if (answer && 'rejects' in answer) throw new Error(answer.rejects)
          return answer ? answer.id : null
        }
      },
      setup: async (rig) => {
        if (options.gameSettings) {
          ;(
            rig.deps as { gameConfigs: ManagerDeps['gameConfigs'] }
          ).gameConfigs = createTestGameConfigs(options.gameSettings(rig))
        }
        if (options.globalLanguage !== undefined) {
          rig.deps.stores.kvs.configStore.set(
            'language',
            options.globalLanguage
          )
        }
        await options.setup?.(rig)
      }
    },
    async (rig) => {
      if (options.seedDir) await rig.boot()
      const { deps, profile } = rig
      const normalise = (text: string): string => profile.normalise(text)
      const emptyBin = join(profile.home, 'empty-bin')
      mkdirSync(emptyBin, { recursive: true })
      const env = quietEnv(emptyBin, options.processEnv ?? {})
      const fakeEpicExePath = deps.paths.fakeEpicExePath
      const umuPath = deps.paths.defaultUmuPath
      const put = (path: string, text: string): void => {
        mkdirSync(dirname(path), { recursive: true })
        writeFileSync(path, text)
      }
      if (options.fakeEpicExe) put(fakeEpicExePath, 'MZ oracle stand-in\n')
      if (options.umuInstalled) put(umuPath, '#!/bin/sh\n')
      for (const [path, text] of Object.entries(options.files?.(rig) ?? {})) {
        put(path, text)
      }

      const timeline: string[] = []
      const launcherCalls: Json[] = []
      const wineCommands: Json[] = []
      const statusUpdates: unknown[] = []
      const dialogs: unknown[] = []
      const otherFrontend: Json[] = []
      const writerLines: Json[] = []

      // --- the launcher's steps ------------------------------------------------------------------
      const script = options.launcher ?? {}
      const targetOf = (writer: LogWriter): LogFrameTarget => writer.target
      const step = <R>(name: string, args: unknown, answer: R): R => {
        launcherCalls.push({ step: name, args: plain(args) })
        timeline.push(`launcher.${name}`)
        const thrown = script.throws?.[name]
        if (thrown !== undefined) throw new Error(thrown)
        return answer
      }
      const launcher = {
        prepareLaunch: (
          gameSettings: GameSettings,
          logWriter: LogWriter,
          gameInfo: GameInfo
        ) =>
          Promise.resolve(
            step(
              'prepareLaunch',
              { gameSettings, logWriter: targetOf(logWriter), gameInfo },
              script.prepareLaunch ?? { success: true }
            )
          ),
        prepareWineLaunch: (
          game: { getGameInfo: () => GameInfo },
          logWriter: LogWriter
        ) => {
          const info = game.getGameInfo()
          return Promise.resolve(
            step(
              'prepareWineLaunch',
              {
                game: { appName: info.app_name, runner: info.runner },
                logWriter: targetOf(logWriter)
              },
              script.prepareWineLaunch ?? { success: true, envVars: {} }
            )
          )
        },
        setupWrapperEnvVars: (wrapperEnv: unknown) =>
          Promise.resolve(
            step(
              'setupWrapperEnvVars',
              { wrapperEnv },
              script.setupWrapperEnvVars ?? {}
            )
          ),
        setupEnvVars: (gameSettings: GameSettings, installPath?: string) =>
          Promise.resolve(
            step(
              'setupEnvVars',
              { gameSettings, installPath },
              script.setupEnvVars ?? {}
            )
          ),
        getKnownFixesEnvVariables: (appName: string, runner: string) =>
          Promise.resolve(
            step(
              'getKnownFixesEnvVariables',
              { appName, runner },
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
            step(
              'setupWrappers',
              { gameSettings, mangoHudCommand, gameModeBin, gameScopeCommand },
              script.setupWrappers ?? []
            )
          )
      }
      ;(deps as { launcher: Launcher }).launcher =
        launcher as unknown as Launcher

      // --- the command runner's wine members and the runner's order -------------------------------
      const runner = deps.commandRunner
      runner.getWinePath = ((args: {
        path: string
        gameSettings: GameSettings
        variant: string
      }) => {
        launcherCalls.push({
          step: 'commandRunner.getWinePath',
          args: plain(args)
        })
        timeline.push('commandRunner.getWinePath')
        if (!options.winePath) {
          return Promise.reject(new Error('unscripted getWinePath call'))
        }
        return Promise.resolve(options.winePath(rig))
      }) as unknown as typeof runner.getWinePath
      runner.runWineCommand = ((args: {
        commandParts: string[]
        gameSettings: GameSettings
        gameInstallPath?: string
        wait?: boolean
        protonVerb?: string
      }) => {
        wineCommands.push(plain(args) as Json)
        timeline.push(`wine ${args.commandParts.join(' ')}`)
        const thrown = options.wineThrows?.(args.commandParts)
        if (thrown !== undefined) return Promise.reject(new Error(thrown))
        return Promise.resolve({ stdout: '', stderr: '' })
      }) as unknown as typeof runner.runWineCommand
      const realCallRunner = runner.callRunner
      runner.callRunner = (async (
        ...args: Parameters<typeof realCallRunner>
      ) => {
        timeline.push(`runner ${args[0].join(' ')}`)
        const result = await realCallRunner(...args)
        if (options.runnerThrows !== undefined && args[0][0] === 'launch') {
          throw new Error(options.runnerThrows)
        }
        return result
      }) as typeof realCallRunner
      const realRust = deps.requestRustInvoke
      ;(deps as { requestRustInvoke: typeof realRust }).requestRustInvoke = ((
        ...args: Parameters<typeof realRust>
      ) => {
        timeline.push(`rust ${String(args[0])}`)
        return realRust(...args)
      }) as typeof realRust

      // --- what reaches the renderer ----------------------------------------------------------------
      ;(
        deps as { sendFrontendMessage: ManagerDeps['sendFrontendMessage'] }
      ).sendFrontendMessage = ((channel: string, ...args: unknown[]) => {
        if (channel === 'gameStatusUpdate') {
          statusUpdates.push(plain(args[0]))
          const status = args[0] as { status?: string }
          timeline.push(`frontend gameStatusUpdate ${String(status.status)}`)
        } else if (channel === 'showDialog') {
          const [title, message, type, buttons, ackId] = args
          dialogs.push(plain({ title, message, type, buttons, ackId }))
          timeline.push(`frontend showDialog ${String(title)}`)
        } else {
          otherFrontend.push(plain({ channel, args }) as Json)
          timeline.push(`frontend ${channel}`)
        }
        return true
      }) as ManagerDeps['sendFrontendMessage']
      const spies: jest.SpyInstance[] = []
      spies.push(
        jest
          .spyOn(deps.appState, 'raiseMainWindowForInAppDialog')
          .mockImplementation(() => {
            timeline.push('appState.raiseMainWindowForInAppDialog')
          }) as unknown as jest.SpyInstance
      )

      const english = await englishTranslator()
      spies.push(
        jest
          .spyOn(
            i18nextModule as unknown as { t: (...args: unknown[]) => unknown },
            't'
          )
          .mockImplementation((...args: unknown[]) =>
            english.t(...args)
          ) as unknown as jest.SpyInstance
      )

      // --- the per-game log writer's lines and the forwarder's flush --------------------------------
      spies.push(
        jest.spyOn(logger, 'logLine').mockImplementation(((
          target: LogFrameTarget,
          rotate: boolean,
          level: string,
          prefix: string,
          message: unknown
        ) => {
          const text = withoutFrames(String(message))
          writerLines.push({ target, rotate, level, prefix, text })
          timeline.push(`writer ${level} ${text.split('\n')[0]}`)
        }) as never) as unknown as jest.SpyInstance,
        jest.spyOn(logger, 'enqueueLogEntry').mockImplementation(((
          target: LogFrameTarget,
          rotate: boolean,
          entry: { raw?: string }
        ) => {
          writerLines.push({ target, rotate, raw: entry.raw })
          timeline.push('writer raw')
        }) as never) as unknown as jest.SpyInstance,
        jest.spyOn(logger, 'flushLogForwarder').mockImplementation((() => {
          timeline.push('flushLogForwarder')
          return Promise.resolve()
        }) as never) as unknown as jest.SpyInstance
      )

      // --- the funnel -----------------------------------------------------------------------------------
      const funnelDeps: FunnelHookDeps = {
        libraryManagers: deps.libraryManagers,
        launchHooks: buildLaunchHooks(deps),
        config: deps.config,
        get gameConfigs() {
          return deps.gameConfigs
        },
        stores: deps.stores,
        isCLINoGui: options.cliNoGui ?? false
      }
      let titleHandler:
        | ((event: unknown, ...args: unknown[]) => Promise<unknown>)
        | undefined
      registerLaunchManagerHooks(
        {
          handle: (_channel: string, handler: never) => {
            titleHandler = handler
          }
        },
        funnelDeps
      )

      const inPlatform = async <R>(run: () => Promise<R>): Promise<R> =>
        withInjected(
          [
            injectPlatform(options.platform),
            ...(options.cliNoGui
              ? [
                  (() => {
                    const replaced = jest.replaceProperty(
                      environment,
                      'isCLINoGui',
                      true
                    )
                    return () => replaced.restore()
                  })()
                ]
              : [])
          ],
          run
        )
      const outcome = async (run: () => Promise<unknown>): Promise<Outcome> => {
        try {
          return { answer: plain(await inPlatform(run)) }
        } catch (error) {
          return { threw: normalise(String(error)) }
        }
      }

      const launchRig: LaunchRig = {
        rig,
        platform: options.platform,
        fakeEpicExePath,
        umuPath,
        launch: (input) =>
          outcome(() => {
            const call = launchManagerCallUnion.parse([
              'launch',
              {
                runner: 'legendary',
                appName: input.appName,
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
                    appName: input.appName,
                    runner: 'legendary',
                    type: 'launch'
                  },
                  disabled: input.log?.disabled ?? false,
                  rotate: input.log?.rotate ?? true
                }
              }
            ])
            return answerFunnelHook(funnelDeps, call as never)
          }),
        facts: (appName) =>
          outcome(() => {
            const call = launchManagerCallUnion.parse([
              'launch_facts',
              { runner: 'legendary', appName }
            ])
            return answerFunnelHook(funnelDeps, call as never)
          }),
        title: (appName) =>
          outcome(() => {
            const call = launchManagerCallUnion.parse([
              'game_title',
              { runner: 'legendary', appName }
            ])
            if (!titleHandler) throw new Error('the hooks were not registered')
            return titleHandler(undefined, ...call)
          }),
        setup: (appName) =>
          outcome(async () => {
            const writer = new LogWriter(
              {
                kind: 'game',
                appName,
                runner: 'legendary',
                type: 'launch'
              },
              false,
              { rotationOwed: true }
            )
            // 91.2-28: the hook is gone (Epic's launch is Rust's), so the oracle calls the TS setup it records directly.
            await legendarySetup(deps, appName, writer)
            return null
          }),
        exists: (path) => existsSync(path),
        put,
        record(extra = {}) {
          const base = rig.record()
          const runnerCalls = (
            (base.runnerCalls ?? []) as Array<{ env: Record<string, string> }>
          ).map((call) => ({
            ...call,
            env: Object.fromEntries(
              Object.entries(call.env).filter(
                ([key, value]) =>
                  value !== normalise(env.baseline[key] ?? '\u0000')
              )
            )
          }))
          const body: Json = {
            launcherCalls,
            wineCommands,
            runnerCalls,
            statusUpdates,
            dialogs,
            ...(otherFrontend.length ? { otherFrontend } : {}),
            logs: (base.logs as Array<{ text: string }>).map((line) => ({
              ...line,
              text: withoutFrames(line.text)
            })),
            writerLines,
            rustInvocations: base.rustInvocations,
            storeWrites: base.storeWrites,
            bus: base.bus,
            timeline,
            ...extra
          }
          return profile.normaliseValue(plain(body)) as Json
        }
      }
      try {
        return await fn(launchRig)
      } finally {
        for (const spy of spies) spy.mockRestore()
        env.restore()
      }
    }
  )
}
