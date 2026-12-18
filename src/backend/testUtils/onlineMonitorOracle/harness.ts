/**
 * The recorder for the Phase 98 connectivity goldens (98-04).
 *
 * An oracle test drives the REAL `createOnlineMonitor` (`backend/online_monitor.ts`) over a fake clock, a scripted
 * `head` (each probe request is answered, failed or left pending by the case) and a scripted `freshOfflineCheck`, and
 * records what it did as a golden under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/connectivity/<case>.json`. The Rust state machine
 * (`gamelib_app::connectivity::Monitor`) is held to those bytes by `tests/golden_connectivity.rs`. No expected value is
 * typed by hand: `GAMELIB_WRITE_CONNECTIVITY_GOLDEN=1` writes the goldens from the TypeScript (write mode exists in the
 * TS oracle only), and the default mode compares against them, so a hand edit of a golden fails the compare run.
 * `deltas.json` is written by a person: it names a deliberate Rust difference with its reason.
 *
 * Fixture layout (the shape of the steamLibOracle family, without a fake HOME: this monitor reads no file and spawns
 * nothing, so there is no profile to isolate):
 *   golden/connectivity/<case>.json   `{ description, watch, epoch, steps: [{ input, publishes, statusChanges, logs, rounds,
 *                                       freshChecksStarted, retryTimerPending, reply }] }`
 *   golden/connectivity/MANIFEST.json `{ count, floor }`
 *   golden/connectivity/deltas.json   case id -> a documented Rust-side difference
 *
 * A step's `input` is one thing that happens to the monitor: the shell's start, a renderer message, a probe request
 * answered or failed, a countdown or watch beat, a fresh check settling. Time is virtual: the fake clock moves only on a
 * `retry-tick` (one second) or a `watch-tick` (to the next 15 s beat), and `Date` is pinned to the clock so a probe's
 * elapsed milliseconds are the ones the case names. Log lines are read from the real logger through a bound transport,
 * so nothing is mocked at module level; the harness spawns nothing.
 */
import { join } from 'path'
import { bindLogTransport, flushLogForwarder, LogPrefix } from 'backend/logger'
import { createOnlineMonitor } from 'backend/online_monitor'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import { createFakeClock } from 'backend/testUtils/fakeClock'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import type { LogFrame } from 'common/types/sidecarTransport'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'connectivity'

/** The instant the pinned `Date` starts at; every probe's elapsed time is measured from it. */
const PINNED_NOW_MS = Date.UTC(2026, 11, 18, 12, 0, 0)

/** The offline watch interval of `online_monitor.ts` (15 s). */
const WATCH_MS = 15_000

/** The four probe hosts, in the order `PROBE_URLS` lists them. */
export const PROBE_HOSTS = [
  'github.com',
  'store.epicgames.com',
  'gog.com',
  'cloudflare-dns.com'
] as const

/** The one epoch every case's monitor carries. */
const EPOCH = 'epoch-golden'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

/** `GAMELIB_WRITE_CONNECTIVITY_GOLDEN=1` writes the goldens, anything else compares. */
function connectivityGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_CONNECTIVITY_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

interface ProbeFailureInput {
  host: string
  /** The error code the scripted request rejects with (the log line prints it). */
  reason: string
  elapsedMs: number
}

/** One thing that happens to the monitor. */
export type ConnectivityInput =
  /** `monitor.start()`. */
  | { kind: 'start' }
  /** The renderer pulls `get-connectivity-status`; the step's `reply` is what the handler answered. */
  | { kind: 'get-status' }
  /** The renderer's `connectivity-changed` message. `status` is any string, as the TS accepts it. */
  | { kind: 'renderer-status'; status: string }
  /** The renderer's `set-connectivity-online` message. */
  | { kind: 'renderer-online' }
  /** `monitor.recheckConnectivity(reason, finding)`. */
  | { kind: 'recheck'; reason: string; finding: string }
  /** `host` of probe round `round` (1-based, in start order) answers with `statusCode` after `elapsedMs`. */
  | {
      kind: 'probe-answered'
      round: number
      host: string
      statusCode: number
      elapsedMs: number
    }
  /** Every host of round `round` fails, listed in `PROBE_HOSTS` order. */
  | { kind: 'probe-failed'; round: number; failures: ProbeFailureInput[] }
  /** One second passes: the countdown timer (the only timer pending) fires. */
  | { kind: 'retry-tick' }
  /** The clock moves to the next 15 s beat of the offline watch. */
  | { kind: 'watch-tick' }
  /** The pending fresh offline check settles with `offline`. */
  | { kind: 'fresh-check-done'; offline: boolean }
  /** The pending fresh offline check rejects; the logged text is `error` (the TS logs the error's stack). */
  | { kind: 'fresh-check-failed'; error: string }

