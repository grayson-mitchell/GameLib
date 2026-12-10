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
 * placeholder. The launch's own reactions to these callbacks are `launch_flow` (96-22).
 *
 * 96-25 adds the launch deadline and Stop (`DEADLINE_CASES`, `createDeadlineRig` in `sessionRig.ts`): the real
 * `armBridgeLaunchDeadline` and `bindDeadlineToMonitor`, the TS callback map and the `engineDeadlineFired` listener
 * `registerEngineDeadlineFired` installs (a case delivers Rust's frame to it), the cancel reasons, the fired deadline's
 * effects (`onBridgeLaunchDeadline`) and the real `stopBridgeSession`, over the session rig's real monitors. A step
 * records the ordered `effects` (every Rust call, frame, toast, monitor stop and record clear, in the order they happened),
 * the deadline handles' states, the launch record, the engine selection and the monitor's phase. The kill, the helper stop
 * and the dialog are scripted engine calls, a scripted reply and a recorded frame and toast: nothing real runs (T-96-60).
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
  seedFiles,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { seedLaunchBottle } from 'backend/testUtils/steamBridgeOracle/launchRig'
import {
  DEADLINE_SELECTION,
  SESSION_APP,
  SESSION_EXE,
  SESSION_INSTALLDIR,
  SESSION_TICK_MS,
  SIBLING_APP,
  createDeadlineRig,
  createSessionRig,
  type ListingEntry,
  type SessionStartOptions
} from 'backend/testUtils/steamBridgeOracle/sessionRig'
import { bridgeDeadlines } from 'backend/enginewine/deadline'
import type { BridgeDeadlineCancelReason } from 'backend/enginewine/deadline'
import { engineSelectionView } from 'backend/enginewine/selectionView'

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
 * floor; 96-25 added the deadline and Stop cases to the family and raised it to the final count.
 */
const SESSION_MONITOR_FLOOR = 45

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
  },
  // ---- the arms of the poll loop ----
  {
    id: ID('no-match-stays-starting'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(UNRELATED),
        ps(UNRELATED, serverLine(3000)),
        ps(UNRELATED, hostLine(5001, { appId: SIBLING_APP }))
      ),
      { op: 'phase' }
    ]
  },
  {
    // An empty listing is a poll that found nothing, not a failure: no terminal call, the monitor stays `starting`.
    id: ID('empty-listing-stays-starting'),
    tag: 'none',
    steps: [start(), tick(ps(), ps()), { op: 'phase' }]
  },
  {
    // A listing that fails to read is a warning and a retry, and a good poll after it resets the count.
    id: ID('listing-read-fails'),
    tag: 'none',
    steps: [
      start(),
      tick(psFails('spawn EPERM')),
      tick(psFails('spawn EPERM')),
      tick(ps(UNRELATED, hostLine(4242)))
    ]
  },
  {
    // `ps` cannot spawn under a sandbox: `pgrep -lf .` stands in and prints the same lines.
    id: ID('ps-falls-back-to-pgrep'),
    tag: 'none',
    steps: [
      start(),
      tick(psFails('spawn EPERM', [UNRELATED, hostLine(4242)])),
      tick(psFails('spawn EPERM', [UNRELATED]))
    ]
  },
  {
    // The 20th consecutive failed poll gives up: the `done` frame, `onUnavailable`, then `onStopped('ps-unavailable')`.
    id: ID('ps-unavailable-after-20-failures'),
    tag: 'none',
    steps: [
      start(),
      tick(...Array.from({ length: 19 }, () => psFails('spawn EPERM'))),
      { op: 'phase' },
      tick(psFails('spawn EPERM')),
      { op: 'tick' }
    ]
  },
  // ---- the launcher's exit ----
  {
    id: ID('launcher-exits-before-match-stops'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(UNRELATED)),
      { op: 'launcherExited', listing: ps(UNRELATED) },
      { op: 'tick' }
    ]
  },
  {
    // The launcher's own check finds the game already up: that is the first match, not a stop.
    id: ID('launcher-exits-and-finds-the-game-matches'),
    tag: 'none',
    steps: [
      start(),
      { op: 'launcherExited', listing: ps(UNRELATED, hostLine(4242)) },
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED))
    ]
  },
  {
    // A failed listing at the launcher's exit counts as "no match".
    id: ID('launcher-exit-with-a-failed-listing-counts-as-no-match'),
    tag: 'none',
    steps: [
      start(),
      { op: 'launcherExited', listing: psFails('spawn EPERM') },
      { op: 'tick' }
    ]
  },
  {
    // Once a game process has matched, the launcher's exit is a no-op: no poll of its own, the monitor keeps running.
    id: ID('launcher-exits-after-match-keeps-running'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(UNRELATED, hostLine(4242))),
      { op: 'launcherExited' },
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED))
    ]
  },
  // ---- the matched set ----
  {
    id: ID('two-processes-one-exits-still-running'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(UNRELATED, hostLine(4242), hostLine(4243, { exe: 'Helper.exe' }))
      ),
      tick(ps(UNRELATED, hostLine(4243, { exe: 'Helper.exe' }))),
      tick(ps(UNRELATED, hostLine(4243, { exe: 'Helper.exe' })))
    ]
  },
  {
    id: ID('all-exit-stops-once'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(UNRELATED, hostLine(4242), hostLine(4243, { exe: 'Helper.exe' }))
      ),
      tick(ps(UNRELATED)),
      { op: 'tick' },
      { op: 'tick' }
    ]
  },
  {
    // The adjacency edge: a prefix-sharing bottle id, a prefix-sharing install folder and the bottle's own system
    // processes never match; only the game's own exe does.
    id: ID('sibling-bottle-process-never-matches'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(
          UNRELATED,
          hostLine(5001, { appId: SIBLING_APP }),
          hostLine(5002, { installdir: `${SESSION_INSTALLDIR} Remaster` }),
          winLine(5003, { installdir: `${SESSION_INSTALLDIR} Remaster` }),
          `  5004 ${BOTTLES}/GameLibSteamBridge-${SESSION_APP}/drive_c/windows/system32/services.exe`
        )
      ),
      { op: 'phase' },
      tick(
        ps(UNRELATED, hostLine(5001, { appId: SIBLING_APP }), hostLine(5005))
      )
    ]
  },
  {
    id: ID('raise-on-first-match-only'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(hostLine(4242))),
      tick(ps(hostLine(4242), hostLine(4243, { exe: 'Other.exe' }))),
      tick(ps(hostLine(4243, { exe: 'Other.exe' })))
    ]
  },
  {
    // CrossOver's wrapper prints `C:\` paths, and the match is case-insensitive.
    id: ID('windows-path-form-matches-case-insensitively'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(
          UNRELATED,
          `  4242 c:\\PROGRAM FILES (X86)\\STEAM\\STEAMAPPS\\COMMON\\${SESSION_INSTALLDIR.toUpperCase()}\\LAUNCHFIXTURE.EXE -windowed`
        )
      ),
      tick(ps(UNRELATED))
    ]
  },
  {
    // Steam's own client binaries never count as the game, even when a listing shows them under the install path.
    id: ID('steam-client-binary-never-matches'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(
          winLine(5001, { exe: 'steam.exe' }),
          winLine(5002, { exe: 'steamwebhelper.exe' }),
          winLine(5003, { exe: 'GameOverlayUI.exe' }),
          winLine(5004, { exe: 'SteamSetup.exe' })
        )
      ),
      tick(ps(winLine(5001, { exe: 'steam.exe' }), winLine(4242)))
    ]
  },
  // ---- supersede, stop, probe ----
  {
    // A second `start` for the same app cancels the first silently: no `onStopped`, no `done` frame, and the first loop
    // never speaks again.
    id: ID('superseded-no-onstopped'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(UNRELATED, hostLine(4242))),
      start(),
      tick(ps(UNRELATED)),
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED))
    ]
  },
  {
    id: ID('stopped-by-stop-no-onstopped'),
    tag: 'stop-mid-session',
    steps: [
      start(),
      tick(ps(UNRELATED, hostLine(4242))),
      { op: 'stop' },
      { op: 'tick' }
    ]
  },
  {
    // `stopAll` cancels every monitor silently: no `done` frame and no `onStopped`.
    id: ID('stop-all-silent'),
    tag: 'stop-mid-session',
    steps: [
      start(),
      tick(ps(UNRELATED, hostLine(4242))),
      start({ appId: SIBLING_APP }),
      { op: 'stopAll' },
      { op: 'phase', appId: SIBLING_APP },
      { op: 'tick' }
    ]
  },
  {
    id: ID('phase-probe-starting-and-running'),
    tag: 'none',
    steps: [
      { op: 'phase' },
      start(),
      { op: 'phase' },
      tick(ps(UNRELATED)),
      { op: 'phase' },
      tick(ps(UNRELATED, hostLine(4242))),
      { op: 'phase' },
      { op: 'stop' },
      { op: 'phase' },
      { op: 'phase', appId: '999999' }
    ]
  },
  // ---- what the monitor does not start, and what it does not give up ----
  {
    id: ID('install-outside-bottle-starts-nothing'),
    tag: 'none',
    steps: [
      start({ installPath: '<HOME>/Elsewhere/Game' }),
      { op: 'tick' },
      { op: 'phase' }
    ]
  },
  {
    id: ID('non-macos-starts-nothing'),
    tag: 'none',
    platform: 'linux',
    steps: [start(), { op: 'tick' }, { op: 'phase' }]
  },
  {
    // A session of a minute or more marks the game "Runs for me" (U-2) on its way out.
    id: ID('long-session-records-runs-for-me'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(UNRELATED, hostLine(4242))),
      { op: 'tick', listings: [ps(UNRELATED, hostLine(4242))], ms: 60000 },
      tick(ps(UNRELATED))
    ]
  },
  {
    // LD-4: no deadline on the first match. After ten minutes with no match the cadence backs off to ten seconds, and a
    // game that starts after that is still matched.
    id: ID('no-match-backs-off-after-ten-minutes'),
    tag: 'none',
    steps: [
      start(),
      { op: 'tick', listings: [ps(UNRELATED)], ms: 600001 },
      { op: 'tick' },
      {
        op: 'tick',
        listings: [ps(UNRELATED, hostLine(4242))],
        ms: 10000 - SESSION_TICK_MS
      }
    ]
  },
  // ---- the headless watch ----
  {
    // The server's pid is learned on the tick of the first match; four consecutive ticks without it, with the game still
    // matched on each, call `onServerGone` once. The game exiting afterwards is the normal stop.
    id: ID('server-gone-confirmed-after-4-ticks'),
    tag: 'none',
    steps: [
      start({ serverWatch: { answers: ['3000'] } }),
      tick(
        ps(UNRELATED, serverLine(3000), hostLine(4242)),
        ps(UNRELATED, serverLine(3000), hostLine(4242))
      ),
      tick(...Array.from({ length: 4 }, () => ps(UNRELATED, hostLine(4242)))),
      tick(ps(UNRELATED, hostLine(4242)), ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED))
    ]
  },
  {
    // The count is of consecutive ticks: a server that comes back resets it, so blips of three never add up.
    id: ID('server-blip-under-4-ticks-ignored'),
    tag: 'none',
    steps: [
      start({ serverWatch: { answers: ['3000'] } }),
      tick(ps(UNRELATED, serverLine(3000), hostLine(4242))),
      tick(...Array.from({ length: 3 }, () => ps(UNRELATED, hostLine(4242)))),
      tick(ps(UNRELATED, serverLine(3000), hostLine(4242))),
      tick(...Array.from({ length: 3 }, () => ps(UNRELATED, hostLine(4242)))),
      tick(ps(UNRELATED, serverLine(3000), hostLine(4242))),
      tick(ps(UNRELATED))
    ]
  },
  {
    // One lookup names the server and the monitor never asks again (the second answer is never consumed).
    id: ID('server-pid-learned-once'),
    tag: 'none',
    steps: [
      start({ serverWatch: { answers: ['3000', '9999'] } }),
      tick(
        ...Array.from({ length: 6 }, () =>
          ps(UNRELATED, serverLine(3000), hostLine(4242))
        )
      ),
      tick(ps(UNRELATED))
    ]
  },
  {
    // A lookup that names no server is asked again every third tick (ticks 1, 4 and 7 here); a server that is learned
    // late is then watched like any other.
    id: ID('server-lookup-retried-every-three-ticks'),
    tag: 'none',
    steps: [
      start({ serverWatch: { answers: [undefined, undefined, '3000'] } }),
      tick(
        ...Array.from({ length: 8 }, () =>
          ps(UNRELATED, serverLine(3000), hostLine(4242))
        )
      ),
      tick(...Array.from({ length: 4 }, () => ps(UNRELATED, hostLine(4242))))
    ]
  },
  {
    // Twelve answers that name no server end the watch for the session, with one log line; nothing is ever declared gone.
    id: ID('server-lookup-gives-up-after-12-answers'),
    tag: 'none',
    steps: [
      start({
        serverWatch: { answers: Array.from({ length: 12 }, () => undefined) }
      }),
      tick(...Array.from({ length: 37 }, () => ps(hostLine(4242)))),
      tick(...Array.from({ length: 5 }, () => ps(hostLine(4242))))
    ]
  },
  {
    // A lookup that rejects is a warning and a retry, never a dead server.
    id: ID('server-lookup-rejects-is-warned-and-retried'),
    tag: 'none',
    steps: [
      start({
        serverWatch: { answers: [{ rejects: 'observe failed' }, '3000'] }
      }),
      tick(
        ...Array.from({ length: 4 }, () =>
          ps(UNRELATED, serverLine(3000), hostLine(4242))
        )
      ),
      tick(...Array.from({ length: 4 }, () => ps(UNRELATED, hostLine(4242))))
    ]
  },
  {
    // A throwing `onServerGone` is logged and the poll loop runs on: the game's exit is still seen.
    id: ID('server-gone-callback-throws-and-the-loop-runs-on'),
    tag: 'none',
    steps: [
      start({ serverWatch: { answers: ['3000'], throwsOnGone: true } }),
      tick(ps(UNRELATED, serverLine(3000), hostLine(4242))),
      tick(...Array.from({ length: 4 }, () => ps(UNRELATED, hostLine(4242)))),
      tick(ps(UNRELATED, hostLine(4242))),
      tick(ps(UNRELATED))
    ]
  }
]

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// The launch deadline and Stop (96-25)
// ---------------------------------------------------------------------------------------------

