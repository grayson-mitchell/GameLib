/**
 * The Steam Stop oracle (Phase 90.2, D-14): the golden/stop family, recorded from the TypeScript before
 * the Rust port of Stop (90.2-11).
 *
 * Drives the real `SteamGame.stop()` on a real `SteamGame`, so its whole non-bridge cascade runs in
 * order and is recorded: the native install-in-flight abort (the in-flight table's `steamlib_session_native`
 * `aborted` push and the abort registry's call), the delegated-install cancel
 * (`steampoll_install_cancel_delegated`), the tracked `steam-direct` child (`runner.killTracked`), the
 * launch watch cancel, then `stopSteamLaunchedGame` (pids by executable path under the install folder,
 * SIGTERM, the bounded grace on the clock, SIGKILL only for rescanned survivors; on win32 `taskkill /PID`
 * with no /F or /T, then TerminateProcess) and the terminal `done` frame.
 *
 * The bridge half of the cascade (the per-game bottle stop, the bridge helper stop and the bottle
 * monitor) belongs to 96. It is stubbed at its entry and recorded only as a hand-off in
 * `result.terminals`; none of its internals are recorded.
 *
 * Stop runs over the production wire (`steamLaunchedStopDeps`), with only the host facts a recorder must
 * not read replaced by the case's world: the platform, the Steam libraries, the signal seam, `/proc/<pid>/exe`,
 * `realpath` and the own pids. The signal seam throws like `process.kill` and records every SIGTERM and
 * SIGKILL in `kills` with the pid's scripted start stamp, so 90.2-11 can replay each through the stamped
 * kill. Signal-0 liveness probes are counted in `result.probes`, not recorded as kills. No real pid is
 * ever signalled and no real process table is read (T-90.2-06): every pid is synthetic and every process
 * listing (`/bin/ps`, `lsof`, the PowerShell CIM scan) and every `taskkill` is a scripted `helper` spawn.
 * Every case asserts that nothing outside the install folder (Steam included) was signalled.
 *
 * One op, `stop`: `game.stop()`, with the clock moved one poll (250 ms) at a time while a timer is
 * pending, so the grace lands at its exact millisecond. `result` is `{ outcome, terminals, log, probes,
 * signalErrors }`: the `stopSteamLaunchedGame` answer (null when the cascade returned before it), the
 * hand-offs reached in order, the stop log lines, the liveness probe count, and the signals that threw.
 *
 * Tag `none` throughout. `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default compares. Quirks are
 * recorded as the TS behaves (D-18) and listed in 90.2-03-SUMMARY.md.
 */
import SteamGame from 'backend/storeManagers/steam/games'
import * as steamLaunched from 'backend/storeManagers/steam/steamLaunchedDeps'
import * as stopModule from 'backend/storeManagers/steam/stopSteamLaunchedGame'
import * as bottleLifecycle from 'backend/storeManagers/steam/bridgeBottleLifecycle'
import { bridgeBottleNameFor } from 'backend/storeManagers/steam/bridgeBottle'
import { createSteamGameSessionState } from 'backend/storeManagers/steam/gameSessionState'
import * as gameSessionStateModule from 'backend/storeManagers/steam/gameSessionState'
import type {
  SteamLaunchWatch,
  SteamLaunchWatchRegistry
} from 'backend/storeManagers/steam/steamLaunchWatch'
import type { StopSteamLaunchedOutcome } from 'backend/storeManagers/steam/stopSteamLaunchedGame'
import type { ManagerDeps } from 'backend/services/types'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamLaunchGoldenMode,
  syncManifest,
  withSteamLaunchOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'stop'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const STOP_FLOOR = 35

/** The production wire, captured before any case spies on it. */
const realStopDeps = steamLaunched.steamLaunchedStopDeps
const realStop = stopModule.stopSteamLaunchedGame

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds, pids, stamps and names only, T-90.2-04)
// ---------------------------------------------------------------------------------------------

/** A synthetic appId on no list. */
const APP = '900400'
const INSTALLDIR = 'Oracle Game'
/** The darwin and linux Steam libraries, under the profile. */
const DARWIN_LIB = '<HOME>/Library/Application Support/Steam'
const LINUX_LIB = '<HOME>/.local/share/Steam'
/** The win32 Steam library (a synthetic drive path; nothing on disk is read through it). */
const WIN_LIB = 'C:\\Steam'
/** GameLib's own pids, never admitted by a scan. */
const SELF_PIDS = [900, 901]
/** The pid Steam itself runs as in every listing: it must never be signalled. */
const STEAM_PID = 311
/** The poll the production stop waits between liveness probes. */
const POLL_MS = 250

