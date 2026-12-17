/**
 * The harness for the Phase 93 download-manager oracles (93-01, D-11, D-15).
 *
 * An oracle test drives the real TypeScript download manager and records what it did as a golden
 * under `src-tauri/crates/gamelib-downloads/tests/fixtures/golden/<family>/<case>.json`. The Rust
 * port is later held to those bytes. No expected value is typed by hand:
 * `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1` writes the goldens from the TypeScript and the default mode
 * compares against them, so a hand edit of a golden fails the compare run.
 *
 * Fixture layout, per family:
 *   golden/<family>/<case>.json     `{ family, case, input, ... }`: the scenario and what it recorded
 *   golden/<family>/MANIFEST.json   `{ count, floor }`
 *   golden/<family>/deltas.json     case id -> a documented Rust-side difference; `{}` when none
 *
 * Every scenario runs on a fresh `createFakeHomeProfile()`, with `TZ=UTC`, `Date` pinned at
 * `PINNED_NOW_MS` and the global timers driven by a `createFakeClock`. Nothing is mocked at module
 * level. Log lines are captured through the logger's own seam: a recording `LogTransport` bound with
 * `bindLogTransport`. Binding pumps the forwarder synchronously, so the harness re-binds in front of
 * every other effect it records and log lines land in call order among them. Effect times (`atMs`)
 * are relative to `PINNED_NOW_MS`.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import { runInThisContext } from 'vm'
import { bindLogTransport } from 'backend/logger'
import type { LogTransport } from 'backend/logger/forwarder'
import { createAppRuntime } from 'backend/appRuntime'
import { createDownloadQueue } from 'backend/downloadmanager/downloadqueue'
import {
  INSTALL_NO_PROGRESS_TIMEOUT_MS,
  withStallTimeout
} from 'backend/downloadmanager/installStallWatchdog'
import { createFakeClock } from 'backend/testUtils/fakeClock'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import type { GoldenMode, GoldenOptions } from 'backend/testUtils/goldenIo'
import { createTestStores } from 'backend/testUtils/testServices'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import type { DMStatus, GameStatus, Runner } from 'common/types'

/** The instant every download-manager oracle case treats as "now". */
const PINNED_NOW_MS = Date.UTC(2026, 11, 17, 12, 0, 0)

/** The fixtures root of the `gamelib-downloads` crate; family folders are `<goldenRoot>/golden/<family>`. */
export const goldenRoot = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-downloads',
  'tests',
  'fixtures'
)

/**
 * `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1` writes the goldens, anything else compares.
 *
 * @public consumed by the later Phase 93 oracles (queue and run families)
 */
export function goldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_DOWNLOADS_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

/** The `goldenIo` options of every Phase 93 family. */
export function goldenOptions(): GoldenOptions {
  return { root: goldenRoot, mode: goldenMode() }
}

/** Write mode: gives the family its (empty) `deltas.json` when it has none. Compare mode: nothing. */
export function ensureDeltas(family: string): void {
  if (goldenMode() !== 'write') return
  const file = join(goldenRoot, 'golden', family, 'deltas.json')
  if (existsSync(file)) return
  mkdirSync(join(goldenRoot, 'golden', family), { recursive: true })
  writeFileSync(file, '{}\n')
}

// ---------------------------------------------------------------------------------------------
// The recorded effects
// ---------------------------------------------------------------------------------------------

/** One thing the code under test did, in the order it did it. */
export type Effect =
  | { kind: 'log'; atMs: number; level: string; prefix: string; text: string }
  | { kind: 'abort'; atMs: number; appName: string }
  | { kind: 'resolve'; atMs: number }
  | {
      kind: 'reject'
      atMs: number
      message: string
      isStall: boolean
      msSinceProgress: number | null
    }
  | { kind: 'listeners'; atMs: number; progress: number; awaiting: number }
  | { kind: 'emit'; atMs: number; channel: string; args: unknown[] }
  | {
      kind: 'store'
      atMs: number
      op: string
      store: string
      key: string | null
      value: unknown
    }

interface Recorder {
  readonly effects: Effect[]
  atMs(): number
  /** Moves every log line queued so far into `effects`. */
  drainLogs(): void
  /** Records `effect` after the log lines that preceded it. */
  push(effect: Effect): void
}