type DeadlineOp =
  | 'holdRecord'
  | 'select'
  | 'arm'
  | 'cancel'
  | 'bind'
  | 'startMonitor'
  | 'tick'
  | 'launcherExited'
  | 'fire'
  | 'stop'

interface DeadlineStepDef {
  op: DeadlineOp
  /** `holdRecord`: the bottle the launch record names (default the app's own per-game bottle). */
  bottle?: string
  /** `select`: register the CrossOver selection (`true`) or clear it. */
  selection?: boolean
  /** `cancel`: the reason, and which arm's handle (default the newest). */
  reason?: BridgeDeadlineCancelReason
  which?: number
  /** `bind`: whether a monitor started. */
  monitor?: boolean
  /** `tick`: one scripted poll per entry. */
  listings?: ListingEntry[]
  /** `launcherExited`: the one poll the exit's own check makes. */
  listing?: ListingEntry
  /** `fire`: the key Rust's frame names (default the app). */
  key?: string
}

interface DeadlineCase {
  /** Tells the case from a {@link SessionCase}: it runs over `createDeadlineRig`. */
  deadline: true
  id: string
  tag: GateTag
  steps: DeadlineStepDef[]
  /** The per-game bottle is on disk (a Stop needs one to kill). */
  bottleOnDisk?: boolean
  /** The engine's `wineserver -k` rejects. */
  killFails?: boolean
}