type OraclePlatform = 'darwin' | 'linux' | 'win32'

/** Where a scripted process runs from; only `folder` may ever be signalled. */
type Where = 'folder' | 'steam' | 'other'

/** One scripted process. `line` is its listing text (`<FOLDER>` and `<HOME>` are substituted). */
interface Proc {
  where: Where
  /** The process start time the stamped kill is checked against (synthetic). */
  stamp: number
  line?: string
  /** Alive at the start of the case (default true). */
  alive?: boolean
  /** What SIGTERM does (default `exit`): exit (at once, or `exitAfterMs` later) or nothing. */
  onTerm?: 'exit' | 'ignore'
  exitAfterMs?: number
  /** An error code SIGTERM / SIGKILL throws for this pid instead of acting. */
  termError?: 'EPERM'
  killError?: 'EPERM'
  /** Signal 0 throws EPERM for this pid (alive, not ours to probe). */
  probeEperm?: boolean
}

/** The facts Stop reads. */
interface StopWorld {
  /** The Steam libraries, or `throws` to reject the read. */
  libs: string[] | 'throws'
  /** The ACF installdir the Rust read answers, or null. */
  installdir: string | null
  procs: Record<string, Proc>
  /** linux: each pid's `/proc/<pid>/exe`. */
  exes: Record<string, string>
}

/** The cascade ahead of the Steam-launched stop. */
interface Cascade {
  /** A native depot download in flight for the app. */
  inFlight?: boolean
  /** What `steampoll_install_cancel_delegated` answers (default false), or `reject`. */
  delegated?: boolean | 'reject'
  /** How many tracked `steam-direct` children `killTracked` ends (default 0). */
  tracked?: number
  /** A live bridge launch record: the app's own per-game bottle, or the shared one. */
  bridgeBottle?: 'own' | 'shared'
  /** The bottle process monitor's live phase, or null. */
  monitorPhase?: string | null
  /** A launch watch for the app, and whether it has shown `launching`. */
  watch?: { shown: boolean } | null
}

/**
 * A scripted process run: a scan of the listed pids; a win32 `taskkill /PID` close request for `close`
 * (an exit 0 delivers it, so the pid does what its `onTerm` says); or a raw reply.
 */
type SpawnScript =
  | { scan: number[] }
  | { close: number; code: number | null; timedOut?: boolean }
  | { code: number | null; stdout: string; timedOut?: boolean }

const steamLine = (platform: OraclePlatform): string =>
  platform === 'win32'
    ? 'C:\\Program Files (x86)\\Steam\\steam.exe'
    : platform === 'linux'
      ? `${LINUX_LIB}/ubuntu12_32/steam`
      : `${DARWIN_LIB}/Steam.AppBundle/Steam/Contents/MacOS/steam_osx`

const folderLine = (platform: OraclePlatform): string =>
  platform === 'win32'
    ? `${WIN_LIB}\\steamapps\\common\\${INSTALLDIR}\\Game.exe`
    : platform === 'linux'
      ? '<FOLDER>/OracleGame.x86_64'
      : `<FOLDER>/${INSTALLDIR}.app/Contents/MacOS/${INSTALLDIR}`

const otherLine = (platform: OraclePlatform): string =>
  platform === 'win32' ? 'C:\\Windows\\System32\\smss.exe' : '-zsh'

/** The posix install folder the production resolver joins (`<lib>/steamapps/common/<installdir>`). */
const posixFolder = (platform: OraclePlatform): string =>
  `${platform === 'linux' ? LINUX_LIB : DARWIN_LIB}/steamapps/common/${INSTALLDIR}`

/** `<HOME>` and `<FOLDER>` in a seeded value stand for the profile root and the install folder. */
function substitute<T>(
  value: T,
  p: SteamLaunchOracleProfile,
  platform: OraclePlatform
): T {
  const text = JSON.stringify(value)
    .split('<FOLDER>')
    .join(posixFolder(platform))
    .split('<HOME>')
    .join(p.home)
  return JSON.parse(text) as T
}

function lineOf(proc: Proc, platform: OraclePlatform): string {
  if (proc.line !== undefined) return proc.line
  if (proc.where === 'folder') return folderLine(platform)
  if (proc.where === 'steam') return steamLine(platform)
  return otherLine(platform)
}

