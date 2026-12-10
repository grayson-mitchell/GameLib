/**
 * The bridged session's process monitor oracle (Phase 96-23): the `session_monitor` golden family the 96.2 Rust monitor
 * is held to (record before port, 95.3 Pitfall 1). It drives the real `createBottleProcessMonitors` with
 * `kind: 'bridge'` (the bottled-Steam kind is 96.3's, D-04, and is not recorded here) over the profile's fake clock and a
 * scripted `ps` listing (`sessionRig.ts`).
 *
 * Nothing real runs (T-96-55): the listing is a queue of scripted polls, an unscripted poll rejects by name, the window
 * raiser is a recorder, and the bottle is a set of paths inside the profile's fake HOME. A step is one of `start`,
 * `tick` (one poll per scripted listing, the clock moving a cadence each), `launcherExited`, `stop`, `stopAll` and
 * `phase` (a probe). Each step records its input, the phase and kind of every monitor the case started, the ordered
 * timeline of what the monitor did (its callbacks, status frames, window raises and the two headless-watch members, each
 * with the virtual time and the session it belongs to), the `ps` / `pgrep` spawns it made and every `backend/logger`
 * line it wrote. The first match has no deadline of its own (LD-4): a no-match case that runs past ten minutes still
 * matches afterwards.
 *
 * A listing line spells `<HOME>` for the profile root, so a case table is profile-independent and the goldens carry the
 * placeholder. The launch's own reactions to these callbacks are `launch_flow` (96-22); the deadline's effects and Stop
 * are 96-25's.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import { captureHelperLogs } from 'backend/testUtils/steamBridgeOracle/helperRig'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  SESSION_APP,
  SESSION_EXE,
  SESSION_INSTALLDIR,
  SESSION_TICK_MS,
  createSessionRig,
  type ListingEntry,
  type SessionStartOptions
} from 'backend/testUtils/steamBridgeOracle/sessionRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'session_monitor'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor; 96-25 adds the deadline and Stop cases to the family and raises it.
 */
const SESSION_MONITOR_FLOOR = 1

type Op = 'start' | 'tick' | 'launcherExited' | 'stop' | 'stopAll' | 'phase'

interface StepDef {
  op: Op
  /** `start`: the monitor's arguments (default: the session app, bridge kind, no watch). */
  start?: SessionStartOptions
  /** `tick`: one scripted poll per entry, the clock moving `ms` before each. Omitted: one clock move, no poll queued. */
  listings?: ListingEntry[]
  /** `tick`: the clock move before each poll (default one cadence). */
  ms?: number
  /** `launcherExited`: the one poll the exit's own check makes (omit when it must not poll). */
  listing?: ListingEntry
  /** `stop`, `phase`: the app (default the session app). */
  appId?: string
}

interface SessionCase {
  id: string
  tag: GateTag
  steps: StepDef[]
  /** The host the case runs as (default macOS). */
  platform?: 'darwin' | 'linux'
}

const ID = (name: string): string => `session_monitor--${name}`

// ---- the `ps` lines a case scripts ----

const BOTTLES = '<HOME>/Library/Application Support/CrossOver/Bottles'
const COMMON = 'drive_c/Program Files (x86)/Steam/steamapps/common'

/** An unrelated process of the host. */
const UNRELATED = '   100 /Applications/Safari.app/Contents/MacOS/Safari'

/** The game's exe as a plain Wine engine prints it: the host path inside the app's own per-game bottle. */
const hostLine = (
  pid: number,
  options: { appId?: string; installdir?: string; exe?: string } = {}
): string =>
  `  ${pid} ${BOTTLES}/GameLibSteamBridge-${options.appId ?? SESSION_APP}/${COMMON}/${
    options.installdir ?? SESSION_INSTALLDIR
  }/${options.exe ?? SESSION_EXE}`

/** The game's exe as CrossOver's wrapper prints it: a `C:\` path. */
const winLine = (
  pid: number,
  options: { installdir?: string; exe?: string; drive?: string } = {}
): string =>
  `  ${pid} ${options.drive ?? 'C'}:\\Program Files (x86)\\Steam\\steamapps\\common\\${
    options.installdir ?? SESSION_INSTALLDIR
  }\\${options.exe ?? SESSION_EXE}`