const hold = (bottle?: string): DeadlineStepDef => ({
  op: 'holdRecord',
  ...(bottle ? { bottle } : {})
})
const select = (selection: boolean): DeadlineStepDef => ({
  op: 'select',
  selection
})
const arm = (): DeadlineStepDef => ({ op: 'arm' })
const monitor = (): DeadlineStepDef => ({ op: 'startMonitor' })
const fire = (key?: string): DeadlineStepDef => ({
  op: 'fire',
  ...(key ? { key } : {})
})
const stop = (): DeadlineStepDef => ({ op: 'stop' })
const cancel = (
  reason: BridgeDeadlineCancelReason,
  which?: number
): DeadlineStepDef => ({
  op: 'cancel',
  reason,
  ...(which !== undefined ? { which } : {})
})
const dtick = (...listings: ListingEntry[]): DeadlineStepDef => ({
  op: 'tick',
  listings
})

const DEADLINE_CASES: DeadlineCase[] = [
  // ---- the tracer: the deadline fires with no game process seen, and its effects run in order ----
  {
    deadline: true,
    id: ID('deadline-fires-and-stops-the-session'),
    tag: 'deadline-fired',
    steps: [
      hold(),
      select(true),
      arm(),
      monitor(),
      dtick(ps(UNRELATED)),
      fire()
    ]
  },
  // ---- the cancel reasons: a cancelled deadline never fires ----
  {
    // The monitor's first sighting of the game cancels the deadline (`first-match`); Rust's frame that arrives anyway
    // finds nothing armed and runs nothing.
    deadline: true,
    id: ID('deadline-cancelled-by-first-match'),
    tag: 'none',
    steps: [
      hold(),
      select(true),
      arm(),
      monitor(),
      dtick(ps(UNRELATED, hostLine(4242))),
      fire()
    ]
  },
  {
    // The launcher's exit stands the deadline down once: a second cancel reaches no one, and the late frame does nothing.
    deadline: true,
    id: ID('deadline-cancelled-launcher-exited'),
    tag: 'none',
    steps: [
      hold(),
      select(true),
      arm(),
      monitor(),
      cancel('launcher-exited'),
      cancel('first-match'),
      { op: 'launcherExited', listing: ps(UNRELATED) },
      fire()
    ]
  },
  {
    deadline: true,
    id: ID('deadline-cancelled-launch-error'),
    tag: 'none',
    steps: [hold(), select(true), arm(), cancel('launch-error'), fire()]
  },
  {
    // The second arm replaces the first handle here with no cancel sent (Rust supersedes its own at the arm); only the
    // newest deadline's callback runs, once.
    deadline: true,
    id: ID('deadline-superseded-by-a-new-arm'),
    tag: 'none',
    steps: [hold(), select(true), arm(), arm(), fire(), fire()]
  },
  {
    // No monitor started: an armed deadline would kill a running game nothing watches, so it is stood down at once.
    deadline: true,
    id: ID('deadline-monitor-unavailable-stands-down'),
    tag: 'none',
    steps: [hold(), select(true), arm(), { op: 'bind', monitor: false }, fire()]
  },
  // ---- the fired deadline's edges ----
  {
    // 59 UAT G5: the monitor's `onStopped` clears the record and the selection before the deadline fires; the fired
    // deadline still names the engine seen at arm time, and finishes the stop.
    deadline: true,
    id: ID('deadline-fires-after-onstopped-uses-the-armed-selection'),
    tag: 'deadline-fired',
    steps: [
      hold(),
      select(true),
      arm(),
      monitor(),
      { op: 'launcherExited', listing: ps(UNRELATED) },
      fire()
    ]
  },
  {
    // A frame for a key nothing armed is ignored: the armed deadline of the app stays armed.
    deadline: true,
    id: ID('deadline-fired-unknown-key-ignored'),
    tag: 'none',
    steps: [hold(), select(true), arm(), fire('999999')]
  },
  {
    // The bottle's `wineserver -k` cannot be spawned: the fired deadline logs nothing more and goes on to the helper stop,
    // the record, the selection, `done` and the dialog.
    deadline: true,
    id: ID('deadline-kill-fails-effects-go-on'),
    tag: 'deadline-fired',
    killFails: true,
    steps: [hold(), select(true), arm(), monitor(), fire()]
  },
  // ---- Stop ----
  {
    // A bridge-launched game in its own per-game bottle: the bottle stop, the helper stop and the monitor stop.
    deadline: true,
    id: ID('stop-bridge-session-own-bottle'),
    tag: 'stop-mid-session',
    bottleOnDisk: true,
    steps: [hold(), monitor(), dtick(ps(UNRELATED, hostLine(4242))), stop()]
  },
  {
    // A record that names a bottle that is not the app's own per-game bottle: no bottle-wide kill (it could end other
    // games); the helper and the monitor are still stopped.
    deadline: true,
    id: ID('stop-bridge-session-foreign-bottle-refused'),
    tag: 'stop-mid-session',
    bottleOnDisk: true,
    steps: [
      hold('SharedBridgeBottle'),
      monitor(),
      dtick(ps(UNRELATED, hostLine(4242))),
      stop()
    ]
  },
  {
    // No record, a monitor still `starting`: it is ended (the terminal `done`), the game process is not killed.
    deadline: true,
    id: ID('stop-ends-a-pending-starting-monitor'),
    tag: 'stop-mid-session',
    steps: [monitor(), dtick(ps(UNRELATED)), stop()]
  },
  {
    deadline: true,
    id: ID('stop-with-nothing-running-answers-false'),
    tag: 'none',
    steps: [stop()]
  },
  {
    // The bottle's `wineserver -k` cannot be spawned: the stop goes on to the helper and the monitor and still answers true.
    deadline: true,
    id: ID('stop-bottle-stop-fails-still-stops-helper-and-monitor'),
    tag: 'stop-mid-session',
    bottleOnDisk: true,
    killFails: true,
    steps: [hold(), monitor(), dtick(ps(UNRELATED, hostLine(4242))), stop()]
  }
]