/** A process listing of the given pids, Steam always last. */
function listing(
  world: StopWorld,
  pids: number[],
  platform: OraclePlatform
): string {
  const eol = platform === 'win32' ? '\r\n' : '\n'
  return [...pids, STEAM_PID]
    .map((pid) => {
      const proc = world.procs[String(pid)]
      if (!proc) throw new Error(`oracle: pid ${pid} is not in the world`)
      return `${pid} ${lineOf(proc, platform)}${eol}`
    })
    .join('')
}

// ---------------------------------------------------------------------------------------------
// The stop run
// ---------------------------------------------------------------------------------------------

interface Terminal {
  name: string
  args: unknown
}

interface StopRun {
  game: SteamGame
  terminals: Terminal[]
  log: Array<[string, string]>
  outcomes: StopSteamLaunchedOutcome[]
  signalErrors: Array<{ pid: number; signal: string; code: string }>
  probes: { count: number }
  /** Restores every spy the run installed. */
  restore(): void
}

const errno = (code: string): Error =>
  Object.assign(new Error(`oracle: ${code}`), { code })

/** Lets every microtask chain the current work started land (scripted replies are promise-resolved). */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 3; i++) await new Promise((r) => setImmediate(r))
}

function stopRun(
  p: SteamLaunchOracleProfile,
  world: StopWorld,
  spawns: SpawnScript[],
  cascade: Cascade
): StopRun {
  const platform = p.platform as OraclePlatform
  const terminals: Terminal[] = []
  const log: Array<[string, string]> = []
  const outcomes: StopSteamLaunchedOutcome[] = []
  const signalErrors: StopRun['signalErrors'] = []
  const probes = { count: 0 }
  /** When each pid that obeyed SIGTERM late exits, on the clock. */
  const diesAt = new Map<number, number>()

  const dead = (pid: number): boolean => {
    const proc = world.procs[String(pid)]
    if (!proc || proc.alive === false) return true
    const at = diesAt.get(pid)
    return at !== undefined && p.clock.now() >= at
  }
  const fail = (pid: number, signal: string, code: string): never => {
    signalErrors.push({ pid, signal, code })
    throw errno(code)
  }
  const signal = (pid: number, sig: 'SIGTERM' | 'SIGKILL' | 0): void => {
    const proc = world.procs[String(pid)]
    if (sig === 0) {
      probes.count++
      if (proc?.probeEperm) throw errno('EPERM')
      if (dead(pid)) throw errno('ESRCH')
      return
    }
    p.recordKill({ pid, signal: sig, stamp: proc?.stamp ?? null })
    if (sig === 'SIGTERM' && proc?.termError)
      return fail(pid, sig, proc.termError)
    if (sig === 'SIGKILL' && proc?.killError)
      return fail(pid, sig, proc.killError)
    if (!proc || dead(pid)) return fail(pid, sig, 'ESRCH')
    if (sig === 'SIGKILL') {
      proc.alive = false
      return
    }
    obey(pid, proc)
  }
  /** A delivered SIGTERM or close request: the pid exits (at once or later) or ignores it. */
  function obey(pid: number, proc: Proc): void {
    if ((proc.onTerm ?? 'exit') === 'ignore') return
    if (proc.exitAfterMs === undefined) proc.alive = false
    else diesAt.set(pid, p.clock.now() + proc.exitAfterMs)
  }

  for (const s of spawns) {
    if ('scan' in s) {
      p.scriptSpawn({
        code: 0,
        stdout: substitute(listing(world, s.scan, platform), p, platform)
      })
    } else if ('close' in s) {
      p.scriptSpawn(() => {
        const proc = world.procs[String(s.close)]
        if (s.code === 0 && proc && !dead(s.close)) obey(s.close, proc)
        return {
          code: s.code,
          stdout: '',
          ...(s.timedOut ? { timedOut: true } : {})
        }
      })
    } else {
      p.scriptSpawn(substitute(s, p, platform))
    }
  }

  const session = {
    ...createTestSteamSession(p.rustDeps),
    gameSession: createSteamGameSessionState(p.rustDeps)
  }
  const registry: SteamLaunchWatchRegistry = new Map()
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    steamSession: session,
    aborts: {
      call: (id: string) =>
        terminals.push({ name: 'install-abort', args: { appId: id } })
    },
    runner: {
      run: (file: string, args: string[], opts?: { timeoutMs?: number }) =>
        p.runHelper([file, ...args], opts?.timeoutMs),
      killTracked: (query: { runner: string; key: string }) => {
        terminals.push({ name: 'kill-tracked', args: query })
        return cascade.tracked ?? 0
      }
    },
    clock: p.clock,
    paths: { userHome: p.home },
    config: { getSettings: () => ({}) },
    bridgeHelpers: {
      stop: (id: string) =>
        terminals.push({ name: 'bridge-helper-stop', args: { appId: id } })
    },
    steamLaunchRuntime: {
      monitors: {
        getBottleProcessMonitorPhase: () => cascade.monitorPhase ?? null,
        stopBottleProcessMonitor: (id: string) =>
          terminals.push({ name: 'bottle-monitor-stop', args: { appId: id } })
      }
    },
    libraryManagers: { steam: { launchWatches: registry } },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps

  p.scriptRust('steamlib_session_native', {})
  p.scriptRust('steampoll_install_cancel_delegated', () =>
    cascade.delegated === 'reject'
      ? Promise.reject(new Error('oracle: delegated cancel unreachable'))
      : (cascade.delegated ?? false)
  )
  p.scriptRust('steaminstall_read_acf_installdir', () => world.installdir)

  if (cascade.inFlight) {
    session.gameSession.nativeInstallsInFlight.set(APP, {
      promise: new Promise(() => undefined),
      aborted: false
    })
  }
  if (cascade.bridgeBottle) {
    session.gameSession.bridgeLaunchBottles.set(APP, {
      bottle:
        cascade.bridgeBottle === 'own'
          ? (bridgeBottleNameFor(APP) as string)
          : 'GameLibSteamBridge'
    })
  }
  if (cascade.watch) {
    const watch: SteamLaunchWatch = {
      shown: cascade.watch.shown,
      cancel: () =>
        terminals.push({ name: 'watch-cancel', args: { appId: APP } }),
      noteRelaunch: () => undefined,
      settled: Promise.resolve()
    }
    registry.set(APP, watch)
  }

  const spies = [
    jest
      .spyOn(steamLaunched, 'steamLaunchedStopDeps')
      .mockImplementation((d: ManagerDeps) => ({
        ...realStopDeps(d),
        platform,
        log: {
          info: (m: string) => void log.push(['info', m]),
          warn: (m: string) => void log.push(['warn', m])
        },
        getSteamLibraries: () =>
          world.libs === 'throws'
            ? Promise.reject(new Error('oracle: libraries unreadable'))
            : Promise.resolve(substitute(world.libs, p, platform)),
        signal,
        readExe: (pid: number) => {
          const exe = world.exes[String(pid)]
          return exe === undefined ? undefined : substitute(exe, p, platform)
        },
        realpath: (path: string) => path,
        selfPids: SELF_PIDS
      })),
    jest
      .spyOn(stopModule, 'stopSteamLaunchedGame')
      .mockImplementation(async (...args) => {
        const out = await realStop(...args)
        outcomes.push(out)
        return out
      }),
    jest
      .spyOn(bottleLifecycle, 'stopPerGameBridgeBottle')
      .mockImplementation((_d, id) => {
        terminals.push({ name: 'bridge-bottle-stop', args: { appId: id } })
        return Promise.resolve({ status: 'stopped' as const })
      }),
    // 90.2-07 (ruling 5): the bridge half's `syncBridgeRunning` after the bottle record is deleted pushes
    // `steamlib_bridge_running` to the owner. It is bridge-half bookkeeping (96), so like the rest of that half its
    // internals are not recorded: the goldens stay the non-bridge record 90.2-11 replays.
    jest
      .spyOn(gameSessionStateModule, 'syncBridgeRunning')
      .mockImplementation(() => undefined)
  ]

  return {
    game: new SteamGame(APP, deps),
    terminals,
    log,
    outcomes,
    signalErrors,
    probes,
    restore: () => {
      for (const s of spies) s.mockRestore()
    }
  }
}

