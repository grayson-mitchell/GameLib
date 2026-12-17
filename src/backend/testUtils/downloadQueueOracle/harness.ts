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
import { dirname, join, resolve as resolvePath, sep } from 'path'
import { runInThisContext } from 'vm'
import type { Readable } from 'stream'
import { EventEmitter } from 'events'
import i18next from 'i18next'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import { releaseOnStdinEof } from 'backend/sidecar/stdinEofRelease'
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
import type { DMQueueElement, DMStatus, GameStatus, Runner } from 'common/types'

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
  /** A send on the `gameStatusUpdate` event of the backend event bus. */
  | { kind: 'event'; atMs: number; channel: string; args: unknown[] }
  | { kind: 'notify'; atMs: number; title: string; body: string }
  | { kind: 'dialog'; atMs: number; args: unknown[] }
  | { kind: 'raiseWindow'; atMs: number }
  | {
      kind: 'runner'
      atMs: number
      op: string
      runner: string
      appName: string
      args: unknown[]
    }
  | { kind: 'rust'; atMs: number; channel: string; args: unknown[] }
  | { kind: 'abortAll'; atMs: number }
  /** A fixture file that was there before the step and is gone after it. */
  | { kind: 'fileRemoved'; atMs: number; path: string }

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

// ---------------------------------------------------------------------------------------------
// The queue (93-06): state machine and run sequence
// ---------------------------------------------------------------------------------------------

/** A scripted answer of a Rust request. */
type RustAnswer = { resolve: unknown } | { reject: string }

/** How a `settle` ends a pending `install()` or `update()` call. */
type RunResult =
  | { resolve: unknown }
  | { reject: { message: string; isTimeout?: true } }

type QueueStep =
  | { do: 'enqueue'; element: Record<string, unknown> }
  | { do: 'remove'; appName: string }
  | { do: 'pause' }
  | { do: 'resume' }
  /** `awaitRemoved`: a fixture path (relative to the fake HOME) the real `rm` must have removed before the step ends. */
  | { do: 'cancel'; removeDownloaded: boolean; awaitRemoved?: string }
  /** The boot's `initQueue(true)`. */
  | { do: 'startup' }
  | { do: 'online'; value: boolean }
  | { do: 'advance'; ms: number }
  | {
      do: 'progress'
      appName: string
      payload: { percent?: number; bytes?: string }
    }
  | { do: 'awaiting'; appName: string; value: boolean }
  /** Ends the oldest pending runner call for `appName`. */
  | { do: 'settle'; appName: string; result: RunResult }
  /** `getQueueInformation()`; its answer is the step's `result`. */
  | { do: 'info' }
  /** The real `releaseOnStdinEof` at stdin EOF: pause when running, then `abortAll`. */
  | { do: 'quit' }
  /** A new process over the same store file: new queue, then its boot `start()`. */
  | { do: 'restart' }
  /** The inner steps in one tick: nothing runs between them but their own synchronous part. */
  | { do: 'burst'; steps: QueueStep[] }

/** What the fake library manager of one game answers. */
interface GameFixture {
  /** Merged over `{ app_name, title: 'Title of <appName>', is_installed: false, install: {} }`; answered by `getGameInfo`. */
  info?: Record<string, unknown>
  /** Answered by `getInstallInfo`; absent means `null`. */
  installInfo?: unknown
}

/**
 * One run of the real `createDownloadQueue` over the real `store/download-manager` store, with fake
 * deps at the deps boundary. The queue is constructed and `start()`ed before the first step, as the
 * boot does. Runner calls (`install`, `update`) block until a `settle` step ends them.
 *
 * `{home}` in any string stands for the case's fake HOME, in the input and in the recording.
 */
export interface QueueScenario {
  /** The store's document before the run; `null` for no file at all. */
  seed: Record<string, unknown> | null
  /** What the online monitor answers at the start; default `true`. */
  online?: boolean
  /** Keyed `<runner>:<appName>`. A game without an entry has the default info and no install info. */
  games?: Record<string, GameFixture>
  /** Per channel, the answers in order; the last one repeats. Merged over `DEFAULT_RUST_ANSWERS`. */
  rust?: Record<string, RustAnswer[]>
  /** App names the TypeScript abort registry holds a controller for. */
  controllers?: string[]
  /** Files created under the fake HOME before the run (relative, `/`-separated). */
  files?: string[]
  steps: QueueStep[]
}

