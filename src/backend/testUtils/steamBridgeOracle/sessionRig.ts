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
import { basename, join } from 'path'
import i18next from 'i18next'
import { logInfo } from 'backend/logger'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import { bottlesRootOf, bridgeBottleNameOf } from './bottleRig'
import { buildLaunchHandle } from './launchRig'
import type { SteamBridgeOracleProfile } from './harness'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import {
  RUST_ENGINE_DEADLINE_ARM,
  RUST_ENGINE_DEADLINE_CANCEL,
  RUST_ENGINE_SELECTION_CLEAR,
  RUST_STEAMBRIDGE_BOTTLE_STOP,
  RUST_STEAMBRIDGE_HELPER_STOP,
  RUST_STEAMLIB_BRIDGE_RUNNING
} from 'common/types/sidecarTransport'
import type { EngineSelection } from 'common/types/engine'
import {
  registerEngineDeadlineFired,
  type BridgeDeadline,
  type BridgeDeadlineCancelReason
} from 'backend/enginewine/deadline'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import {
  armBridgeLaunchDeadline,
  bindDeadlineToMonitor
} from 'backend/storeManagers/steam/engine/bridgeDeadline'
import { dropEngineSelection } from 'backend/storeManagers/steam/engine/engineSync'
import { onBridgeLaunchDeadline } from 'backend/storeManagers/steam/bridge/bridgeLaunchNotices'
import { stopBridgeSession } from 'backend/storeManagers/steam/bridge/bridgeStopProbe'
import { syncBridgeRunning } from 'backend/storeManagers/steam/gameSessionState'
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
interface SessionBottle {
  bottleDir: string
  installPath: string
}

