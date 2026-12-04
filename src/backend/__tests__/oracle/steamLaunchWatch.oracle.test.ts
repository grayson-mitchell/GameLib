/**
 * The Steam launch-watch oracle (Phase 90.2, D-14): the golden/launch_watch family, recorded from the
 * TypeScript before the Rust port of the watch (90.2-10).
 *
 * Drives the real `startSteamLaunchWatch` and `cancelSteamLaunchWatch` over the production wire
 * (`steamLaunchWatchDeps`), so the Rust calls the watch makes are the real ones and are recorded in
 * `rust`: the poller read (`steampoll_running_last_app_id`), the win32 claim and its release
 * (`steampoll_running_hold`, `steampoll_running_release`), the win32 RunningAppID read
 * (`steampoll_read_running_app_id`, the Rust probe that replaced `reg query`, D-13) and the ACF
 * installdir read (`steaminstall_read_acf_installdir`). The status frames go through the real
 * `sendGameStatusUpdate` (`emits` and `bus`, `gameStatusUpdate`). Every process run is scripted and
 * recorded as a `helper` spawn (`/bin/ps` on posix, the PowerShell CIM scan on win32); nothing is spawned
 * and no real process table is read (T-90.2-05).
 *
 * The world is the case's: the Steam libraries and the installdir (`seed.bridge`), what the poller reads,
 * what Steam's RunningAppID reads, which pids are alive (the production probe is `process.kill(pid, 0)`,
 * which a recorder must never send, so liveness is a seeded fact) and, on linux, each pid's `/proc/<pid>/exe`.
 * A step may change it before it runs (`input.set`), so a replay applies the same change at the same point.
 *
 * Ops, all on the pinned clock (time moves only through `tick`):
 *  - `start`: `startSteamLaunchWatch(deps, appId, opts)`; `result` is `{ status, decided, settled, watching }`;
 *  - `tick`: applies `input.set`, then advances the clock by `input.ms`; `result` is `{ decided, settled,
 *    watching }` after the tick's work has landed;
 *  - `cancel`: `cancelSteamLaunchWatch(registry, appId)`; `result` is its answer plus the same three flags.
 * `decided` is whether `launchingDecided` has settled, `settled` whether the watch has finished, `watching`
 * whether the registry still holds it. Each frame lands in the step whose tick produced it, so a frame's
 * time is the step's `atMs`.
 *
 * Tags: the normal sequences and the poller hand-backs are `refresh-during-install` (gate item 1's
 * launching -> playing -> done leg), the rest `none`. `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the
 * default compares. Quirks are recorded as the TS behaves (D-18) and listed in 90.2-02-SUMMARY.md.
 */
import {
  cancelSteamLaunchWatch,
  startSteamLaunchWatch,
  type SteamLaunchWatchOptions,
  type SteamLaunchWatchRegistry
} from 'backend/storeManagers/steam/steamLaunchWatch'
import { steamLaunchWatchDeps } from 'backend/storeManagers/steam/steamLaunchedDeps'
import type { ManagerDeps } from 'backend/services/types'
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

const FAMILY = 'launch_watch'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const WATCH_FLOOR = 23

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds, pids and names only, T-90.2-04)
// ---------------------------------------------------------------------------------------------

/** A synthetic appId on no list. */
const APP = '900300'
const INSTALLDIR = 'Oracle Game'
/** The posix Steam library, under the profile. */
const POSIX_LIB = 'Library/Application Support/Steam'
/** The win32 Steam library (a synthetic drive path; nothing on disk is read through it). */
const WIN_LIB = 'C:\\Steam'
/** The watch's own pids, never admitted by a scan. */
const SELF_PIDS = [900]
/** The claim id the Rust poller answers a hold with. */
const CLAIM_ID = 7

// ---------------------------------------------------------------------------------------------
// The watch world
// ---------------------------------------------------------------------------------------------

/** The facts the watch reads, mutable between steps. */
interface WatchWorld {
  /** The Steam libraries `getSteamLibraries` answers (`<HOME>` for the profile root). */
  libs: unknown[]
  /** The ACF installdir the Rust read answers, or null. */
  installdir: string | null
  /** What `steampoll_running_last_app_id` answers. */
  lastAppId: number
  /** What `steampoll_read_running_app_id` answers. */
  running: number
  /** The pids alive now. */
  alive: number[]
  /** linux: each pid's `/proc/<pid>/exe`. */
  exes: Record<string, string>
  /** The claim stays in flight until a step sets `landClaim`. */
  holdPending: boolean
}

