/**
 * The session rig for the bridged session monitor oracle (Phase 96-23): what the real `createBottleProcessMonitors`
 * runs over, built from the profile's fake HOME and its fake clock.
 *
 * No real `ps`, no real window, no wine, no Steam (T-96-55). The process listing is scripted: `scriptedListing` answers
 * the `ps -axo pid=,command=` call (and the `pgrep -lf .` fallback `processListing` reaches for) from a queue of
 * entries, one entry per poll, and an unscripted poll rejects by name, so a poll the monitor makes that a case did not
 * script is loud. The window raiser is a recorder: it never raises a window. The poll sleeps run on the profile's fake
 * clock, so a tick is `profile.advance(<cadence>)` and a flush of the promise chain that follows it, never a real wait.
 * Date moves with the clock (the harness pins it), which is what the monitor's session length reads.
 *
 * `recordMonitorCallbacks` is the one ordered timeline of everything the monitor did: the three callbacks it was handed
 * (`onFirstMatch`, `onStopped` with its reason, `onUnavailable`), the status frames it pushed (`launching`, `playing`,
 * `done`), the window raise and, for the headless watch, the two `serverWatch` members. Each entry carries the virtual
 * time and the session (the Nth `start` of the case) it belongs to, so a supersede shows which loop spoke.
 *
 * Listing lines may spell `<HOME>` for the profile root; it is replaced when the line is answered, so a case table is
 * profile-independent and the goldens carry `<HOME>` (T-95-05).
 */
import { join } from 'path'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import { bottlesRootOf, bridgeBottleNameOf } from './bottleRig'
import type { SteamBridgeOracleProfile } from './harness'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import {
  createBottleProcessMonitors,
  type BottleMonitorStopReason,
  type BottleProcessMonitors,
  type SessionServerWatch
} from 'backend/storeManagers/steam/bottleProcessMonitor'

/** The app the session cases run for: a synthetic numeric id, the per-game bottle is `GameLibSteamBridge-<it>`. */
export const SESSION_APP = '206060'

/** An app whose id shares its prefix with `SESSION_APP`: its bottle name begins with the session bottle's name. */
export const SIBLING_APP = '2060601'

/** The game's folder under `steamapps/common`, and its exe. */
export const SESSION_INSTALLDIR = 'Launch Fixture Game'
export const SESSION_EXE = 'LaunchFixture.exe'

/**
 * The monitor's default poll cadence (its own `DEFAULT_POLL_INTERVAL_MS`, not exported). A case never passes a cadence,
 * so a change of the default changes the goldens, which is the point.
 */
export const SESSION_TICK_MS = 1500

/** Where a session's bottle and install folder are: paths inside the fake HOME, nothing is written. */
export interface SessionBottle {
  bottleDir: string
  installPath: string
}

/** The per-game bottle of `appId` and the install folder of `installdir` inside it. */
export function sessionBottle(
  profile: SteamBridgeOracleProfile,
  appId: string = SESSION_APP,
  installdir: string = SESSION_INSTALLDIR
): SessionBottle {
  const bottleDir = join(bottlesRootOf(profile.home), bridgeBottleNameOf(appId))
  return {
    bottleDir,
    installPath: join(
      bottleDir,
      'drive_c',
      'Program Files (x86)',
      'Steam',
      'steamapps',
      'common',
      installdir
    )
  }
}

// ---------------------------------------------------------------------------------------------
// The scripted listing
// ---------------------------------------------------------------------------------------------

/**
 * One poll's answer. `ps` answers with those lines. `psFails` makes `ps` reject with that message; `processListing`
 * then asks `pgrep`, which answers `pgrep` when given and rejects otherwise (the poll then fails as a whole).
 */
export type ListingEntry =
  | { ps: string[] }
  | { psFails: string; pgrep?: string[] }

/** One spawn the listing answered, as a golden holds it. */
export interface RecordedPsCall {
  command: string
  args: string[]
  outcome: string
}

export interface ScriptedListing {
  /** The `spawnAsync` the monitor lists processes through. */
  spawnAsync: SpawnAsync
  /** Queues the answers of the next polls, one entry each. */
  push(...entries: ListingEntry[]): void
  /** The spawns made since the last call, in order. */
  take(): RecordedPsCall[]
  /** Entries queued and not yet consumed. */
  pending(): number
}

/**
 * The scripted `ps` / `pgrep` listing over `timeline` (more can be pushed). A poll the queue cannot answer rejects with
 * `unscripted ps listing`.
 */