interface QueueStepRecord {
  effects: Effect[]
  result?: unknown
}

interface QueueRecording {
  steps: QueueStepRecord[]
  /** The store document after the last step, or `null` when there is no file. */
  file: unknown
  /** The runner calls no `settle` ended, in call order, as `<op>:<runner>:<appName>`. */
  pending: string[]
}

/** The answers of the channels most cases do not care about. Anything else must be scripted. */
const DEFAULT_RUST_ANSWERS: Record<string, RustAnswer[]> = {
  launch_epic_service_offline: [{ resolve: false }],
  knownfix_fetch_remote: [{ resolve: null }],
  steaminstall_queue_head_installed: [{ resolve: false }],
  steamcm_store_appdetails: [{ resolve: { ok: false, kind: 'unavailable' } }]
}

/** The English catalogue through the real i18next, configured as `meta/genI18nGolden.ts` does. */
async function englishT(): Promise<typeof i18next.t> {
  // The backend jest project auto-mocks `i18next` with a key echo; the real one is loaded past it.
  const real = jest.requireActual<typeof import('i18next')>('i18next')
  const Backend = jest.requireActual<import('i18next').Module>(
    'i18next-fs-backend/cjs'
  )
  const instance = real.createInstance()
  const localesDir = join(
    __dirname,
    '..',
    '..',
    '..',
    '..',
    'public',
    'locales'
  )
  await instance.use(Backend).init({
    backend: {
      allowMultiLoading: false,
      loadPath: (language: string, namespace: string) =>
        join(localesDir, ...localeFileSegments(language, namespace))
    },
    debug: false,
    returnEmptyString: false,
    returnNull: false,
    fallbackLng: 'en',
    ...i18nextLanguageOptions('en'),
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation'
  })
  if (instance.t('notify.update.finished') !== 'Update Finished') {
    throw new Error('the English catalogue did not load: refusing to record')
  }
  return instance.t.bind(instance)
}

/** `value` with every string mapped by `fn`, as plain JSON. */
function mapStrings(value: unknown, fn: (text: string) => string): unknown {
  if (typeof value === 'string') return fn(value)
  if (Array.isArray(value)) return value.map((item) => mapStrings(item, fn))
  if (typeof value === 'object' && value !== null) {
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, mapStrings(item, fn)])
    )
  }
  return value
}

/** Every element a scenario can hand the queue: the seeded rows and the enqueued ones. */
function scenarioElements(scenario: QueueScenario): unknown[] {
  const out: unknown[] = []
  for (const key of ['queue', 'finished']) {
    const list = scenario.seed?.[key]
    if (Array.isArray(list)) out.push(...(list as unknown[]))
  }
  const walk = (steps: QueueStep[]) => {
    for (const step of steps) {
      if (step.do === 'enqueue') out.push(step.element)
      if (step.do === 'burst') walk(step.steps)
    }
  }
  walk(scenario.steps)
  for (const answers of Object.values(scenario.rust ?? {})) {
    for (const answer of answers) {
      if ('resolve' in answer) out.push(answer.resolve)
    }
  }
  return out
}

/**
 * T-93-09: the real queue can delete a folder. Refuses, before anything runs, a scenario whose
 * install paths or fixture files are not inside the case's fake HOME.
 */
function assertInsideHome(scenario: QueueScenario, home: string): void {
  const inside = (candidate: string) =>
    resolvePath(candidate).startsWith(resolvePath(home) + sep)
  for (const element of scenarioElements(scenario)) {
    const path = (element as { params?: { path?: unknown } } | null)?.params
      ?.path
    if (path === undefined || path === 'default') continue
    if (
      typeof path !== 'string' ||
      !inside(path.replaceAll('{home}', home).replaceAll("'", ''))
    ) {
      throw new Error(
        `refusing a scenario path outside the fake HOME: ${JSON.stringify(path)}`
      )
    }
  }
  for (const file of scenario.files ?? []) {
    if (!inside(join(home, file))) {
      throw new Error(
        `refusing a fixture file outside the fake HOME: ${JSON.stringify(file)}`
      )
    }
  }
}