const ALL_CASES: Array<SessionCase | DeadlineCase> = [
  ...CASES,
  ...DEADLINE_CASES
]
const isDeadlineCase = (c: SessionCase | DeadlineCase): c is DeadlineCase =>
  'deadline' in c
const CASE_IDS = ALL_CASES.map((c) => c.id)

/**
 * The recording is platform-stable: `recordPlaySession` reads `process.platform`, so pin it, and clear the shell
 * overrides a developer may carry. Returns what undoes it.
 */
function pinHost(): () => void {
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
  return () => {
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined)
      delete process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK
    else process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

async function runDeadlineCase(
  p: SteamBridgeOracleProfile,
  def: DeadlineCase
): Promise<{ seed: Record<string, string>; steps: GoldenStep[] }> {
  const unpin = pinHost()
  const session = createSessionRig(p)
  const rig = createDeadlineRig(p, session, { killFails: def.killFails })
  try {
    const seed = def.bottleOnDisk
      ? seedLaunchBottle(p, rig.appId).seed
      : ({} as Record<string, string>)
    seedFiles(p, {})
    const logs = captureHelperLogs()
    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      let input: Record<string, unknown> = {}
      let extra: Record<string, unknown> = {}
      switch (stepDef.op) {
        case 'holdRecord':
          extra = rig.holdRecord(stepDef.bottle)
          input = { bottle: extra.bottle }
          break
        case 'select':
          input = { selection: stepDef.selection === true }
          rig.select(stepDef.selection ? DEADLINE_SELECTION : null)
          break
        case 'arm':
          await rig.arm()
          break
        case 'cancel':
          input = { reason: stepDef.reason, which: stepDef.which ?? null }
          rig.cancel(
            stepDef.reason as BridgeDeadlineCancelReason,
            stepDef.which
          )
          break
        case 'bind':
          input = { monitorStarted: stepDef.monitor === true }
          rig.bind(stepDef.monitor === true)
          break
        case 'startMonitor': {
          const started = rig.startMonitor()
          input = started.input
          extra = { started: started.started }
          break
        }
        case 'tick':
          input = { listings: stepDef.listings ?? [], ms: SESSION_TICK_MS }
          for (const entry of stepDef.listings ?? []) {
            session.listing.push(entry)
            await session.tick(SESSION_TICK_MS)
          }
          break
        case 'launcherExited':
          input = { listing: stepDef.listing ?? null }
          if (stepDef.listing) session.listing.push(stepDef.listing)
          extra = await session.launcherExited()
          break
        case 'fire':
          input = { key: stepDef.key ?? rig.appId, reason: 'no-game-process' }
          extra = await rig.fire(stepDef.key)
          break
        case 'stop':
          extra = { answer: await rig.stop() }
          break
      }
      await session.flush()
      if (session.listing.pending() > 0) {
        throw new Error(
          `${def.id}: ${session.listing.pending()} scripted listing(s) were never polled after ${stepDef.op}`
        )
      }
      steps.push(
        recordStep(p, stepDef.op, input, {
          ...extra,
          ...rig.state(),
          effects: rig.takeEffects(),
          translations: rig.takeTranslations(),
          callbacks: session.recorder.take(),
          listing: session.listing.take(),
          logs: logs.take()
        })
      )
    }
    return { seed, steps }
  } finally {
    session.monitors.stopAllBottleProcessMonitors()
    rig.dispose()
    engineSelectionView.reset()
    bridgeDeadlines.reset()
    unpin()
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: SessionCase
): Promise<GoldenStep[]> {
  const unpin = pinHost()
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
        const appId = stepDef.appId ?? SESSION_APP
        apps.add(appId)
        input = { appId }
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
    unpin()
  }
}

describe('steam bridge oracle: session_monitor', () => {
  it.each(ALL_CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(
      async (p) => {
        const { seed, steps } = isDeadlineCase(def)
          ? await runDeadlineCase(p, def)
          : { seed: {}, steps: await runCase(p, def) }
        const recorded = JSON.stringify(steps)
        // The raise and the logs carry the profile root as `<HOME>` and nothing of the machine that recorded them.
        expect(recorded).not.toContain(p.home)
        expect(recorded).not.toContain('/Users/')
        writeOrCompareGolden(
          FAMILY,
          def.id,
          goldenCase(p, {
            family: FAMILY,
            case: def.id,
            tag: def.tag,
            seed: { files: seed },
            steps
          }),
          MODE
        )
      },
      { platform: isDeadlineCase(def) ? undefined : def.platform }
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
