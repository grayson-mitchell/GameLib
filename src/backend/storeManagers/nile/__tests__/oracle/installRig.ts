/**
 * The rig of the nile install and setup oracles (92.2-09, D-12, D-13, D-15, D-18).
 *
 * A case is data plus a `drive`: the files and stores the profile starts with (`CaseSeed`, applied by the library rig's
 * own `applySeed`), the scripted runner steps, the answers of the seams a post-install reaches, and a `drive` that calls
 * the real TypeScript entry the way the download manager (or the launch hook) reaches it. `recordInstallCase` builds the
 * real `NileLibraryManager` over the scripted runner (`createNileCaseRig`), puts the recording seams on its deps, runs
 * the entry inside `withNileOracleProfile` (a fresh fake HOME, a pinned `Date`, an injected platform) and writes or
 * compares `golden/<family>/<caseId>.json`. Nothing is mocked as a module: the seams are the injected deps, the spies
 * record and pass through, and no process is spawned.
 *
 * The seams, each a recorder that answers what the case scripted:
 *   - the status sink: every `sendFrontendMessage` (`progressUpdate`, `gameStatusUpdate`, `refreshLibrary`, ...) and every
 *     event the backend bus carried (the install stall watchdog reads `progressUpdate-<app>` and
 *     `installAwaitingUser-<app>` from it);
 *   - the dialog seam (`dialogs.showMessageBox`): the options a player is shown, with the shipped English text, and a
 *     scripted answer (a button index, or a rejection);
 *   - the wine command runner (`runWineCommand`), `launcher.verifyWinePrefix` and `spawnAsync` (the Windows post-install
 *     PowerShell), each answering a scripted result;
 *   - the Rust channels other than the runner (`shortcuts_add`, `launch_tracked_kill`, the engine step, the wine check).
 * A golden is the library rig's shared shape (`family`, `case`, `platform`, `entry`, `input`, `reply`, `runnerCalls`,
 * `delivered`, `result`, `rust`, `log`) plus `progress`, `statusUpdates`, `bus`, `events`, `dialogs`, `wineCommands`,
 * `spawnCalls`, `prefixChecks`, `storeWrites`, `files` (the nile config dir's diff), `gameFiles` (the game folder, before
 * and after), `memory` (the manager's in-memory entry and installed map) and the `timeline` of all of it in order.
 *
 * Every string goes through the profile's path normaliser, and an Error's stack frames are dropped.
 */
import { existsSync, readdirSync } from 'fs'
import { join, relative, sep } from 'path'
import * as i18nextModule from 'i18next'
import type { AppSettings, ExecResult, GameSettings } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'
import type NileGame from 'backend/storeManagers/nile/games'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import {
  POST_INSTALL_EXIT_MARKER,
  POST_INSTALL_NONE_MARKER
} from 'backend/storeManagers/nile/windowsPostInstall'
import {
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  createNileCaseRig,
  nileGolden,
  settle,
  type NileCaseRig,
  type NileRunnerStep
} from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  applySeed,
  diffFiles,
  inMemoryInstalled,
  inMemoryLibrary,
  recordStoreWrites,
  snapshotConfigFiles,
  type CaseSeed
} from './libraryRig'
import { englishTranslator } from 'backend/testUtils/nileOracle/launchRig'

type Json = Record<string, unknown>

/** The Amazon title the 92.2-06 lifecycle transcripts were captured for; the install cases run on it. */
export const INSTALL_APP =
  'amzn1.adg.product.1d092246-e48f-40f6-83fd-924af905ca9b'
export const INSTALL_TITLE = 'Caravan SandWitch'

/** What one `spawnAsync` call (the Windows post-install PowerShell) was given. */
export interface SpawnCall {
  command: string
  argv: string[]
  options: unknown
  /** The `-FilePath` literal of the statement: the fuel.json Command, as the statement carries it. */
  filePath: string | undefined
}