export function scriptedListing(
  timeline: ListingEntry[] = [],
  home?: string
): ScriptedListing {
  const queue: ListingEntry[] = [...timeline]
  const calls: RecordedPsCall[] = []
  let fallback: ListingEntry | null = null
  const spell = (lines: string[]): string =>
    lines
      .map((line) => (home ? line.split('<HOME>').join(home) : line))
      .join('\n')
  const answer = (stdout: string) =>
    Promise.resolve({ code: 0, stdout, stderr: '' })
  const spawnAsync: SpawnAsync = (command, args) => {
    const record = (outcome: string): void => {
      calls.push({ command, args: [...args], outcome })
    }
    if (command === 'ps') {
      const entry = queue.shift()
      if (!entry) {
        record('rejected: unscripted ps listing')
        return Promise.reject(new Error('unscripted ps listing'))
      }
      if ('ps' in entry) {
        fallback = null
        record(`answered ${entry.ps.length} lines`)
        return answer(spell(entry.ps))
      }
      fallback = entry
      record(`rejected: ${entry.psFails}`)
      return Promise.reject(new Error(entry.psFails))
    }
    if (command === 'pgrep') {
      const entry = fallback
      fallback = null
      if (entry && 'psFails' in entry && entry.pgrep !== undefined) {
        record(`answered ${entry.pgrep.length} lines`)
        return answer(spell(entry.pgrep))
      }
      record('rejected: pgrep unavailable')
      return Promise.reject(new Error('pgrep unavailable'))
    }
    record(`rejected: unscripted command ${command}`)
    return Promise.reject(new Error(`unscripted command: ${command}`))
  }
  return {
    spawnAsync,
    push: (...entries) => {
      queue.push(...entries)
    },
    take: () => calls.splice(0),
    pending: () => queue.length
  }
}

// ---------------------------------------------------------------------------------------------
// The callback recorder
// ---------------------------------------------------------------------------------------------

/** One thing the monitor did, in order, with the virtual time and the session it belongs to. */
export interface SessionEvent {
  atMs: number
  /** The Nth `start` of the case (1-based). Frames and raises belong to the newest session when they are made. */
  session: number
  kind:
    | 'onFirstMatch'
    | 'onStopped'
    | 'onUnavailable'
    | 'frame'
    | 'raise'
    | 'findServerPid'
    | 'onServerGone'
  detail: unknown
}

/** The three callbacks `startBottleProcessMonitor` takes. */
export interface MonitorCallbacks {
  onFirstMatch: () => void
  onStopped: (reason: BottleMonitorStopReason) => void
  onUnavailable: () => void
}

/** What the scripted `serverWatch` answers: the pids `findServerPid` returns in order (then `undefined`). */
export type ServerAnswer = string | undefined | { rejects: string }

export interface ServerWatchScript {
  answers: ServerAnswer[]
  /** `onServerGone` throws (the monitor logs it and goes on). */
  throwsOnGone?: boolean
}

export interface MonitorRecorder {
  /** Opens the next session and returns the callbacks the monitor is handed for it. */
  beginSession(): MonitorCallbacks
  /** The 1-based number of the newest session (0 before the first). */
  sessionNumber(): number
  /** A `serverWatch` that records its two members and answers from `script`. */
  serverWatch(script: ServerWatchScript): SessionServerWatch
  /** The `sendFrontendMessage` the monitor pushes status frames through; it records and sends nothing. */
  readonly sendFrontendMessage: SendFrontendMessage
  /** The window raiser: records the raise and raises nothing. */
  readonly windowRaiser: {
    raise(
      deps: unknown,
      opts: { context: string; pids?: string[]; processNames?: string[] }
    ): Promise<void>
  }
  /** The events since the last call, in order. */
  take(): SessionEvent[]
}