/** The per-game bottle of `appId` and the install folder of `installdir` inside it. */
function sessionBottle(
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
interface RecordedPsCall {
  command: string
  args: string[]
  outcome: string
}

interface ScriptedListing {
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
function scriptedListing(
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
interface SessionEvent {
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
interface MonitorCallbacks {
  onFirstMatch: () => void
  onStopped: (reason: BottleMonitorStopReason) => void
  onUnavailable: () => void
}

/** What the scripted `serverWatch` answers: the pids `findServerPid` returns in order (then `undefined`). */
type ServerAnswer = string | undefined | { rejects: string }

interface ServerWatchScript {
  answers: ServerAnswer[]
  /** `onServerGone` throws (the monitor logs it and goes on). */
  throwsOnGone?: boolean
}

interface MonitorRecorder {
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
function recordMonitorCallbacks(atMs: () => number): MonitorRecorder {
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
  /** Extra callbacks run after the recorded ones (the launch's own wiring, `createDeadlineRig` hands it in). */
  wire?: Partial<MonitorCallbacks>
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
      const recorded = recorder.beginSession()
      const wire = options.wire
      const callbacks: MonitorCallbacks = wire
        ? {
            onFirstMatch: () => {
              recorded.onFirstMatch()
              wire.onFirstMatch?.()
            },
            onStopped: (reason) => {
              recorded.onStopped(reason)
              wire.onStopped?.(reason)
            },
            onUnavailable: () => {
              recorded.onUnavailable()
              wire.onUnavailable?.()
            }
          }
        : recorded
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

// ---------------------------------------------------------------------------------------------
// The deadline and Stop rig (96-25)
// ---------------------------------------------------------------------------------------------

/**
 * The engine selection a deadline case arms with: CrossOver, healthy. A CrossOver selection needs no binary on disk
 * (a pinned or wine-manager one must name a wine that exists), so nothing of the machine reaches a golden.
 */
export const DEADLINE_SELECTION: EngineSelection = {
  kind: 'crossover',
  reason: 'cx-healthy',
  crossoverBuild: '25.0.0',
  binDir: '/fixed/crossover/bin'
}

/** What the launch deadline's frame carries as its one reason (the schema's only literal). */
const DEADLINE_FIRED_REASON = 'no-game-process'

/** What a deadline case scripts besides the defaults. */
export interface DeadlineRigScript {
  /** The bottle's `wineserver -k` cannot be spawned (the bottle stop fails); default it runs to completion. */
  killFails?: boolean
}

/** One handle the rig holds, as a golden shows it. */
interface DeadlineHandleView {
  key: string
  state: BridgeDeadline['state']
}

export interface DeadlineRig {
  /** The app the deadline and Stop cases run for. */
  readonly appId: string
  /** What the case's own books say: the handles, the launch record, the engine selection and the real monitor's phase. */
  state(): {
    deadlines: DeadlineHandleView[]
    launchRecord: string | null
    engineSelection: string | null
    monitorPhase: string | null
  }
  /** The ordered effects since the last call: every Rust call, spawn, frame, toast, monitor stop and record clear. */
  takeEffects(): string[]
  /** The `i18next.t` calls since the last call: the key, its inline default and its interpolation options. */
  takeTranslations(): Array<{
    key: string
    default: string | null
    params: unknown
  }>
  /** Restores the `i18next.t` spy. */
  dispose(): void
  /** The launch's record of its own bottle (`bridgeLaunchBottles`, named `bottle`, default the app's per-game bottle). */
  holdRecord(bottle?: string): { bottle: string }
  /** Registers (or clears, `null`) the engine selection the next arm reads, as the launch reads it at arm time. */
  select(selection: EngineSelection | null): void
  /** `armBridgeLaunchDeadline` with the launch's own callback (`onBridgeLaunchDeadline` over the handle). */
  arm(): Promise<void>
  /** A handle's own `cancel(reason)`: the call the launch makes at launcher exit and launch error (`which`: the Nth arm). */
  cancel(reason: BridgeDeadlineCancelReason, which?: number): void
  /** `bindDeadlineToMonitor`: a monitor that started leaves the deadline armed, none stands it down. */
  bind(monitorStarted: boolean): void
  /** Starts the real monitor with the launch's callbacks wired (first match, unavailable, stopped) and binds the deadline. */
  startMonitor(): { input: Record<string, unknown>; started: boolean }
  /** Rust's `engineDeadlineFired` frame for `key`, delivered to the listener `registerEngineDeadlineFired` installed. */
  fire(key?: string): Promise<{ delivered: boolean }>
  /** The real `stopBridgeSession` over the handle. */
  stop(): Promise<boolean>
}

/**
 * The deadline and Stop rig over `session`'s real monitors: the launch rig's scripted handle (engine host, scripted
 * `wineserver`, recorded dialogs and frames), its monitors replaced by the session rig's own so a stop ends a real
 * `starting` or `running` loop, and every effect noted in one ordered list. Nothing real runs (T-96-60): the kill is a
 * scripted engine call, the helper stop a scripted reply, the dialog a recorded frame and toast.
 */
export function createDeadlineRig(
  profile: SteamBridgeOracleProfile,
  session: SessionRig,
  script: DeadlineRigScript = {}
): DeadlineRig {
  const launch = buildLaunchHandle(profile, {}, jest.fn())
  const appId = launch.handle.appId
  const effects: string[] = []
  const note = (effect: string): void => {
    effects.push(effect)
  }

  profile.scriptRust(RUST_ENGINE_DEADLINE_ARM, null)
  profile.scriptRust(RUST_ENGINE_DEADLINE_CANCEL, true)
  profile.scriptRust(RUST_ENGINE_SELECTION_CLEAR, null)
  profile.scriptRust(RUST_STEAMLIB_BRIDGE_RUNNING, null)
  profile.scriptRust(RUST_STEAMBRIDGE_HELPER_STOP, { stopped: true })
  // 96.1-08: the stop family is one Rust op (`steambridge_bottle_stop`), so the rig scripts its answer by mode: the user's
  // Stop answers `stopped` (a failing kill answers a refusal, which the Stop path logs and goes past), and the kill modes
  // answer `{ killed }`. What the op does to the bottle is Rust's, held by the `bottle_lifecycle` goldens.
  profile.scriptRust(RUST_STEAMBRIDGE_BOTTLE_STOP, (args: unknown) => {
    const [{ mode }] = args as [{ mode: string }]
    if (mode === 'stop') {
      return script.killFails
        ? { status: 'refused', error: 'scripted failure' }
        : { status: 'stopped' }
    }
    return { killed: script.killFails !== true }
  })

  // `i18next.t` is spied, call-through: no catalog is loaded, so the rendered text is the key, and the arguments of
  // the call (the key, its inline default and the interpolation options) are what a golden holds of the dialog.
  const translate = jest.spyOn(i18next, 't')
  let translateSeen = translate.mock.calls.length

  const base = launch.deps
  const monitors = {
    ...base.steamLaunchRuntime.monitors,
    startBottleProcessMonitor: session.monitors.startBottleProcessMonitor,
    getBottleProcessMonitorPhase: session.monitors.getBottleProcessMonitorPhase,
    getActiveMonitorKind: session.monitors.getActiveMonitorKind,
    stopBottleProcessMonitor: (id: string) => {
      note(`monitor stop ${id}`)
      session.monitors.stopBottleProcessMonitor(id)
    }
  }
  const deps = {
    ...base,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      note(`rust ${channel}`)
      return (base.requestRustInvoke as (c: string, a: unknown[]) => unknown)(
        channel,
        args
      )
    }) as unknown as typeof base.requestRustInvoke,
    // The one process the lifecycle spawns itself: `wineserver -k` of the bottle, bounded by the cap it was given.
    spawnAsync: ((command: string, args: string[], options?: unknown) => {
      note(`spawn ${basename(command)} ${args.join(' ')}`)
      if (script.killFails) {
        return Promise.reject(new Error('spawn wineserver ENOENT'))
      }
      return (
        base.spawnAsync as (c: string, a: string[], o?: unknown) => unknown
      )(command, args, options)
    }) as unknown as typeof base.spawnAsync,
    sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
      const status = (args[0] as { status?: string } | undefined)?.status
      note(`frame ${channel}${status ? ` ${status}` : ''}`)
      return (base.sendFrontendMessage as (...a: unknown[]) => boolean)(
        channel,
        ...args
      )
    }) as typeof base.sendFrontendMessage,
    notifications: {
      ...base.notifications,
      show: (options: never, callbacks: never) => {
        note('toast')
        return base.notifications.show(options, callbacks)
      }
    } as typeof base.notifications,
    steamLaunchRuntime: { ...base.steamLaunchRuntime, monitors }
  } as typeof base
  const handle = { ...launch.handle, deps }

  // The launch's own record and the clear it hands the deadline (`clearLaunchRecord` of `gameBridgeWineLaunch`).
  let launchRecord: { bottle: string } | null = null
  const records = deps.steamSession.gameSession.bridgeLaunchBottles
  const clearLaunchRecord = (): void => {
    if (launchRecord !== null && records.get(appId) === launchRecord) {
      note('launch record cleared')
      records.delete(appId)
      syncBridgeRunning(deps, appId)
    }
  }

  // The `engineDeadlineFired` listener `registerEngineDeadlineFired` installs, held so a case can deliver a frame to it.
  let listener: ((event: unknown, ...args: unknown[]) => void) | undefined
  registerEngineDeadlineFired({
    on: (channel: string, fn: (event: unknown, ...args: unknown[]) => void) => {
      if (channel === 'engineDeadlineFired') listener = fn
    }
  } as never)

  const deadlines: BridgeDeadline[] = []
  const last = (): BridgeDeadline | undefined => deadlines[deadlines.length - 1]
  const settle = async (): Promise<void> => {
    for (let i = 0; i < 12; i++) {
      await new Promise<void>((resolve) => setImmediate(resolve))
    }
  }
  const bindLog = (message: string): void => {
    logInfo(`SteamGame: appId ${appId} ${message}`)
  }

  return {
    appId,
    state: () => ({
      deadlines: deadlines.map((d) => ({ key: d.key, state: d.state })),
      launchRecord: records.get(appId)?.bottle ?? null,
      engineSelection: engineSelectionView.get(appId)?.kind ?? null,
      monitorPhase: session.monitors.getBottleProcessMonitorPhase(appId) ?? null
    }),
    takeEffects: () => effects.splice(0),
    takeTranslations: () => {
      const taken = translate.mock.calls.slice(translateSeen).map((call) => {
        const [key, second, third] = call as unknown as unknown[]
        return {
          key: String(key),
          default: typeof second === 'string' ? second : null,
          params: JSON.parse(
            JSON.stringify(
              typeof second === 'string' ? (third ?? null) : second
            )
          ) as unknown
        }
      })
      translateSeen = translate.mock.calls.length
      return taken
    },
    dispose: () => translate.mockRestore(),
    holdRecord(bottle = bridgeBottleNameOf(appId)) {
      launchRecord = { bottle }
      records.set(appId, launchRecord)
      syncBridgeRunning(deps, appId)
      return { bottle }
    },
    select(selection) {
      engineSelectionView.apply(appId, selection)
    },
    async arm() {
      // The selection the deadline falls back to is the one seen at arm time (59 UAT G5).
      const armed = engineSelectionView.get(appId)
      const deadline = await armBridgeLaunchDeadline(deps, {
        key: appId,
        onDeadline: () =>
          onBridgeLaunchDeadline(handle, clearLaunchRecord, armed)
      })
      deadlines.push(deadline)
      await settle()
    },
    cancel(reason, which) {
      const target = which === undefined ? last() : deadlines[which]
      target?.cancel(reason)
    },
    bind(monitorStarted) {
      bindDeadlineToMonitor(last(), monitorStarted ? {} : null, bindLog)
    },
    startMonitor() {
      const deadline = last()
      const started = session.start({
        wire: {
          onFirstMatch: () => deadline?.cancel('first-match'),
          onUnavailable: () => deadline?.cancel('monitor-unavailable'),
          // The launch's `onStopped` clears its record and drops the engine selection before anything else can fire.
          onStopped: () => {
            clearLaunchRecord()
            void dropEngineSelection(deps, appId)
          }
        }
      })
      bindDeadlineToMonitor(deadline, started.started ? {} : null, bindLog)
      return started
    },
    async fire(key = appId) {
      const delivered = listener !== undefined
      listener?.({}, { key, reason: DEADLINE_FIRED_REASON })
      await settle()
      return { delivered }
    },
    async stop() {
      const answer = await stopBridgeSession(handle)
      await settle()
      return answer
    }
  }
}