/** An error with no stack frames: the logger prints a logged error's stack, and frames are host paths. */
function scriptedError(message: string): Error {
  const error = new Error(message)
  error.stack = `Error: ${message}`
  return error
}

interface PendingRun {
  op: 'install' | 'update'
  runner: string
  appName: string
  resolve(value: unknown): void
  reject(error: Error): void
}

/** Runs `scenario` against the real queue and returns what it did, step by step. */
export async function runQueueScenario(
  scenario: QueueScenario
): Promise<QueueRecording> {
  // Before the case env: i18next's init needs the real timers.
  const t = await englishT()
  return withCaseEnv(async (env) => {
    const home = env.home
    assertInsideHome(scenario, home)
    const toReal = (value: unknown) =>
      mapStrings(value, (text) => text.replaceAll('{home}', home))
    const toRecorded = (value: unknown) =>
      mapStrings(plain(value), (text) =>
        text.includes(home)
          ? text.replaceAll(home, '{home}').replaceAll('\\', '/')
          : text
      )

    const userData = join(home, 'Library', 'Application Support', 'GameLib')
    const file = join(userData, 'store', 'download-manager.json')
    mkdirSync(dirname(file), { recursive: true })
    if (scenario.seed !== null) {
      writeFileSync(file, JSON.stringify(toReal(scenario.seed), null, '\t'))
    }
    const watched = new Set(scenario.files ?? [])
    for (const relative of watched) {
      mkdirSync(dirname(join(home, relative)), { recursive: true })
      writeFileSync(join(home, relative), 'fixture')
    }

    const recorder = createRecorder()
    const atMs = () => recorder.atMs()
    const pending: PendingRun[] = []
    const unscripted: string[] = []
    const rustAnswers = structuredCloneJson({
      ...DEFAULT_RUST_ANSWERS,
      ...scenario.rust
    })
    let online = scenario.online ?? true

    const games = scenario.games ?? {}
    const infoOf = (runner: string, appName: string) => ({
      app_name: appName,
      title: `Title of ${appName}`,
      is_installed: false,
      install: {},
      ...(toReal(games[`${runner}:${appName}`]?.info ?? {}) as object)
    })
    const run = (op: PendingRun['op'], runner: string, appName: string) => {
      return new Promise<unknown>((resolve, reject) => {
        pending.push({ op, runner, appName, resolve, reject })
      })
    }
    const manager = (runner: Runner) => {
      const call = (op: string, appName: string, args: unknown[]) =>
        recorder.push({
          kind: 'runner',
          atMs: atMs(),
          op,
          runner,
          appName,
          args: toRecorded(args) as unknown[]
        })
      return {
        getGameInfo: (appName: string) => infoOf(runner, appName),
        getListOfGames: () =>
          Object.keys(games)
            .filter((key) => key.startsWith(`${runner}:`))
            .map((key) => infoOf(runner, key.slice(runner.length + 1))),
        getInstallInfo: (appName: string, ...args: unknown[]) => {
          call('getInstallInfo', appName, args)
          return Promise.resolve(
            games[`${runner}:${appName}`]?.installInfo ?? null
          )
        },
        getGame: (appName: string) => ({
          getGameInfo: () => infoOf(runner, appName),
          stop: (...args: unknown[]) => {
            call('stop', appName, args)
            return Promise.resolve()
          },
          install: (...args: unknown[]) => {
            call('install', appName, args)
            return run('install', runner, appName)
          },
          update: (...args: unknown[]) => {
            call('update', appName, args)
            return run('update', runner, appName)
          }
        })
      }
    }

    /** One process: the store handle, the event bus and the queue built over them. */
    const boot = () => {
      const root = createTestStoreRoot(userData, {
        wrapSink: (inner) => ({
          ...inner,
          send(frame) {
            if (frame.op !== 'flush') {
              recorder.push({
                kind: 'store',
                atMs: atMs(),
                op: frame.op,
                store: frame.store,
                key: frame.key ?? null,
                value:
                  typeof frame.valueJson === 'string'
                    ? toRecorded(JSON.parse(frame.valueJson))
                    : null
              })
            }
            inner.send(frame)
          }
        })
      })
      const stores = createTestStores({}, root)
      const appRuntime = createAppRuntime()
      appRuntime.events.on('gameStatusUpdate', (payload: GameStatus) => {
        recorder.push({
          kind: 'event',
          atMs: atMs(),
          channel: 'gameStatusUpdate',
          args: toRecorded([payload]) as unknown[]
        })
      })
      let onConnectivity: (status: string) => void = () => undefined
      const aborts = {
        has: (id: string) => (scenario.controllers ?? []).includes(id),
        call: (id: string) => {
          recorder.push({ kind: 'abort', atMs: atMs(), appName: id })
        },
        abortAll: () => {
          recorder.push({ kind: 'abortAll', atMs: atMs() })
        }
      }
      const inHome = (...parts: string[]) => join(home, ...parts)
      const queue = createDownloadQueue({
        stores: { downloadManager: stores.downloadManager, steam: {} },
        managers: {
          library: {
            legendary: manager('legendary'),
            gog: manager('gog'),
            nile: manager('nile'),
            sideload: manager('sideload'),
            steam: manager('steam')
          }
        },
        onlineMonitor: {
          isOnline: () => online,
          onConnectivityChange: (listener: (status: string) => void) => {
            onConnectivity = listener
          }
        },
        appRuntime,
        aborts,
        sendFrontendMessage: (channel: string, ...args: unknown[]) => {
          recorder.push(
            channel === 'showDialog'
              ? {
                  kind: 'dialog',
                  atMs: atMs(),
                  args: toRecorded(args) as unknown[]
                }
              : {
                  kind: 'emit',
                  atMs: atMs(),
                  channel,
                  args: toRecorded(args) as unknown[]
                }
          )
          return true
        },
        notifications: {
          show: (content: { title: string; body: string }) => {
            recorder.push({
              kind: 'notify',
              atMs: atMs(),
              title: content.title,
              body: content.body
            })
          }
        },
        requestRustInvoke: (channel: string, args: unknown[]) => {
          recorder.push({
            kind: 'rust',
            atMs: atMs(),
            channel,
            args: toRecorded(args) as unknown[]
          })
          const answers = rustAnswers[channel]
          if (!answers || answers.length === 0) {
            unscripted.push(channel)
            return Promise.reject(
              new Error(`unscripted rust channel: ${channel}`)
            )
          }
          const answer = answers.length > 1 ? answers.shift()! : answers[0]!
          return 'reject' in answer
            ? Promise.reject(scriptedError(answer.reject))
            : Promise.resolve(toReal(answer.resolve))
        },
        appState: {
          raiseMainWindowForInAppDialog: () => {
            recorder.push({ kind: 'raiseWindow', atMs: atMs() })
          }
        },
        dialogs: {},
        config: {
          getSettings: () => ({
            defaultInstallPath: inHome('Games', 'GameLib'),
            sharedWinePrefix: ''
          })
        },
        steamSession: {},
        steamBottle: {},
        paths: {
          userHome: home,
          userData,
          appFolder: inHome('appFolder'),
          toolsPath: inHome('tools'),
          gamesConfigPath: inHome('appFolder', 'GamesConfig'),
          fixesPath: inHome('appFolder', 'fixes'),
          heroicInstallPath: inHome('Games', 'GameLib'),
          defaultWinePrefixDir: inHome('Games', 'Prefixes'),
          defaultWinePrefix: inHome('Games', 'Prefixes', 'default'),
          sharedWinePrefix: inHome('Games', 'Prefixes', 'shared')
        }
      } as never)
      queue.start()
      return {
        queue,
        aborts,
        appRuntime,
        connectivity: (status: string) => onConnectivity(status)
      }
    }

    let proc = boot()

    /** The synchronous part of one step. */
    const apply = (step: QueueStep): unknown => {
      switch (step.do) {
        case 'enqueue':
          void proc.queue.addToQueue(toReal(step.element) as DMQueueElement)
          return undefined
        case 'remove':
          proc.queue.removeFromQueue(step.appName)
          return undefined
        case 'pause':
          proc.queue.pauseCurrentDownload()
          return undefined
        case 'resume':
          proc.queue.resumeCurrentDownload()
          return undefined
        case 'cancel':
          proc.queue.cancelCurrentDownload({
            removeDownloaded: step.removeDownloaded
          })
          return undefined
        case 'startup':
          void proc.queue.initQueue(true)
          return undefined
        case 'online':
          online = step.value
          proc.connectivity(step.value ? 'online' : 'offline')
          return undefined
        case 'advance':
          env.advance(step.ms)
          return undefined
        case 'progress':
          proc.appRuntime.events.emit(`progressUpdate-${step.appName}`, {
            appName: step.appName,
            status: 'installing',
            progress: step.payload
          } as unknown as GameStatus)
          return undefined
        case 'awaiting':
          proc.appRuntime.events.emit(
            `installAwaitingUser-${step.appName}`,
            step.value
          )
          return undefined
        case 'settle': {
          const index = pending.findIndex(
            (call) => call.appName === step.appName
          )
          if (index < 0) {
            throw new Error(`no pending runner call to settle: ${step.appName}`)
          }
          const call = pending.splice(index, 1)[0]!
          if ('resolve' in step.result) {
            call.resolve(toReal(step.result.resolve))
          } else {
            const { message, isTimeout } = step.result.reject
            call.reject(
              Object.assign(
                scriptedError(message),
                isTimeout ? { isTimeout } : {}
              )
            )
          }
          return undefined
        }
        case 'info':
          return toRecorded(proc.queue.getQueueInformation())
        case 'quit': {
          // What the TS app did at stdin EOF while it owned the queue: pause a running
          // queue, then abort everything.
          if (proc.queue.isRunning()) proc.queue.pauseCurrentDownload()
          const input = new EventEmitter()
          releaseOnStdinEof(input as unknown as Readable, {
            outboundHttp: {
              markShuttingDown: () => undefined,
              destroyAll: () => ({ destroyed: 0, hosts: [] })
            },
            aborts: proc.aborts
          })
          input.emit('end')
          return undefined
        }
        case 'restart':
          proc = boot()
          return undefined
        case 'burst':
          for (const inner of step.steps) apply(inner)
          return undefined
      }
    }

    const tBefore = i18next.t
    const target = i18next as { t: typeof i18next.t }
    target.t = t
    const steps: QueueStepRecord[] = []
    try {
      await flushMicrotasks()
      recorder.drainLogs()
      recorder.effects.splice(0)
      for (const step of scenario.steps) {
        const result = apply(step)
        await flushMicrotasks()
        if (step.do === 'cancel' && step.awaitRemoved) {
          await waitUntilGone(join(home, step.awaitRemoved))
        }
        recorder.drainLogs()
        for (const relative of [...watched].sort()) {
          if (existsSync(join(home, relative))) continue
          watched.delete(relative)
          recorder.effects.push({
            kind: 'fileRemoved',
            atMs: atMs(),
            path: `{home}/${relative}`
          })
        }
        const effects = recorder.effects
          .splice(0)
          // The sidecar's own EOF lines are not the queue's.
          .filter(
            (effect) =>
              !(effect.kind === 'log' && effect.text.includes('[sidecar]'))
          )
          .map((effect) =>
            effect.kind === 'log'
              ? { ...effect, text: toRecorded(effect.text) as string }
              : effect
          )
        steps.push({
          effects,
          ...(step.do === 'info' ? { result } : {})
        })
      }
    } finally {
      target.t = tBefore
    }
    if (unscripted.length > 0) {
      throw new Error(`unscripted rust channels: ${unscripted.join(', ')}`)
    }
    return {
      steps,
      file: existsSync(file)
        ? toRecorded(JSON.parse(readFileSync(file, 'utf8')))
        : null,
      pending: pending.map(
        (call) => `${call.op}:${call.runner}:${call.appName}`
      )
    }
  })
}

const structuredCloneJson = <T>(value: T): T =>
  JSON.parse(JSON.stringify(value)) as T

/** Waits, in real time and bounded, for a real `rm` to have removed `path`. */
async function waitUntilGone(path: string): Promise<void> {
  // `Date` and `setTimeout` are fake here; `performance` and `setImmediate` are not.
  const deadline = performance.now() + 5000
  while (existsSync(path)) {
    if (performance.now() > deadline) {
      throw new Error(`fixture path was never removed: ${path}`)
    }
    await flushMicrotasks()
  }
  await flushMicrotasks()
}