/** The bottle's wineserver as `ps` prints it. */
const serverLine = (pid: number): string =>
  `  ${pid} /Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver`

const ps = (...lines: string[]): ListingEntry => ({ ps: lines })
const psFails = (message = 'spawn failed', pgrep?: string[]): ListingEntry => ({
  psFails: message,
  ...(pgrep ? { pgrep } : {})
})

const start = (options: SessionStartOptions = {}): StepDef => ({
  op: 'start',
  start: options
})
const tick = (...listings: ListingEntry[]): StepDef => ({
  op: 'tick',
  listings
})

const CASES: SessionCase[] = [
  // ---- the tracer: one bridged session from start to the game's exit ----
  {
    id: ID('bridge-start-match-exit'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(UNRELATED)),
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED)),
      // The monitor is done: nothing polls any more (an unscripted poll would reject by name).
      { op: 'tick' }
    ]
  }
]

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(
  p: SteamBridgeOracleProfile,
  def: SessionCase
): Promise<GoldenStep[]> {
  // The recording is platform-stable: `recordPlaySession` reads `process.platform`, so pin it, and clear the shell
  // overrides a developer may carry.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK
  delete process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK
  const savedRoot = process.env.GAMELIB_STEAM_ROOT_DEFAULT
  delete process.env.GAMELIB_STEAM_ROOT_DEFAULT

  const rig = createSessionRig(p)
  try {
    const logs = captureHelperLogs()
    const apps = new Set<string>([SESSION_APP])
    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      let input: Record<string, unknown> = {}
      let extra: Record<string, unknown> = {}
      if (stepDef.op === 'start') {
        const started = rig.start(stepDef.start ?? {})
        apps.add(String(started.input.appId))
        input = started.input
        extra = { started: started.started }
      } else if (stepDef.op === 'tick') {
        const ms = stepDef.ms ?? SESSION_TICK_MS
        input = { listings: stepDef.listings ?? [], ms }
        if (stepDef.listings === undefined) {
          await rig.tick(ms)
        } else {
          for (const entry of stepDef.listings) {
            rig.listing.push(entry)
            await rig.tick(ms)
          }
        }
      } else if (stepDef.op === 'launcherExited') {
        input = { listing: stepDef.listing ?? null }
        if (stepDef.listing) rig.listing.push(stepDef.listing)
        extra = await rig.launcherExited()
      } else if (stepDef.op === 'stop') {
        const appId = stepDef.appId ?? SESSION_APP
        input = { appId }
        rig.monitors.stopBottleProcessMonitor(appId)
        await rig.flush()
      } else if (stepDef.op === 'stopAll') {
        rig.monitors.stopAllBottleProcessMonitors()
        await rig.flush()
      } else {
        input = { appId: stepDef.appId ?? SESSION_APP }
      }
      if (rig.listing.pending() > 0) {
        throw new Error(
          `${def.id}: ${rig.listing.pending()} scripted listing(s) were never polled after ${stepDef.op}`
        )
      }
      const monitors = Object.fromEntries(
        [...apps].sort().map((appId) => [
          appId,
          {
            phase: rig.monitors.getBottleProcessMonitorPhase(appId),
            kind: rig.monitors.getActiveMonitorKind(appId) ?? null
          }
        ])
      )
      steps.push(
        recordStep(p, stepDef.op, input, {
          ...extra,
          monitors,
          callbacks: rig.recorder.take(),
          listing: rig.listing.take(),
          logs: logs.take()
        })
      )
    }
    return steps
  } finally {
    rig.monitors.stopAllBottleProcessMonitors()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined)
      delete process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK
    else process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: session_monitor', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(
      async (p) => {
        const steps = await runCase(p, def)
        const recorded = JSON.stringify(steps)
        // The raise and the logs carry the profile root as `<HOME>` and nothing of the machine that recorded them.
        expect(recorded).not.toContain(p.home)
        writeOrCompareGolden(
          FAMILY,
          def.id,
          goldenCase(p, { family: FAMILY, case: def.id, tag: def.tag, steps }),
          MODE
        )
      },
      { platform: def.platform }
    )
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, SESSION_MONITOR_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, SESSION_MONITOR_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SESSION_MONITOR_FLOOR)
  })
})