/** A change a step applies before it runs. `landClaim` settles a pending claim. */
type WorldChange = Partial<
  Pick<WatchWorld, 'lastAppId' | 'running' | 'alive'>
> & {
  landClaim?: boolean
}

interface WatchRun {
  deps: ManagerDeps
  world: WatchWorld
  registry: SteamLaunchWatchRegistry
  flags: { decided: boolean; settled: boolean }
  landClaim: (() => void) | null
}

/** `<HOME>` in a seeded value stands for the profile root. */
function homeIn<T>(value: T, home: string): T {
  return JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T
}

/** A scripted process-run reply: an exit code and stdout. */
interface SpawnReply {
  code: number | null
  stdout: string
  timedOut?: boolean
}

/** The posix install folder under the profile, as the watch resolves it. */
const posixFolder = `<HOME>/${POSIX_LIB}/steamapps/common/${INSTALLDIR}`
/** A posix `ps -o pid=,args=` listing: the given pids running the game binary, plus an unrelated shell. */
const psList = (pids: number[]): SpawnReply => ({
  code: 0,
  stdout:
    pids
      .map(
        (pid) =>
          `${pid} ${posixFolder}/${INSTALLDIR}.app/Contents/MacOS/${INSTALLDIR}\n`
      )
      .join('') + '  311 -zsh\n'
})
/** A win32 CIM listing: the given pids running the game exe, CRLF-joined. */
const cimList = (pids: number[]): SpawnReply => ({
  code: 0,
  stdout:
    pids
      .map(
        (pid) =>
          `${pid} ${WIN_LIB}\\steamapps\\common\\${INSTALLDIR}\\Game.exe\r\n`
      )
      .join('') + '4 C:\\Windows\\System32\\smss.exe\r\n'
})
const PS_FAILS: SpawnReply = { code: 1, stdout: '' }

function watchRun(
  p: SteamLaunchOracleProfile,
  world: WatchWorld,
  spawns: SpawnReply[]
): WatchRun {
  const registry: SteamLaunchWatchRegistry = new Map()
  const run: WatchRun = {
    deps: undefined as unknown as ManagerDeps,
    world,
    registry,
    flags: { decided: false, settled: false },
    landClaim: null
  }
  for (const reply of spawns) p.scriptSpawn(homeIn(reply, p.home))
  p.scriptRust('steampoll_running_last_app_id', () => world.lastAppId)
  p.scriptRust('steampoll_read_running_app_id', () => world.running)
  p.scriptRust('steampoll_running_hold', () => {
    if (!world.holdPending) return CLAIM_ID
    return new Promise((resolve) => {
      run.landClaim = () => resolve(CLAIM_ID)
    })
  })
  p.scriptRust('steampoll_running_release', null)
  p.scriptRust('steaminstall_read_acf_installdir', () => world.installdir)
  run.deps = {
    requestRustInvoke: p.requestRustInvoke,
    runner: {
      run: (file: string, args: string[], opts?: { timeoutMs?: number }) =>
        p.runHelper([file, ...args], opts?.timeoutMs)
    },
    clock: p.clock,
    paths: { userHome: p.home },
    config: { getSettings: () => ({}) },
    libraryManagers: { steam: { launchWatches: registry } },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps
  return run
}

/** The production wire with the host facts the recorder must not read replaced by the world's. */
function wire(p: SteamLaunchOracleProfile, w: WatchRun) {
  return {
    ...steamLaunchWatchDeps(w.deps),
    platform: p.platform,
    selfPids: SELF_PIDS,
    getSteamLibraries: () =>
      Promise.resolve(homeIn(w.world.libs, p.home) as string[]),
    readExe: (pid: number) => {
      const exe = w.world.exes[String(pid)]
      return exe === undefined ? undefined : homeIn(exe, p.home)
    },
    realpath: (path: string) => path,
    pidAlive: (pid: number) => w.world.alive.includes(pid)
  }
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/** Lets every microtask chain the tick started land (scripted replies are promise-resolved). */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 3; i++) await new Promise((r) => setImmediate(r))
}

const flagsOf = (w: WatchRun) => ({
  decided: w.flags.decided,
  settled: w.flags.settled,
  watching: w.registry.has(APP)
})

type StepFn = (p: SteamLaunchOracleProfile, w: WatchRun) => Promise<GoldenStep>