function createRecorder(): Recorder {
  const effects: Effect[] = []
  const atMs = () => Date.now() - PINNED_NOW_MS
  let recording = false
  const transport: LogTransport = {
    send(frame, onWritten) {
      for (const batch of frame.batch) {
        for (const entry of batch.entries) {
          if (!recording || !('line' in entry)) continue
          effects.push({
            kind: 'log',
            atMs: entry.line.ts - PINNED_NOW_MS,
            level: entry.line.level,
            prefix: entry.line.prefix,
            text: entry.line.msg
          })
        }
      }
      onWritten()
      return true
    },
    onReady: () => undefined
  }
  const drainLogs = () => bindLogTransport(transport)
  // Whatever was logged before this case (module load, an earlier case) is not this case's.
  drainLogs()
  recording = true
  return {
    effects,
    atMs,
    drainLogs,
    push(effect) {
      drainLogs()
      effects.push(effect)
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The case environment: fake HOME, TZ, pinned Date, fake timers
// ---------------------------------------------------------------------------------------------

/**
 * Jest hands a test a COPY of `process.env`: assigning `TZ` there never reaches the real
 * environment. The real process is the one of the outer context.
 */
const realProcess = runInThisContext('process') as NodeJS.Process

interface CaseEnv {
  /** The isolated fake HOME of this case. */
  home: string
  /** Moves the clock and the Date forward by `ms`, firing the timers that fall due. */
  advance(ms: number): void
}

async function withCaseEnv<T>(fn: (env: CaseEnv) => Promise<T>): Promise<T> {
  const tzBefore = realProcess.env.TZ
  realProcess.env.TZ = 'UTC'
  const fake = createFakeHomeProfile({ prefix: 'gamelib-downloads-oracle-' })
  const realSetTimeout = globalThis.setTimeout
  const realClearTimeout = globalThis.clearTimeout
  // Fakes `Date` only. Timeouts go through the FakeClock below.
  jest.useFakeTimers({
    now: PINNED_NOW_MS,
    doNotFake: [
      'hrtime',
      'nextTick',
      'performance',
      'queueMicrotask',
      'requestAnimationFrame',
      'cancelAnimationFrame',
      'requestIdleCallback',
      'cancelIdleCallback',
      'setImmediate',
      'clearImmediate',
      'setInterval',
      'clearInterval',
      'setTimeout',
      'clearTimeout'
    ]
  })
  const clock = createFakeClock(PINNED_NOW_MS)
  globalThis.setTimeout = ((handler: () => void, ms = 0) =>
    clock.setTimeout(() => {
      jest.setSystemTime(clock.now())
      handler()
    }, ms)) as unknown as typeof setTimeout
  globalThis.clearTimeout = ((handle: { id: number } | undefined) => {
    if (handle) clock.clear(handle)
  }) as unknown as typeof clearTimeout
  try {
    if (new Date(2026, 5, 1).getTimezoneOffset() !== 0) {
      throw new Error(
        'this host ignored TZ=UTC: refusing to record a zone-dependent case'
      )
    }
    return await fn({
      home: fake.root,
      advance(ms) {
        clock.advance(ms)
        jest.setSystemTime(clock.now())
      }
    })
  } finally {
    globalThis.setTimeout = realSetTimeout
    globalThis.clearTimeout = realClearTimeout
    jest.useRealTimers()
    fake.dispose()
    if (tzBefore === undefined) delete realProcess.env.TZ
    else realProcess.env.TZ = tzBefore
  }
}

/** Lets every pending promise continuation run. `setImmediate` is never faked. */
const flushMicrotasks = () =>
  new Promise<void>((resolve) => void setImmediate(resolve))

// ---------------------------------------------------------------------------------------------
// The watchdog
// ---------------------------------------------------------------------------------------------

type WatchdogInput =
  | {
      do: 'progress'
      appName: string
      percent?: number
      bytes?: string
      runner?: Runner
    }
  | { do: 'awaiting'; appName: string; value: boolean }
  | { do: 'advance'; ms: number }
  /** The guarded install promise resolves. */
  | { do: 'settle' }
  /** Whether an abort controller is registered for the app from here on. */
  | { do: 'controller'; present: boolean }

/**
 * One run of the real `withStallTimeout`, started at `atMs` 0 for `appName` with no abort
 * controller registered. The inputs are applied in order; the run must have ended (a trip or a
 * `settle`) by the last one. An `advance` that reaches a trip should end exactly on it, because a
 * rejection is observed after the advance returns.
 */
export interface WatchdogScenario {
  appName: string
  stallMs: number
  label: string
  inputs: WatchdogInput[]
}

/** A scenario with the queue's own app-independent parameters: the 8-minute window and its label. */
export function watchdogScenario(inputs: WatchdogInput[]): WatchdogScenario {
  return {
    appName: 'app1',
    stallMs: INSTALL_NO_PROGRESS_TIMEOUT_MS,
    label: 'installQueueElement install stall watchdog',
    inputs
  }
}

/** Runs `scenario` against the real `withStallTimeout` and returns what it did, in order. */
export async function runWatchdogScenario(
  scenario: WatchdogScenario
): Promise<Effect[]> {
  return withCaseEnv(async (env) => {
    const recorder = createRecorder()
    const appRuntime = createAppRuntime()
    let controllerPresent = false
    const aborts = {
      has: () => controllerPresent,
      call: (id: string) => {
        recorder.push({ kind: 'abort', atMs: recorder.atMs(), appName: id })
      }
    }

    let settle: () => void = () => undefined
    const guarded = new Promise<void>((resolve) => {
      settle = resolve
    })
    let ended = false
    void withStallTimeout(
      { aborts: aborts as never, appRuntime },
      guarded,
      scenario.appName,
      scenario.stallMs,
      scenario.label
    ).then(
      () => {
        ended = true
        recorder.push({ kind: 'resolve', atMs: recorder.atMs() })
      },
      (error: Error & { isStall?: boolean; msSinceProgress?: number }) => {
        ended = true
        recorder.push({
          kind: 'reject',
          atMs: recorder.atMs(),
          message: error.message,
          isStall: error.isStall === true,
          msSinceProgress: error.msSinceProgress ?? null
        })
      }
    )
    await flushMicrotasks()

    for (const input of scenario.inputs) {
      switch (input.do) {
        case 'progress': {
          const progress: { percent?: number; bytes?: string } = {}
          if (input.percent !== undefined) progress.percent = input.percent
          if (input.bytes !== undefined) progress.bytes = input.bytes
          appRuntime.events.emit(`progressUpdate-${input.appName}`, {
            appName: input.appName,
            runner: input.runner ?? 'steam',
            status: 'installing',
            progress
          } as unknown as GameStatus)
          break
        }
        case 'awaiting':
          appRuntime.events.emit(
            `installAwaitingUser-${input.appName}`,
            input.value
          )
          break
        case 'advance':
          env.advance(input.ms)
          break
        case 'settle':
          settle()
          break
        case 'controller':
          controllerPresent = input.present
          break
      }
      await flushMicrotasks()
    }

    if (!ended) {
      throw new Error(
        'watchdog scenario ended with the run neither settled nor tripped'
      )
    }
    recorder.push({
      kind: 'listeners',
      atMs: recorder.atMs(),
      progress: appRuntime.events.listenerCount(
        `progressUpdate-${scenario.appName}`
      ),
      awaiting: appRuntime.events.listenerCount(
        `installAwaitingUser-${scenario.appName}`
      )
    })
    return recorder.effects
  })
}

// ---------------------------------------------------------------------------------------------
// The store
// ---------------------------------------------------------------------------------------------

type StoreInput =
  /** The boot's `initQueue(true)`: prunes, then surfaces or runs the head. */
  | { do: 'initStartup' }
  /**
   * `initQueue()` over the persisted queue. Each element's `update()` answers
   * `outcomes[appName]`; a missing `status` there is an `undefined` status. This is the only way
   * to the queue's private `addToFinished`.
   */
  | { do: 'runQueue'; outcomes: Record<string, { status?: DMStatus }> }
  | { do: 'removeFromQueue'; appName: string; forceStatusUpdate?: boolean }
  /** `getQueueInformation()`; its answer is the step's `result`. */
  | { do: 'read' }

/**
 * A run of the real `createDownloadQueue` over the real `store/download-manager` store. `seed` is
 * the store's document before the run, or `null` for no file at all.
 */
export interface StoreScenario {
  seed: Record<string, unknown> | null
  inputs: StoreInput[]
}

/** What one input of a store scenario did. `file` is the store file's text afterwards. */
interface StoreStep {
  effects: Effect[]
  result?: unknown
  file: string | null
}

/** Plain, JSON-safe copy of a value. */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

/**
 * Runs `scenario` against the real queue and the real store definition (`stores.ts`, through the
 * test disk sink that stands in for the Rust store owner) and returns one step per input. Games
 * are fakes that answer the scripted outcome; a Rust request rejects by name.
 */
export async function runStoreScenario(
  scenario: StoreScenario
): Promise<StoreStep[]> {
  return withCaseEnv(async (env) => {
    const userData = join(env.home, 'Library', 'Application Support', 'GameLib')
    const file = join(userData, 'store', 'download-manager.json')
    mkdirSync(dirname(file), { recursive: true })
    if (scenario.seed !== null) {
      writeFileSync(file, JSON.stringify(scenario.seed, null, '\t'))
    }

    const recorder = createRecorder()
    const root = createTestStoreRoot(userData, {
      wrapSink: (inner) => ({
        ...inner,
        send(frame) {
          if (frame.op !== 'flush') {
            recorder.push({
              kind: 'store',
              atMs: recorder.atMs(),
              op: frame.op,
              store: frame.store,
              key: frame.key ?? null,
              value:
                typeof frame.valueJson === 'string'
                  ? (JSON.parse(frame.valueJson) as unknown)
                  : null
            })
          }
          inner.send(frame)
        }
      })
    })
    const stores = createTestStores({}, root)

    let outcomes: Record<string, { status?: DMStatus }> = {}
    const manager = {
      getGame: (appName: string) => ({
        getGameInfo: () => ({ title: `Title of ${appName}` }),
        stop: () => Promise.resolve(),
        update: () => {
          const outcome = outcomes[appName]
          if (!outcome) {
            return Promise.reject(new Error(`unscripted update: ${appName}`))
          }
          return Promise.resolve({ ...outcome })
        }
      })
    }
    const queue = createDownloadQueue({
      stores: { downloadManager: stores.downloadManager, steam: {} },
      managers: {
        library: {
          legendary: manager,
          gog: manager,
          nile: manager,
          sideload: manager,
          steam: manager
        }
      },
      onlineMonitor: {
        isOnline: () => true,
        onConnectivityChange: () => undefined
      },
      appRuntime: createAppRuntime(),
      aborts: { has: () => false, call: () => undefined },
      sendFrontendMessage: (channel: string, ...args: unknown[]) => {
        recorder.push({
          kind: 'emit',
          atMs: recorder.atMs(),
          channel,
          args: plain(args) as unknown[]
        })
        return true
      },
      notifications: { show: () => undefined },
      requestRustInvoke: (channel: string) =>
        Promise.reject(new Error(`unscripted rust channel: ${channel}`)),
      appState: {},
      dialogs: {},
      config: {},
      steamSession: {},
      steamBottle: {},
      paths: {}
    } as never)

    const steps: StoreStep[] = []
    recorder.drainLogs()
    recorder.effects.splice(0)
    for (const input of scenario.inputs) {
      let result: unknown
      switch (input.do) {
        case 'initStartup':
          await queue.initQueue(true)
          break
        case 'runQueue':
          outcomes = input.outcomes
          await queue.initQueue()
          break
        case 'removeFromQueue':
          queue.removeFromQueue(input.appName, input.forceStatusUpdate)
          break
        case 'read':
          result = plain(queue.getQueueInformation())
          break
      }
      await flushMicrotasks()
      recorder.drainLogs()
      steps.push({
        effects: recorder.effects.splice(0),
        ...(input.do === 'read' ? { result } : {}),
        file: existsSync(file) ? readFileSync(file, 'utf8') : null
      })
    }
    return steps
  })
}