/** What one scripted `spawnAsync` answers: a result, or a rejection with this message. */
export type SpawnAnswer =
  | {
      code: number | null
      stdout: string
      stderr: string
      /** What the child printed, one piece per read: each is handed to the call's `onData` before it answers. */
      chunks?: readonly string[]
    }
  | { rejects: string }

/** What one `runner.run` call (the mover's `rsync --version` probe) was given. */
export interface ProbeCall {
  command: string
  argv: string[]
  options: unknown
}

/** What one scripted `runner.run` answers: a result (a timed-out run has `code: null`), or a rejection. */
export type ProbeAnswer =
  | {
      code: number | null
      stdout?: string
      stderr?: string
      timedOut?: boolean
    }
  | { rejects: string }

/** A powershell.exe that ran the program and reported its exit code (the statement's marker line). */
export const powershellExit = (code: number): SpawnAnswer => ({
  code: 0,
  stdout: `${POST_INSTALL_EXIT_MARKER}${code}\r\n`,
  stderr: ''
})

/** A powershell.exe that started no process to wait for (the statement's other marker). */
export const powershellNoProcess = (): SpawnAnswer => ({
  code: 0,
  stdout: `${POST_INSTALL_NONE_MARKER}\r\n`,
  stderr: ''
})

/** A powershell.exe whose Start-Process threw: the message on stderr and exit 1. */
export const powershellFailure = (message: string): SpawnAnswer => ({
  code: 1,
  stdout: '',
  stderr: `${message}\r\n`
})

/**
 * A `spawn` script for the post-install: each Command answers the queued answers, one per spawn, the last repeating (a
 * Command that was not scripted rejects by name, so a missing script is never a silent answer).
 */
export function powershellByCommand(
  queues: Readonly<Record<string, readonly SpawnAnswer[]>>
): (call: SpawnCall) => SpawnAnswer {
  const left = Object.fromEntries(
    Object.entries(queues).map(([command, queue]) => [command, [...queue]])
  )
  return (call) => {
    const queue = call.filePath === undefined ? undefined : left[call.filePath]
    if (!queue || queue.length === 0) {
      return {
        rejects: `unscripted post-install program: ${call.filePath ?? '(no -FilePath)'}`
      }
    }
    return queue.length > 1 ? (queue.shift() as SpawnAnswer) : queue[0]!
  }
}

/** A dialog answer: the index of the button pressed, or a rejection (a failed transport). */
type DialogAnswer = number | { rejects: string }

/** What a `drive` is given. */
interface InstallDriveContext {
  profile: NileOracleProfile
  rig: NileCaseRig
  deps: ManagerDeps
  appName: string
  /** The seeded game's manager, as `getGame` hands it to the download manager. */
  game: NileGame
  /** One timeline step. */
  step(event: string): void
}

export interface InstallCase {
  /** The case id without its platform suffix. */
  name: string
  /** The entry driven, as `Class.method` or the function's name. */
  entry: string
  input?: Record<string, unknown>
  seed?: CaseSeed
  settings?: Partial<AppSettings>
  /** The game's stored settings (`GameConfigs.get(app).config`). */
  gameSettings?: Partial<GameSettings>
  /** The scripted runner steps, in call order; a function of the profile when a path shows. */
  script?:
    | readonly NileRunnerStep[]
    | ((profile: NileOracleProfile) => readonly NileRunnerStep[])
  /** The committed transcript cases (without the platform suffix) the script feeds; checked against the script. */
  feeds?: readonly string[]
  /** Answers for the Rust channels other than the runner; a channel not given answers its quiet default. */
  channels?: Readonly<Record<string, (args: unknown[]) => unknown>>
  /** Answers each `spawnAsync` call. */
  spawn?: (call: SpawnCall) => SpawnAnswer
  /**
   * Answers each `deps.runner.run` call (the install mover's `rsync --version`). A case that gives it records them as
   * `processCalls`; one that does not leaves the seam as the rig built it and records none.
   */
  probe?: (call: ProbeCall) => ProbeAnswer
  /**
   * Records `postSteps`: the TypeScript steps the entry ran that 92.3's shim must still run, named (`removeShortcuts`,
   * `removeNonSteamGame`, `addShortcuts`), in the order the entry asked for them.
   */
  postSteps?: boolean
  /** The buttons pressed, one per dialog; a dialog past the list presses Cancel (index 2). */
  dialogAnswers?: readonly DialogAnswer[]
  /** Whether the app is online (default true). */
  offline?: boolean
  /** Reached before the entry runs, after the seed. */
  prepare?(ctx: InstallDriveContext): void
  drive(ctx: InstallDriveContext): unknown
}