/** `start`: `startSteamLaunchWatch(deps, appId, opts)`. */
const start =
  (opts: SteamLaunchWatchOptions = {}): StepFn =>
  async (p, w) => {
    const started = startSteamLaunchWatch(wire(p, w), APP, opts)
    if (started.status === 'started') {
      void started.launchingDecided.then(() => {
        w.flags.decided = true
      })
      void started.settled.then(() => {
        w.flags.settled = true
      })
    }
    await settle()
    return recordStep(
      p,
      'start',
      { appId: APP, opts },
      { status: started.status, ...flagsOf(w) }
    )
  }

/** `tick`: applies `set`, then advances the clock by `ms`. */
const tick =
  (ms: number, set?: WorldChange): StepFn =>
  async (p, w) => {
    if (set) {
      const { landClaim, ...facts } = set
      Object.assign(w.world, facts)
      if (landClaim) w.landClaim?.()
      await settle()
    }
    p.advance(ms)
    await settle()
    return recordStep(p, 'tick', set ? { ms, set } : { ms }, flagsOf(w))
  }

/** `n` ticks of `ms` each, the first one applying `set`. */
const ticks = (n: number, ms: number, set?: WorldChange): StepFn[] =>
  Array.from({ length: n }, (_, i) => tick(ms, i === 0 ? set : undefined))