/** The recorder of every callback, frame, raise and watch call, stamped by `atMs()`. */
export function recordMonitorCallbacks(atMs: () => number): MonitorRecorder {
  let events: SessionEvent[] = []
  let session = 0
  const add = (kind: SessionEvent['kind'], detail: unknown): void => {
    events.push({ atMs: atMs(), session, kind, detail })
  }
  const sendFrontendMessage = ((channel: string, ...args: unknown[]) => {
    add('frame', { channel, args: JSON.parse(JSON.stringify(args)) as unknown })
    return true
  }) as unknown as SendFrontendMessage
  return {
    beginSession() {
      session++
      const mine = session
      // A callback of an older session that fires late is still stamped with its own session number.
      const at = (kind: SessionEvent['kind'], detail: unknown): void => {
        events.push({ atMs: atMs(), session: mine, kind, detail })
      }
      return {
        onFirstMatch: () => at('onFirstMatch', null),
        onStopped: (reason) => at('onStopped', { reason }),
        onUnavailable: () => at('onUnavailable', null)
      }
    },
    sessionNumber: () => session,
    serverWatch(script) {
      const answers = [...script.answers]
      return {
        findServerPid: () => {
          const next = answers.shift()
          if (typeof next === 'object') {
            add('findServerPid', { rejects: next.rejects })
            return Promise.reject(new Error(next.rejects))
          }
          add('findServerPid', { answer: next ?? null })
          return Promise.resolve(next)
        },
        onServerGone: (serverPid) => {
          add('onServerGone', { serverPid })
          if (script.throwsOnGone) throw new Error('onServerGone failed')
        }
      }
    },
    sendFrontendMessage,
    windowRaiser: {
      raise: (_deps, opts) => {
        add('raise', {
          context: opts.context,
          pids: opts.pids ?? null,
          processNames: opts.processNames ?? null
        })
        return Promise.resolve()
      }
    },
    take: () => {
      const out = events
      events = []
      return out
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

/** What a case hands `start` (the monitor's own arguments, with the bottle spelled by the rig). */
export interface SessionStartOptions {
  appId?: string
  installdir?: string
  /** Replaces the bottle's install path (a path outside the bottle's `drive_c`). Spell `<HOME>` for the root. */
  installPath?: string
  /** The monitor kind (default `bridge`). */
  kind?: 'bridge' | 'bottled-steam'
  /** Hands the monitor a scripted headless watch. */
  serverWatch?: ServerWatchScript
}

export interface SessionRig {
  readonly monitors: BottleProcessMonitors
  readonly listing: ScriptedListing
  readonly recorder: MonitorRecorder
  /** What `start` was last called with, as a golden's input. */
  start(options: SessionStartOptions): {
    input: Record<string, unknown>
    started: boolean
  }
  /** One poll: advances the clock `ms` (default one cadence) and lets the monitor's promise chain settle. */
  tick(ms?: number): Promise<void>
  /** The launcher's exit: calls the handle of the newest session, then lets its check settle. */
  launcherExited(): Promise<{ hadHandle: boolean }>
  /** Lets every promise chain the monitor started settle (no timer moves). */
  flush(): Promise<void>
}

/** A runner that fails any call by name: the monitor never runs a process through it, only `spawnAsync`. */
const NO_RUNNER = createScriptedRunner([])

/**
 * The session rig over `profile`: a fresh `createBottleProcessMonitors({ clock })` on the profile's fake clock, the
 * scripted listing, the recorder and the deps the monitor takes. `listing` entries are pushed by the case, one per poll.
 */
export function createSessionRig(
  profile: SteamBridgeOracleProfile
): SessionRig {
  const monitors = createBottleProcessMonitors({ clock: profile.clock })
  const listing = scriptedListing([], profile.home)
  const recorder = recordMonitorCallbacks(() => profile.atMs())
  const deps = {
    sendFrontendMessage: recorder.sendFrontendMessage,
    windowRaiser: recorder.windowRaiser,
    spawnAsync: listing.spawnAsync,
    runner: NO_RUNNER,
    stores: profile.stores
  } as unknown as Parameters<
    BottleProcessMonitors['startBottleProcessMonitor']
  >[0]
  let handle: ReturnType<BottleProcessMonitors['startBottleProcessMonitor']> =
    null

  // `setImmediate` is not faked by the harness: it runs after every pending microtask has run.
  const flush = async (): Promise<void> => {
    for (let i = 0; i < 3; i++) {
      await new Promise<void>((resolve) => setImmediate(resolve))
    }
  }

  return {
    monitors,
    listing,
    recorder,
    start(options) {
      const appId = options.appId ?? SESSION_APP
      const bottle = sessionBottle(profile, appId, options.installdir)
      const installPath =
        options.installPath !== undefined
          ? options.installPath.split('<HOME>').join(profile.home)
          : bottle.installPath
      const kind = options.kind ?? 'bridge'
      const callbacks = recorder.beginSession()
      const serverWatch = options.serverWatch
        ? recorder.serverWatch(options.serverWatch)
        : undefined
      handle = monitors.startBottleProcessMonitor(deps, {
        appId,
        installPath,
        bottleDir: bottle.bottleDir,
        kind,
        ...callbacks,
        ...(serverWatch ? { serverWatch } : {})
      })
      return {
        input: {
          appId,
          installPath,
          bottleDir: bottle.bottleDir,
          kind,
          hasServerWatch: serverWatch !== undefined
        },
        started: handle !== null
      }
    },
    async tick(ms = SESSION_TICK_MS) {
      profile.advance(ms)
      await flush()
    },
    async launcherExited() {
      const had = handle !== null
      handle?.launcherExited()
      await flush()
      return { hadHandle: had }
    },
    flush
  }
}