/** The Rust channels a case does not script answer these (what the shell answers when nothing is wrong). */
const QUIET_CHANNELS: Readonly<Record<string, (args: unknown[]) => unknown>> = {
  shortcuts_add: () => null,
  shortcuts_remove: () => null,
  shortcuts_steam_remove: () => null,
  launch_tracked_kill: () => 1,
  engine_launch_select: () => ({ kind: 'skip' }),
  engine_launch_end: () => null,
  engine_launch_settings_get: (args) => (args[0] as { stored: unknown }).stored,
  launch_check_wine_before_launch: () => ({ ok: true, log: [] })
}

/** The Rust channels the TypeScript's post-steps asked, and the TypeScript step each one is. */
const POST_STEP_CHANNELS: Readonly<Record<string, string>> = {
  shortcuts_add: 'addShortcuts',
  shortcuts_remove: 'removeShortcuts',
  shortcuts_steam_remove: 'removeNonSteamGame'
}

/** The post-steps an entry ran, named, in order (a channel that is no post-step is not one). */
function postStepsOf(rust: ReadonlyArray<{ channel: string }>): string[] {
  return rust.flatMap(({ channel }) => {
    const name = POST_STEP_CHANNELS[channel]
    return name === undefined ? [] : [name]
  })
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

/** The transcript case a step feeds, without the platform suffix; `undefined` for an inline or explicit reply. */
function baseTranscript(step: NileRunnerStep): string | undefined {
  return typeof step.transcript === 'string'
    ? step.transcript.replace(/--(linux|win32)$/, '')
    : undefined
}

/** The base ids a script feeds, sorted; the check that `feeds` says what the script does. */
function feedsOf(script: readonly NileRunnerStep[]): string[] {
  return [
    ...new Set(
      script.map(baseTranscript).filter((id): id is string => id !== undefined)
    )
  ].sort()
}

/** Every file under `root`, as sorted `/`-separated paths relative to it. */
function listFiles(root: string): string[] {
  const out: string[] = []
  const walk = (dir: string) => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else out.push(relative(root, full).split(sep).join('/'))
    }
  }
  walk(root)
  return out.sort()
}

/**
 * Runs one case on one platform and writes or compares its golden `<family>/<caseId>.json`.
 *
 * `caseId` is the full id (`<what>--<platform>`).
 */
export async function recordInstallCase(
  family: string,
  caseId: string,
  c: InstallCase,
  platform: OraclePlatform,
  takeLog: () => Promise<string[]>
): Promise<void> {
  await withNileOracleProfile(
    async (profile) => {
      const spies: jest.SpyInstance[] = []
      try {
        await runInstallCase(family, caseId, c, profile, takeLog, spies)
      } finally {
        for (const spy of spies.reverse()) spy.mockRestore()
      }
    },
    { platform }
  )
}