/** `cancel`: `cancelSteamLaunchWatch(registry, appId)`. */
const cancel = (): StepFn => async (p, w) => {
  const answer = cancelSteamLaunchWatch(w.registry, APP)
  await settle()
  return recordStep(p, 'cancel', { appId: APP }, { ...answer, ...flagsOf(w) })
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

interface WatchCaseOpts {
  /** World facts over the platform's defaults. */
  world?: Partial<WatchWorld>
  /** The scripted process-run replies, in order. */
  spawns?: SpawnReply[]
}

const watchCase = (
  id: string,
  o: WatchCaseOpts,
  steps: StepFn[],
  extra: { tag?: GateTag; options?: SteamLaunchOracleOptions } = {}
): OracleCase => ({
  id,
  tag: extra.tag ?? 'none',
  options: extra.options,
  run: async (p) => {
    const win = p.platform === 'win32'
    const world: WatchWorld = {
      libs: [win ? WIN_LIB : `<HOME>/${POSIX_LIB}`],
      installdir: INSTALLDIR,
      lastAppId: 0,
      running: 0,
      alive: [],
      exes: {},
      holdPending: false,
      ...(o.world ?? {})
    }
    const seedWorld = JSON.parse(JSON.stringify(world)) as WatchWorld
    const w = watchRun(p, world, o.spawns ?? [])
    const out: GoldenStep[] = []
    for (const s of steps) out.push(await s(p, w))
    return {
      seed: {
        config: { selfPids: SELF_PIDS },
        bridge: { world: seedWorld, spawns: o.spawns ?? [] }
      },
      steps: out
    }
  }
})

const LINUX: SteamLaunchOracleOptions = { platform: 'linux' }
const WIN: SteamLaunchOracleOptions = { platform: 'win32' }
const APP_NUM = Number(APP)
/** The linux `/proc/<pid>/exe` of the game pid. */
const LINUX_EXES = {
  '23175': `${posixFolder}/${INSTALLDIR}.app/Contents/MacOS/${INSTALLDIR}`
}

const CASES: readonly OracleCase[] = [
  // ── normal: [launching, playing, done] ──
  watchCase(
    'watch--posix-normal-launching-playing-done',
    { spawns: [psList([]), psList([23175]), psList([]), psList([])] },
    [start(), ...ticks(4, 2000)],
    { tag: 'refresh-during-install' }
  ),
  watchCase(
    'watch--linux-normal-launching-playing-done',
    {
      world: { exes: LINUX_EXES },
      spawns: [psList([23175]), psList([]), psList([])]
    },
    [start(), ...ticks(3, 2000)],
    { tag: 'refresh-during-install', options: LINUX }
  ),
  watchCase(
    'watch--win32-normal-launching-playing-done',
    { spawns: [cimList([42]), cimList([])] },
    [
      start(),
      tick(2000),
      tick(2000, { running: APP_NUM, alive: [42] }),
      ...ticks(2, 500),
      tick(500, { alive: [] })
    ],
    { tag: 'refresh-during-install', options: WIN }
  ),
  watchCase(
    'watch--posix-one-empty-scan-between-keeps-playing',
    {
      spawns: [psList([23175]), psList([]), psList([23175]), psList([23175])]
    },
    [start(), ...ticks(4, 2000), cancel()]
  ),

  // ── stop during Launching: [launching, stop done] ──
  watchCase('watch--posix-stop-during-launching', { spawns: [psList([])] }, [
    start(),
    tick(2000),
    cancel(),
    tick(2000)
  ]),
  watchCase(
    'watch--win32-stop-during-launching',
    {},
    [start(), tick(2000), cancel(), tick(2000)],
    { options: WIN }
  ),
  watchCase('watch--cancel-when-not-watching', {}, [cancel()]),

  // ── never detected: [launching, done] ──
  watchCase(
    'watch--posix-never-detected-start-window',
    { spawns: [psList([]), psList([]), psList([])] },
    [start({ startWindowMs: 6000 }), ...ticks(3, 2000)]
  ),
  watchCase(
    'watch--win32-never-detected-start-window',
    {},
    [start({ startWindowMs: 6000 }), ...ticks(3, 2000)],
    { options: WIN }
  ),
  watchCase('watch--posix-no-install-folder', { world: { installdir: null } }, [
    start()
  ]),
  watchCase(
    'watch--win32-no-install-folder',
    { world: { libs: [] } },
    [start()],
    { options: WIN }
  ),
  watchCase('watch--posix-unexpected-error', { world: { libs: [42] } }, [
    start()
  ]),
  watchCase(
    'watch--posix-scan-failures-before-playing-wait-out-the-window',
    { spawns: [PS_FAILS, PS_FAILS, PS_FAILS] },
    [start({ startWindowMs: 6000 }), ...ticks(3, 2000)]
  ),

  // ── already running at Play: no `launching` ──
  watchCase(
    'watch--posix-already-running-at-play',
    { world: { lastAppId: APP_NUM } },
    [start(), tick(2000)]
  ),
  watchCase(
    'watch--win32-already-running-at-play',
    {
      world: { lastAppId: APP_NUM, running: APP_NUM, alive: [42] },
      spawns: [cimList([42]), cimList([])]
    },
    [start(), tick(2000), tick(500, { alive: [] })],
    { options: WIN }
  ),

  // ── the poller hand-back ──
  watchCase(
    'watch--posix-poller-hand-back',
    { spawns: [psList([])] },
    [start(), tick(2000), tick(2000, { lastAppId: APP_NUM })],
    { tag: 'refresh-during-install' }
  ),
  watchCase(
    'watch--win32-poller-hand-back',
    {
      world: { running: APP_NUM },
      spawns: [cimList([]), cimList([]), cimList([]), cimList([]), cimList([])]
    },
    [start(), ...ticks(4, 2000), tick(2000, { lastAppId: APP_NUM })],
    { tag: 'refresh-during-install', options: WIN }
  ),

  // ── win32: the five-empty-scan bail, the successor, the scan-failure cap ──
  watchCase(
    'watch--win32-five-empty-scans-bail',
    {
      world: { running: APP_NUM },
      spawns: [cimList([]), cimList([]), cimList([]), cimList([]), cimList([])]
    },
    [start(), ...ticks(5, 2000)],
    { options: WIN }
  ),
  watchCase(
    'watch--win32-successor-found-by-confirm-scan',
    { spawns: [cimList([42]), cimList([77]), cimList([])] },
    [
      start(),
      tick(2000, { running: APP_NUM, alive: [42] }),
      tick(500, { alive: [77] }),
      tick(500),
      tick(500, { alive: [] })
    ],
    { options: WIN }
  ),
  watchCase(
    'watch--win32-confirm-scan-failures-cap-done',
    {
      spawns: [
        cimList([42]),
        ...Array.from({ length: 10 }, () => ({ code: 1, stdout: '' }))
      ]
    },
    [
      start(),
      tick(2000, { running: APP_NUM, alive: [42] }),
      ...ticks(10, 500, { alive: [] })
    ],
    { options: WIN }
  ),

  // ── the `launchingDecided` wait, bounded by `decideWaitMs` ──
  watchCase(
    'watch--win32-decide-wait-bounded-claim-never-lands',
    { world: { holdPending: true } },
    [start(), tick(1000), cancel()],
    { options: WIN }
  ),
  watchCase(
    'watch--win32-claim-lands-after-decide-wait',
    { world: { holdPending: true } },
    [start(), tick(1000), tick(500, { landClaim: true }), cancel()],
    { options: WIN }
  ),

  // ── a second Play while watching ──
  watchCase(
    'watch--posix-relaunch-while-playing-reasserts',
    { spawns: [psList([23175]), psList([23175]), psList([23175])] },
    [start(), tick(2000), start(), tick(2000), tick(2000), cancel()]
  )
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
    syncManifest(FAMILY, CASE_IDS, WATCH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, WATCH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, WATCH_FLOOR)
  })
})