/** Runs `promise` to settlement, moving the clock one poll at a time while a timer is pending. */
async function drive(
  p: SteamLaunchOracleProfile,
  promise: Promise<void>
): Promise<void> {
  let done = false
  let failure: unknown = null
  promise.then(
    () => {
      done = true
    },
    (error: unknown) => {
      done = true
      failure = error
    }
  )
  for (let i = 0; i < 400 && !done; i++) {
    await settle()
    if (done) break
    if (p.clock.pendingCount() > 0) p.advance(POLL_MS)
  }
  if (!done) throw new Error('oracle: stop never settled')
  if (failure !== null) {
    throw failure instanceof Error
      ? failure
      : new Error(JSON.stringify(failure))
  }
}

/** The prohibition: Stop never signals a pid outside the install folder, and never Steam. */
function assertOnlyFolderPidsSignalled(
  world: StopWorld,
  step: GoldenStep
): void {
  for (const kill of step.kills) {
    expect(kill.pid).not.toBe(STEAM_PID)
    expect(world.procs[String(kill.pid)]?.where).toBe('folder')
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface OracleCase {
  id: string
  tag: GateTag
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<{
    seed: Partial<GoldenSeed>
    steps: GoldenStep[]
  }>
}

interface StopCaseOpts {
  world?: Partial<StopWorld>
  spawns?: SpawnScript[]
  cascade?: Cascade
}

const defaultLibs = (platform: OraclePlatform): string[] => [
  platform === 'win32' ? WIN_LIB : platform === 'linux' ? LINUX_LIB : DARWIN_LIB
]

const stopCase = (
  id: string,
  o: StopCaseOpts,
  extra: { tag?: GateTag; options?: SteamLaunchOracleOptions } = {}
): OracleCase => ({
  id,
  tag: extra.tag ?? 'none',
  options: extra.options,
  run: async (p) => {
    const platform = p.platform as OraclePlatform
    const world: StopWorld = {
      libs: defaultLibs(platform),
      installdir: INSTALLDIR,
      exes: {},
      ...(o.world ?? {}),
      procs: {
        [String(STEAM_PID)]: { where: 'steam', stamp: 1_795_900_000_311 },
        ...(o.world?.procs ?? {})
      }
    }
    const seedWorld = JSON.parse(JSON.stringify(world)) as StopWorld
    const cascade = o.cascade ?? {}
    const spawns = o.spawns ?? []
    const run = stopRun(p, world, spawns, cascade)
    try {
      // The seeded in-flight entry's `begin` push is the seed, not the step.
      await settle()
      p.takeRecorded()
      const stopped = run.game.stop()
      await drive(p, stopped)
      const step = recordStep(
        p,
        'stop',
        { appId: APP },
        {
          outcome: run.outcomes[0] ?? null,
          terminals: run.terminals,
          log: run.log,
          probes: run.probes.count,
          signalErrors: run.signalErrors
        }
      )
      assertOnlyFolderPidsSignalled(world, step)
      return {
        seed: {
          config: { selfPids: SELF_PIDS, pollMs: POLL_MS, graceMs: 5000 },
          bridge: { world: seedWorld, cascade, spawns }
        },
        steps: [step]
      }
    } finally {
      run.restore()
    }
  }
})

/** A game pid under the install folder. */
const game = (stamp: number, extra: Partial<Proc> = {}): Proc => ({
  where: 'folder',
  stamp,
  ...extra
})

const CASES: readonly OracleCase[] = [
  // ── the tracer: two pids under the folder obey SIGTERM, Steam is listed and never touched ──
  stopCase('stop--posix-term-then-exit', {
    world: {
      procs: {
        '23175': game(1_795_953_500_175, { exitAfterMs: 500 }),
        '23176': game(1_795_953_500_176, { exitAfterMs: 500 })
      }
    },
    spawns: [{ scan: [23175, 23176] }]
  }),

  // ── posix: SIGTERM, the bounded grace, SIGKILL only for rescanned survivors ──
  stopCase('stop--posix-term-immediate-exit', {
    world: { procs: { '23175': game(1_795_953_500_175) } },
    spawns: [{ scan: [23175] }]
  }),
  stopCase('stop--posix-survivors-killed-after-grace', {
    world: {
      procs: {
        '23175': game(1_795_953_500_175, { onTerm: 'ignore' }),
        '23176': game(1_795_953_500_176, { onTerm: 'ignore' })
      }
    },
    spawns: [{ scan: [23175, 23176] }, { scan: [23175, 23176] }]
  }),
  stopCase('stop--posix-one-survivor-killed', {
    world: {
      procs: {
        '23175': game(1_795_953_500_175, { exitAfterMs: 1000 }),
        '23176': game(1_795_953_500_176, { onTerm: 'ignore' })
      }
    },
    spawns: [{ scan: [23175, 23176] }, { scan: [23176] }]
  }),
  stopCase('stop--posix-grace-rescan-empty-no-kill', {
    world: {
      procs: { '23175': game(1_795_953_500_175, { onTerm: 'ignore' }) }
    },
    spawns: [{ scan: [23175] }, { scan: [] }]
  }),
  stopCase('stop--posix-exits-at-grace-boundary', {
    world: {
      procs: { '23175': game(1_795_953_500_175, { exitAfterMs: 5000 }) }
    },
    spawns: [{ scan: [23175] }, { scan: [23175] }]
  }),
  stopCase('stop--posix-gone-between-scan-and-signal', {
    world: {
      procs: {
        '23175': game(1_795_953_500_175, { alive: false }),
        '23176': game(1_795_953_500_176)
      }
    },
    spawns: [{ scan: [23175, 23176] }]
  }),
  stopCase('stop--posix-all-gone-before-signal-no-process', {
    world: {
      procs: { '23175': game(1_795_953_500_175, { alive: false }) }
    },
    spawns: [{ scan: [23175] }]
  }),
  stopCase('stop--posix-eperm-term-logged-and-skipped', {
    world: {
      procs: {
        '23175': game(1_795_953_500_175, { termError: 'EPERM' }),
        '23176': game(1_795_953_500_176)
      }
    },
    spawns: [{ scan: [23175, 23176] }]
  }),
  stopCase('stop--posix-eperm-term-only-pid-no-process', {
    world: {
      procs: { '23175': game(1_795_953_500_175, { termError: 'EPERM' }) }
    },
    spawns: [{ scan: [23175] }]
  }),
  stopCase('stop--posix-eperm-probe-counts-alive-then-kill-fails', {
    world: {
      procs: {
        '23175': game(1_795_953_500_175, {
          probeEperm: true,
          killError: 'EPERM'
        })
      }
    },
    spawns: [{ scan: [23175] }, { scan: [23175] }]
  }),

  // ── probe STM-02-p3a (empty): no pids under the folder ──
  stopCase('stop--posix-no-pids-under-folder', {
    world: { procs: { '512': { where: 'other', stamp: 1_795_953_400_512 } } },
    spawns: [{ scan: [512] }]
  }),
  stopCase('stop--posix-self-pid-excluded', {
    world: { procs: { '900': game(1_795_953_000_900) } },
    spawns: [{ scan: [900] }]
  }),

  // ── what the scan admits ──
  stopCase('stop--posix-shell-launcher-in-steam-helper-and-sibling-out', {
    world: {
      procs: {
        '23180': game(1_795_953_500_180, {
          line: `/bin/bash <FOLDER>/${INSTALLDIR}.app/Contents/MacOS/run.sh`
        }),
        '23181': {
          where: 'other',
          stamp: 1_795_953_500_181,
          line: '<FOLDER>/steamwebhelper'
        },
        '23182': {
          where: 'other',
          stamp: 1_795_953_500_182,
          line: '<FOLDER>2/OracleGame2'
        },
        '23183': {
          where: 'other',
          stamp: 1_795_953_500_183,
          line: '/usr/bin/tail -f <FOLDER>/log.txt'
        }
      }
    },
    spawns: [{ scan: [23180, 23181, 23182, 23183] }]
  }),
  stopCase('stop--posix-relative-argv-resolved-by-lsof', {
    world: {
      procs: {
        '23190': game(1_795_953_500_190, { line: './Game.bin.osx' }),
        '23191': {
          where: 'other',
          stamp: 1_795_953_500_191,
          line: './elsewhere/tool'
        }
      }
    },
    spawns: [
      { scan: [23190, 23191] },
      {
        code: 0,
        stdout:
          'p23190\nftxt\nn<FOLDER>/Game.bin.osx\np23191\nftxt\nn<HOME>/elsewhere/tool\n'
      }
    ]
  }),

  // ── the install folder is unresolvable ──
  stopCase('stop--no-folder-acf-has-no-installdir', {
    world: { installdir: null }
  }),
  stopCase('stop--no-folder-libraries-unreadable', {
    world: { libs: 'throws' }
  }),
  stopCase('stop--no-folder-no-libraries', { world: { libs: [] } }),
  stopCase('stop--ps-fails-outcome-failed', {
    spawns: [{ code: 1, stdout: '' }]
  }),

  // ── linux: the /proc exe filter ──
  stopCase(
    'stop--linux-proc-exe-filter',
    {
      world: {
        procs: {
          '23200': game(1_795_953_500_200),
          '23201': {
            where: 'other',
            stamp: 1_795_953_500_201,
            line: '/bin/sh <FOLDER>/start.sh'
          }
        },
        exes: {
          '23200': '<FOLDER>/OracleGame.x86_64',
          '23201': '/usr/bin/dash'
        }
      },
      spawns: [{ scan: [23200, 23201] }]
    },
    { options: { platform: 'linux' } }
  ),

  // ── win32: CIM listing, taskkill /PID (no /F, no /T), TerminateProcess for rescanned survivors ──
  stopCase(
    'stop--win32-close-then-exit',
    {
      world: { procs: { '42': game(1_795_953_500_042) } },
      spawns: [{ scan: [42] }, { close: 42, code: 0 }]
    },
    { options: { platform: 'win32' } }
  ),
  stopCase(
    'stop--win32-two-pids-one-closes-one-gone',
    {
      world: {
        procs: {
          '42': game(1_795_953_500_042, { exitAfterMs: 750 }),
          '43': game(1_795_953_500_043, { alive: false })
        }
      },
      spawns: [
        { scan: [42, 43] },
        { close: 42, code: 0 },
        { close: 43, code: 128 }
      ]
    },
    { options: { platform: 'win32' } }
  ),
  stopCase(
    'stop--win32-taskkill-128-gone-no-process',
    {
      world: { procs: { '42': game(1_795_953_500_042, { alive: false }) } },
      spawns: [{ scan: [42] }, { close: 42, code: 128 }]
    },
    { options: { platform: 'win32' } }
  ),
  stopCase(
    'stop--win32-unconfirmed-survivor-terminated',
    {
      world: {
        procs: { '42': game(1_795_953_500_042, { onTerm: 'ignore' }) }
      },
      spawns: [{ scan: [42] }, { close: 42, code: 1 }, { scan: [42] }]
    },
    { options: { platform: 'win32' } }
  ),
  stopCase(
    'stop--win32-taskkill-timeout-survivor-not-in-rescan',
    {
      world: {
        procs: { '42': game(1_795_953_500_042, { onTerm: 'ignore' }) }
      },
      spawns: [
        { scan: [42] },
        { close: 42, code: null, timedOut: true },
        { scan: [] }
      ]
    },
    { options: { platform: 'win32' } }
  ),

  // ── the cascade ahead of the Steam-launched stop ──
  stopCase('stop--cascade-native-install-in-flight-aborts-only', {
    cascade: { inFlight: true }
  }),
  stopCase('stop--cascade-delegated-install-cancelled', {
    cascade: { delegated: true }
  }),
  stopCase('stop--cascade-delegated-cancel-rejects-and-continues', {
    world: { procs: { '23175': game(1_795_953_500_175) } },
    spawns: [{ scan: [23175] }],
    cascade: { delegated: 'reject' }
  }),
  stopCase('stop--cascade-direct-tracked-child-ended', {
    cascade: { tracked: 1 }
  }),
  stopCase('stop--cascade-bridge-own-bottle-handoff', {
    cascade: { bridgeBottle: 'own' }
  }),
  stopCase('stop--cascade-bridge-shared-bottle-handoff', {
    cascade: { bridgeBottle: 'shared' }
  }),
  stopCase('stop--cascade-bottle-monitor-phase-handoff', {
    cascade: { monitorPhase: 'launching' }
  }),
  stopCase('stop--cascade-watch-cancelled-then-stopped', {
    world: { procs: { '23175': game(1_795_953_500_175) } },
    spawns: [{ scan: [23175] }],
    cascade: { watch: { shown: true } }
  }),
  stopCase('stop--cascade-watch-shown-no-process-sends-done', {
    spawns: [{ scan: [] }],
    cascade: { watch: { shown: true } }
  }),
  stopCase('stop--cascade-watch-not-shown-no-process-no-done', {
    spawns: [{ scan: [] }],
    cascade: { watch: { shown: false } }
  })
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam launch oracle: ${FAMILY}`, () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withSteamLaunchOracleProfile(async (p) => {
      const run = await c.run(p)
      const golden = goldenCase(p, {
        family: FAMILY,
        case: c.id,
        tag: c.tag,
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, STOP_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, STOP_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, STOP_FLOOR)
  })
})