export interface ConnectivityCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  /** Builds the monitor with a `freshOfflineCheck`, which arms the 15 s watch at `start()`. */
  watch?: boolean
  steps: ConnectivityInput[]
}

interface RecordedPush {
  status: string
  retryIn: number
  epoch: string
  seq: number
}

interface RecordedLog {
  level: 'info' | 'error'
  line: string
}

/** One recorded step of a golden. */
interface RecordedStep {
  input: ConnectivityInput
  publishes: RecordedPush[]
  statusChanges: string[]
  logs: RecordedLog[]
  /** Probe rounds started and aborted during the step. */
  rounds: { started: number; aborted: number }
  freshChecksStarted: number
  /** Whether the countdown timer is pending after the step. */
  retryTimerPending: boolean
  /** The `get-connectivity-status` answer, or null for any other step. */
  reply: RecordedPush | null
}

interface ConnectivityGolden {
  description: string
  watch: boolean
  epoch: string
  steps: RecordedStep[]
}

/** Fakes `Date` and nothing else: timers and `setImmediate` stay real so settled promises can run. */
function pinDate(nowMs: number): () => void {
  jest.useFakeTimers({
    now: nowMs,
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
  return () => jest.useRealTimers()
}

/** The general-log frames the logger hands the bound transport, drained by `drainConnectionLogs`. */
const frames: LogFrame[] = []
let transportBound = false

function bindCaptureTransport(): void {
  if (transportBound) return
  transportBound = true
  bindLogTransport({
    send(frame, onWritten) {
      frames.push(frame)
      onWritten()
      return true
    },
    onReady() {
      // Never backed up.
    }
  })
}

async function drainConnectionLogs(): Promise<RecordedLog[]> {
  await flushLogForwarder()
  const logs: RecordedLog[] = []
  for (const frame of frames.splice(0)) {
    for (const batch of frame.batch) {
      for (const entry of batch.entries) {
        if (!('line' in entry)) continue
        if (entry.line.prefix !== LogPrefix.Connection) continue
        logs.push({
          level: entry.line.level === 'ERROR' ? 'error' : 'info',
          line: entry.line.msg
        })
      }
    }
  }
  return logs
}

interface Ping {
  host: string
  signal: AbortSignal
  /** `Date.now()` when the request started: an answer's elapsed time is added to it. */
  startedAt: number
  answer: (status: number) => void
  fail: (code: string) => void
}

/** Lets settled probe promises run their continuations (real microtasks, fake clock). */
const flush = () => new Promise<void>((resolve) => setImmediate(resolve))

/** Runs one case on a fresh monitor and returns the golden it records. */
export async function runConnectivityCase(
  testCase: ConnectivityCase
): Promise<ConnectivityGolden> {
  bindCaptureTransport()
  const watch = testCase.watch === true
  const restoreDate = pinDate(PINNED_NOW_MS)
  try {
    const clock = createFakeClock(0)
    const ipc = createIpcRegistry()
    const pushed: RecordedPush[] = []
    const changes: string[] = []
    // Four requests per round, in start order: round n is pings [4(n-1), 4n).
    const pings: Ping[] = []
    const freshChecks: Array<{
      resolve: (value: { offline: boolean }) => void
      reject: (error: unknown) => void
    }> = []
    let freshChecksStarted = 0
    // The watch interval is armed by `start()`: until then no timer is pending, and after it one always is.
    let started = false

    const monitor = createOnlineMonitor({
      clock,
      ipc,
      push: (_channel, payload) => pushed.push({ ...payload }),
      head: (url, opts) =>
        new Promise((resolve, reject) => {
          const host = new URL(url).host
          opts.signal.addEventListener('abort', () =>
            reject(
              Object.assign(new Error('canceled'), { code: 'ERR_CANCELED' })
            )
          )
          pings.push({
            host,
            signal: opts.signal,
            startedAt: Date.now(),
            answer: (status) => resolve({ status }),
            fail: (code) => reject(Object.assign(new Error(code), { code }))
          })
        }),
      newEpoch: () => EPOCH,
      freshOfflineCheck: watch
        ? () =>
            new Promise<{ offline: boolean }>((resolve, reject) => {
              freshChecksStarted += 1
              freshChecks.push({ resolve, reject })
            })
        : undefined
    })
    monitor.onConnectivityChange((status) => changes.push(status))

    const roundCount = () => Math.ceil(pings.length / 4)
    const roundPings = (round: number): Ping[] =>
      pings.slice((round - 1) * 4, round * 4)
    const abortedRounds = () =>
      Array.from({ length: roundCount() }, (_, i) =>
        roundPings(i + 1).every((ping) => ping.signal.aborted)
      ).filter(Boolean).length
    const retryTimerPending = () =>
      clock.pendingCount() - (watch && started ? 1 : 0) > 0

    const pingOf = (round: number, host: string): Ping => {
      const ping = roundPings(round).find(
        (candidate) => candidate.host === host
      )
      if (!ping)
        throw new Error(`no probe request of round ${round} to ${host}`)
      return ping
    }
    const listenerFor = (channel: string) => {
      const listener = ipc.getListeners(channel)[0]
      if (!listener) throw new Error(`no listener registered for ${channel}`)
      return listener as (event: unknown, ...args: unknown[]) => void
    }

    const steps: RecordedStep[] = []
    for (const input of testCase.steps) {
      const pushesBefore = pushed.length
      const changesBefore = changes.length
      const startedBefore = roundCount()
      const abortedBefore = abortedRounds()
      const checksBefore = freshChecksStarted
      let reply: RecordedPush | null = null
      jest.setSystemTime(PINNED_NOW_MS + clock.now())

      switch (input.kind) {
        case 'start':
          monitor.start()
          started = true
          break
        case 'get-status': {
          const handler = ipc.getHandler('get-connectivity-status')
          if (!handler)
            throw new Error('get-connectivity-status not registered')
          reply = (handler as () => RecordedPush)()
          break
        }
        case 'renderer-status':
          listenerFor('connectivity-changed')({}, input.status)
          break
        case 'renderer-online':
          listenerFor('set-connectivity-online')({})
          break
        case 'recheck':
          monitor.recheckConnectivity(input.reason, input.finding)
          break
        case 'probe-answered': {
          const ping = pingOf(input.round, input.host)
          jest.setSystemTime(ping.startedAt + input.elapsedMs)
          ping.answer(input.statusCode)
          // The request's own handler reads `Date` when it runs, so let it run before the next change.
          await flush()
          break
        }
        case 'probe-failed': {
          const hosts = input.failures.map((failure) => failure.host)
          if (hosts.join() !== PROBE_HOSTS.join()) {
            throw new Error(
              `a failed round lists every host in PROBE_URLS order, got ${hosts.join()}`
            )
          }
          for (const failure of input.failures) {
            const ping = pingOf(input.round, failure.host)
            jest.setSystemTime(ping.startedAt + failure.elapsedMs)
            ping.fail(failure.reason)
            await flush()
          }
          break
        }
        case 'retry-tick':
          if (!retryTimerPending()) {
            throw new Error('retry-tick: no countdown timer is pending')
          }
          clock.advance(1000)
          break
        case 'watch-tick':
          if (!watch) throw new Error('watch-tick: the case has no watch')
          if (retryTimerPending()) {
            throw new Error(
              'watch-tick: a countdown timer is pending and would fire with it'
            )
          }
          clock.advance(WATCH_MS - (clock.now() % WATCH_MS))
          break
        case 'fresh-check-done': {
          const check = freshChecks.shift()
          if (!check) throw new Error('fresh-check-done: no check is pending')
          check.resolve({ offline: input.offline })
          break
        }
        case 'fresh-check-failed': {
          const check = freshChecks.shift()
          if (!check) throw new Error('fresh-check-failed: no check is pending')
          check.reject(
            Object.assign(new Error(input.error), { stack: input.error })
          )
          break
        }
      }

      await flush()
      const logs = await drainConnectionLogs()
      steps.push({
        input,
        publishes: pushed.slice(pushesBefore),
        statusChanges: changes.slice(changesBefore),
        logs,
        rounds: {
          started: roundCount() - startedBefore,
          aborted: abortedRounds() - abortedBefore
        },
        freshChecksStarted: freshChecksStarted - checksBefore,
        retryTimerPending: retryTimerPending(),
        reply
      })
    }
    return {
      description: testCase.description,
      watch,
      epoch: EPOCH,
      steps
    }
  } finally {
    restoreDate()
  }
}

/** Write mode records the golden; compare mode asserts the committed text equals what the TypeScript does now. */
export function writeOrCompareConnectivityGolden(
  id: string,
  golden: ConnectivityGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, {
    root: FIXTURES_ROOT,
    mode: connectivityGoldenMode()
  })
}

/** Write mode: records `{ count, floor }` and drops goldens no case produces. Compare mode does nothing. */
export function syncConnectivityManifest(
  caseIds: readonly string[],
  defaultFloor: number
): void {
  syncManifest(FAMILY, caseIds, defaultFloor, {
    root: FIXTURES_ROOT,
    mode: connectivityGoldenMode()
  })
}

/** The vacuous-pass guard: the case list is at or above `minFloor` and the folder holds one golden per case. */
export function assertConnectivityManifest(
  caseIds: readonly string[],
  minFloor: number
): void {
  assertManifest(FAMILY, caseIds, minFloor, {
    root: FIXTURES_ROOT,
    mode: connectivityGoldenMode()
  })
}