async function runInstallCase(
  family: string,
  caseId: string,
  c: InstallCase,
  profile: NileOracleProfile,
  takeLog: () => Promise<string[]>,
  spies: jest.SpyInstance[]
): Promise<void> {
  const script =
    typeof c.script === 'function' ? c.script(profile) : (c.script ?? [])
  const fed = feedsOf(script)
  const declared = [...(c.feeds ?? [])].sort()
  if (JSON.stringify(fed) !== JSON.stringify(declared)) {
    throw new Error(
      `case ${caseId} feeds ${JSON.stringify(fed)} but declares ${JSON.stringify(declared)}`
    )
  }

  const timeline: string[] = []
  /**
   * One timeline step. A download writes a progress update (a frontend message and a bus event) per parsed line, which
   * would bury every other step: they collapse to one `progress` entry per run (the `progress` list holds each one).
   */
  const step = (event: string): void => {
    if (/^(frontend progressUpdate|event progressUpdate-)/.test(event)) {
      if (timeline.at(-1) !== 'progress') timeline.push('progress')
      return
    }
    timeline.push(event)
  }
  const frontend: Json[] = []
  const events: Json[] = []
  const dialogs: unknown[] = []
  const wineCommands: Json[] = []
  const prefixChecks: Json[] = []
  const spawnCalls: Json[] = []
  const processCalls: Json[] = []

  const rig = createNileCaseRig(profile, script, {
    settings: c.settings,
    channels: { ...QUIET_CHANNELS, ...c.channels }
  })
  const { deps } = rig
  const appName = INSTALL_APP
  applySeed(profile, rig, c.seed ?? {})
  Object.assign(deps, {
    gameConfigs: createTestGameConfigs({ [appName]: c.gameSettings ?? {} })
  })
  const writes = recordStoreWrites(rig)

  // --- the status sink -----------------------------------------------------------------------
  Object.assign(deps, {
    sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
      frontend.push(plain({ channel, args }))
      const payload = args[0] as { status?: string } | undefined
      step(
        `frontend ${channel}${typeof payload?.status === 'string' ? ` ${payload.status}` : ''}`
      )
      return true
    }) as ManagerDeps['sendFrontendMessage']
  })
  const bus = deps.appRuntime.events as unknown as {
    emit: (name: string, ...args: unknown[]) => boolean
  }
  const realEmit = bus.emit.bind(bus)
  spies.push(
    jest.spyOn(bus, 'emit').mockImplementation(((
      name: string,
      ...args: unknown[]
    ) => {
      // A status or progress event carries the payload the frontend message of the same update just carried: say so
      // instead of writing it twice.
      const channel = name.startsWith('progressUpdate-')
        ? 'progressUpdate'
        : name
      const last = frontend.at(-1)
      const sameAsFrontend =
        last?.channel === channel &&
        JSON.stringify(last.args) === JSON.stringify(plain(args))
      events.push(
        sameAsFrontend
          ? { name, args: 'same as the frontend message just before' }
          : plain({ name, args })
      )
      step(`event ${name}`)
      return realEmit(name, ...args)
    }) as never) as unknown as jest.SpyInstance
  )

  // --- the dialog seam ----------------------------------------------------------------------
  const answers = [...(c.dialogAnswers ?? [])]
  Object.assign(deps, {
    dialogs: {
      showMessageBox: (options: unknown) => {
        dialogs.push(plain(options))
        step('dialog showMessageBox')
        const answer = answers.shift() ?? 2
        return typeof answer === 'number'
          ? Promise.resolve({ response: answer })
          : Promise.reject(new Error(answer.rejects))
      }
    }
  })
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

  // --- the wine command runner, the prefix check and spawnAsync -------------------------------
  const commandRunner = deps.commandRunner
  commandRunner.runWineCommand = ((args: { commandParts: string[] }) => {
    wineCommands.push(plain(args))
    step(`wine ${args.commandParts.join(' ')}`)
    return Promise.resolve({ stdout: '', stderr: '' } as ExecResult)
  }) as unknown as typeof commandRunner.runWineCommand
  Object.assign(deps, {
    launcher: {
      verifyWinePrefix: (gameSettings: GameSettings) => {
        prefixChecks.push(plain({ gameSettings }))
        step('launcher.verifyWinePrefix')
        return Promise.resolve({ res: { stdout: '', stderr: '' } })
      }
    }
  })
  Object.assign(deps, {
    spawnAsync: ((
      command: string,
      argv: string[],
      options: unknown,
      onData?: (data: string) => void
    ) => {
      const call: SpawnCall = {
        command,
        argv,
        options,
        filePath: /-FilePath '([^']*)'/.exec(argv[3] ?? '')?.[1]
      }
      spawnCalls.push(plain({ command, argv, options }))
      step(`spawn ${command} ${call.filePath ?? ''}`.trim())
      if (!c.spawn) {
        return Promise.reject(new Error('unscripted spawnAsync call'))
      }
      const answer = c.spawn(call)
      if ('rejects' in answer) return Promise.reject(new Error(answer.rejects))
      for (const chunk of answer.chunks ?? []) onData?.(chunk)
      return Promise.resolve({
        code: answer.code,
        stdout: answer.stdout,
        stderr: answer.stderr
      })
    }) as unknown as ManagerDeps['spawnAsync']
  })
  const probe = c.probe
  if (probe) {
    Object.assign(deps, {
      runner: {
        ...deps.runner,
        run: (command: string, argv: readonly string[], options: unknown) => {
          processCalls.push(plain({ command, argv, options }))
          step(`run ${command} ${argv.join(' ')}`.trim())
          const answer = probe({ command, argv: [...argv], options })
          return 'rejects' in answer
            ? Promise.reject(new Error(answer.rejects))
            : Promise.resolve({
                code: answer.code,
                signal: null,
                stdout: answer.stdout ?? '',
                stderr: answer.stderr ?? '',
                timedOut: answer.timedOut ?? false
              })
        }
      }
    })
  }
  if (c.offline) {
    spies.push(
      jest
        .spyOn(deps.onlineMonitor, 'isOnline')
        .mockReturnValue(false) as unknown as jest.SpyInstance
    )
  }

  const ctx: InstallDriveContext = {
    profile,
    rig,
    deps,
    appName,
    game: rig.manager.getGame(appName),
    step
  }
  c.prepare?.(ctx)

  // Lines logged while seeding are not the entry's.
  await takeLog()
  const gamesRoot = join(profile.home, 'Games')
  const gameFilesBefore = listFiles(gamesRoot)
  const filesBefore = snapshotConfigFiles(profile)

  const result = await settle(
    () => new Promise((resolve) => resolve(c.drive(ctx)))
  )
  // A shortcut add is started and not awaited by install and import: let it land.
  for (let i = 0; i < 3; i += 1) {
    await new Promise((resolve) => setImmediate(resolve))
  }
  rig.runner.expectAllConsumed()

  const sent = (channel: string): unknown[] =>
    frontend
      .filter((message) => message.channel === channel)
      .map((message) => (message.args as unknown[])[0])
  const extras = {
    progress: sent('progressUpdate'),
    statusUpdates: sent('gameStatusUpdate'),
    bus: frontend.filter(
      (message) =>
        message.channel !== 'progressUpdate' &&
        message.channel !== 'gameStatusUpdate'
    ),
    events,
    dialogs,
    wineCommands,
    prefixChecks,
    spawnCalls,
    ...(probe ? { processCalls } : {}),
    storeWrites: writes,
    files: diffFiles(filesBefore, snapshotConfigFiles(profile)),
    gameFiles: { before: gameFilesBefore, after: listFiles(gamesRoot) },
    memory: {
      library: inMemoryLibrary(rig.manager).filter(
        (game) => game.app_name === appName
      ),
      installed: inMemoryInstalled(rig.manager)
    },
    timeline
  }
  const golden = nileGolden(
    profile,
    rig,
    {
      family,
      caseId,
      entry: c.entry,
      input: { ...(c.input ?? {}), seed: c.seed ?? {} }
    },
    result,
    { log: (await takeLog()).map((line) => withoutFrames(line)) }
  )
  writeOrCompareGolden(family, caseId, {
    ...golden,
    ...(c.postSteps ? { postSteps: postStepsOf(golden.rust) } : {}),
    ...(profile.normaliseValue(plain(extras)) as Json)
  })
}
