/**
 * The Steam install progress oracle (Phase 90.1, D-14, D-15, Pitfall 1): the golden/progress family,
 * recorded from the TypeScript before the Rust `progress.rs` port (90.1-11, 90.1-13).
 *
 * Each case drives one real `createProgressBridge` (`depotRust/progressBridge.ts`) with a sequence of
 * Rust `JobEvent`s, one step per event:
 *  - step 0, op `createProgressBridge`, input `{ appName, runner, opts }`: the bridge the events feed.
 *  - steps 1..n, op `onEvent`, input the `JobEvent` as the Rust job sends it, `atMs` the time the
 *    event arrived (the bridge's clock). `result` is `{ logs }`, the `backend/logger` lines the event
 *    produced (`warning` and `hostSummary` only log).
 *
 * `emits` are the renderer payloads (`gameStatusUpdate`, `progressUpdate`) exactly as `utils.ts`
 * sends them. `bus` holds the `progressUpdate-<appName>` sidecar-bus events only: they are what keep
 * the 8-minute stall watchdog alive (`installStallWatchdog.ts`), and the Rust progress frame
 * reproduces them one for one. `sendGameStatusUpdate` also mirrors each `gameStatusUpdate` onto the
 * bus, but nothing on the bus consumes it (90.1-RESEARCH A4, measured), so the recorder drops those
 * mirrors and the test asserts each dropped one equals a `gameStatusUpdate` emit. Every case asserts
 * that its `bus` count equals its `progressUpdate` emit count (Pitfall 1).
 *
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares. Nothing is mocked at module
 * level; the logger is spied, the clock is the harness's pinned `Date`.
 */
import type { StatusUpdateDeps } from 'backend/appRuntime'
import { createProgressBridge } from 'backend/storeManagers/steam/depotRust/progressBridge'
import type { RustJobEvent } from 'backend/storeManagers/steam/depotRust/types'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type RecordedBus,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import { spyLogs, type LogLine } from './oracleCommon'

const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const PROGRESS_FLOOR = 12

const FAMILY = 'progress'

const MIB = 1024 * 1024

// ---------------------------------------------------------------------------------------------
// Event builders
// ---------------------------------------------------------------------------------------------

/** The body of a `JobEvent` without its `{ jobId, seq }` envelope. */
type EventBody = RustJobEvent extends infer E
  ? E extends RustJobEvent
    ? Omit<E, 'jobId' | 'seq'>
    : never
  : never

/** One event of a case: the body and the time it arrives, ms after the pinned now. */
interface TimedEvent {
  atMs: number
  body: EventBody
}

const planned = (totalBytes: number): EventBody => ({
  kind: 'planned',
  totalBytes,
  totalFiles: 3,
  depots: [{ depotId: '101', gid: '9000000000000000001', size: totalBytes }]
})

const progress = (
  doneBytes: number,
  netBytes: number,
  totalBytes: number,
  elapsedMs: number
): EventBody => ({
  kind: 'progress',
  doneBytes,
  netBytes,
  totalBytes,
  filesDone: 0,
  filesTotal: 3,
  host: 'cache1.steamcontent.example',
  elapsedMs
})

const at = (atMs: number, body: EventBody): TimedEvent => ({ atMs, body })

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface ProgressCase {
  id: string
  tag: GateTag
  appName: string
  opts: { update?: boolean; repair?: boolean }
  events: TimedEvent[]
}

const TOTAL = 200 * MIB

const CASES: ProgressCase[] = [
  // The tracer: one install run crossing the percent throttle and the time throttle, with a stage,
  // a warning and a host summary between the progress events, ending at 100%.
  {
    id: 'progress--install-sequence',
    tag: 'refresh-during-install',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(TOTAL)),
      at(0, progress(0, 0, TOTAL, 0)),
      // 0.5% and 100 ms after the first emit: under both throttles, no emit.
      at(100, progress(1 * MIB, 1 * MIB, TOTAL, 100)),
      // 2% after the last emit, 200 ms: the percent throttle lets it through.
      at(200, progress(4 * MIB, 4 * MIB + 4096, TOTAL, 200)),
      at(300, { kind: 'stage', stage: 'delta_committing' }),
      at(400, {
        kind: 'warning',
        message: 'cdn host cache2 slow, rotating',
        count: 3
      }),
      // 0.5% but 700 ms after the last emit: the time throttle lets it through.
      at(900, progress(5 * MIB, 5 * MIB + 8192, TOTAL, 900)),
      at(1000, {
        kind: 'hostSummary',
        hosts: [
          { host: 'cache1', bytes: 3 * MIB, chunks: 3, failures: 0 },
          { host: 'cache2', bytes: 1 * MIB, chunks: 1, failures: 4 },
          { host: 'cache3', bytes: 1 * MIB, chunks: 1, failures: 1 },
          { host: 'cache4', bytes: 0, chunks: 0, failures: 2 }
        ]
      }),
      // The final event: every byte done.
      at(2000, progress(TOTAL, TOTAL + 65536, TOTAL, 2000))
    ]
  },

  // The update run (Phase 74 D-10, WR-07): the planning context, cleared to a plain `updating` on
  // `planned`, transfer progress (still `installing`), then the committing context.
  {
    id: 'progress--update-sequence',
    tag: 'update-badge',
    appName: '100',
    opts: { update: true },
    events: [
      at(0, { kind: 'stage', stage: 'delta_planning' }),
      at(50, planned(64 * MIB)),
      at(100, progress(0, 0, 64 * MIB, 50)),
      at(700, progress(16 * MIB, 8 * MIB, 64 * MIB, 650)),
      at(1500, progress(64 * MIB, 20 * MIB, 64 * MIB, 1450)),
      at(1600, { kind: 'stage', stage: 'delta_committing' })
    ]
  },

  // The repair run (quick 261120-p2j, bridge Verify): `repairing` on `planned` and on every
  // progress payload, never `installing` or `updating`.
  {
    id: 'progress--repair-sequence',
    tag: 'none',
    appName: '730',
    opts: { repair: true },
    events: [
      at(0, planned(10 * MIB)),
      at(10, progress(0, 0, 10 * MIB, 0)),
      at(400, progress(5 * MIB, 0, 10 * MIB, 390)),
      at(900, progress(10 * MIB, 1 * MIB, 10 * MIB, 890))
    ]
  },

  // `repair` wins over `update` when a caller passes both.
  {
    id: 'progress--repair-wins-over-update',
    tag: 'none',
    appName: '100',
    opts: { update: true, repair: true },
    events: [
      at(0, planned(10 * MIB)),
      at(0, progress(1 * MIB, 1 * MIB, 10 * MIB, 0)),
      at(300, { kind: 'stage', stage: 'delta_planning' })
    ]
  },

  // No timers in the bridge: the Rust heartbeat re-sends unchanged counters, and the payload goes
  // out again once the time throttle has passed, with both speeds at 0.
  {
    id: 'progress--unchanged-counter-resend',
    tag: 'refresh-during-install',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(TOTAL)),
      at(0, progress(10 * MIB, 10 * MIB, TOTAL, 0)),
      at(200, progress(10 * MIB, 10 * MIB, TOTAL, 200)),
      at(499, progress(10 * MIB, 10 * MIB, TOTAL, 499)),
      at(500, progress(10 * MIB, 10 * MIB, TOTAL, 500)),
      at(1100, progress(10 * MIB, 10 * MIB, TOTAL, 1100)),
      at(1150, progress(10 * MIB, 10 * MIB, TOTAL, 1150))
    ]
  },

  // `percent` is capped at 100 when done passes the total, and the ETA is empty with nothing left.
  {
    id: 'progress--percent-cap',
    tag: 'none',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(100 * MIB)),
      at(0, progress(0, 0, 0, 0)),
      at(600, progress(99 * MIB, 99 * MIB, 0, 600)),
      at(1200, progress(120 * MIB, 121 * MIB, 0, 1200))
    ]
  },

  // The rolling rate and the ETA over a varied byte stream: a fast window, a slow one, a window
  // with no network bytes (disk only), a percent-forced emit 20 ms after the last one (under the
  // 50 ms rate window, so both speeds are reused), and a stall.
  {
    id: 'progress--rate-and-eta-varied',
    tag: 'refresh-during-install',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(1000 * MIB)),
      at(0, progress(0, 0, 1000 * MIB, 0)),
      at(1000, progress(50 * MIB, 52 * MIB, 1000 * MIB, 1000)),
      at(3000, progress(60 * MIB, 62 * MIB, 1000 * MIB, 3000)),
      at(3600, progress(70 * MIB, 62 * MIB, 1000 * MIB, 3600)),
      at(3620, progress(90 * MIB, 63 * MIB, 1000 * MIB, 3620)),
      at(4500, progress(90 * MIB, 63 * MIB, 1000 * MIB, 4500)),
      at(5000, progress(91 * MIB, 64 * MIB, 1000 * MIB, 5000)),
      at(65000, progress(95 * MIB, 68 * MIB, 1000 * MIB, 65000))
    ]
  },

  // A long, slow download: the ETA crosses an hour (`HH:MM:SS`).
  {
    id: 'progress--eta-over-an-hour',
    tag: 'none',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(50000 * MIB)),
      at(0, progress(0, 0, 50000 * MIB, 0)),
      at(10000, progress(40 * MIB, 40 * MIB, 50000 * MIB, 10000)),
      at(20000, progress(85 * MIB, 85 * MIB, 50000 * MIB, 20000))
    ]
  },

  // No total at all (no `planned`, progress totals 0): percent 0, no percent throttle, only time.
  {
    id: 'progress--zero-total',
    tag: 'none',
    appName: '100',
    opts: {},
    events: [
      at(0, progress(0, 0, 0, 0)),
      at(100, progress(5 * MIB, 5 * MIB, 0, 100)),
      at(600, progress(6 * MIB, 6 * MIB, 0, 600))
    ]
  },

  // A progress event's own non-zero total replaces the planned one; a zero keeps the last.
  {
    id: 'progress--progress-total-overrides-planned',
    tag: 'none',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(100 * MIB)),
      at(0, progress(10 * MIB, 10 * MIB, 0, 0)),
      at(600, progress(20 * MIB, 20 * MIB, 50 * MIB, 600)),
      at(1200, progress(30 * MIB, 30 * MIB, 0, 1200))
    ]
  },

  // Two progress events in the first event's millisecond both go out (`t === tStart` bypasses
  // the throttle), and bytes that go backwards give a 0 rate, never a negative one.
  {
    id: 'progress--first-ms-and-bytes-backwards',
    tag: 'none',
    appName: '100',
    opts: {},
    events: [
      at(0, planned(TOTAL)),
      at(0, progress(1 * MIB, 1 * MIB, TOTAL, 0)),
      at(0, progress(1 * MIB + 10, 1 * MIB + 10, TOTAL, 0)),
      at(600, progress(30 * MIB, 30 * MIB, TOTAL, 600)),
      at(1200, progress(2 * MIB, 2 * MIB, TOTAL, 1200))
    ]
  },

  // The log-only events: a warning seen once (no `(xN)`), and a host summary with fewer than three
  // hosts and a failure tie (the sort is stable, so the input order breaks the tie).
  {
    id: 'progress--log-only-events',
    tag: 'none',
    appName: '100',
    opts: {},
    events: [
      at(0, { kind: 'warning', message: 'manifest retry', count: 1 }),
      at(10, {
        kind: 'hostSummary',
        hosts: [
          { host: 'b', bytes: 10, chunks: 2, failures: 1 },
          { host: 'a', bytes: 20, chunks: 4, failures: 1 }
        ]
      }),
      at(20, { kind: 'hostSummary', hosts: [] })
    ]
  }
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

const progressBus = (appName: string) => `progressUpdate-${appName}`

/**
 * Keeps the `progressUpdate-<appName>` bus events of a step and returns the dropped ones, which must
 * each be a `gameStatusUpdate` mirror of a `gameStatusUpdate` emit of the same step.
 */
function keepProgressBus(step: GoldenStep, appName: string): RecordedBus[] {
  const dropped = step.bus.filter((b) => b.event !== progressBus(appName))
  step.bus = step.bus.filter((b) => b.event === progressBus(appName))
  return dropped
}

function runCase(p: SteamInstallOracleProfile, c: ProgressCase): GoldenStep[] {
  const logs: LogLine[] = []
  let stepIndex = 0
  const restoreLogs = spyLogs(logs, () => stepIndex, ['info', 'warning'])
  try {
    const deps = {
      sendFrontendMessage: (channel: string, ...args: unknown[]) =>
        p.sendFrontendMessage(channel, ...args),
      appRuntime: { events: p.events }
    } as unknown as StatusUpdateDeps
    const runner = 'steam' as const
    const bridge = createProgressBridge(
      deps,
      c.appName,
      runner,
      () => Date.now(),
      c.opts
    )
    const steps: GoldenStep[] = [
      recordStep(
        p,
        'createProgressBridge',
        { appName: c.appName, runner, opts: c.opts },
        null
      )
    ]
    let seq = 0
    for (const e of c.events) {
      stepIndex = steps.length
      if (e.atMs < p.atMs()) {
        throw new Error(`${c.id}: event at ${e.atMs} ms goes back in time`)
      }
      p.advance(e.atMs - p.atMs())
      const event = {
        jobId: `job-${c.appName}`,
        seq,
        ...e.body
      } as RustJobEvent
      seq += 1
      bridge.onEvent(event)
      const stepLogs = logs
        .filter((l) => l.step === stepIndex)
        .map(({ level, prefix, text }) => ({ level, prefix, text }))
      steps.push(recordStep(p, 'onEvent', event, { logs: stepLogs }))
    }
    for (const step of steps) {
      const dropped = keepProgressBus(step, c.appName)
      const statusEmits = step.emits
        .filter((m) => m.channel === 'gameStatusUpdate')
        .map((m) => m.args[0])
      expect(dropped).toEqual(
        statusEmits.map((payload) => ({ event: 'gameStatusUpdate', payload }))
      )
    }
    return steps
  } finally {
    restoreLogs()
  }
}

afterEach(() => {
  jest.restoreAllMocks()
})

describe(`steam install oracle: ${FAMILY}`, () => {
  const caseIds = CASES.map((c) => c.id)
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile((p) => {
        const steps = runCase(p, c)

        // Pitfall 1: one bus event per progressUpdate emit, with the same payload.
        const progressEmits = steps.flatMap((s) =>
          s.emits.filter((m) => m.channel === 'progressUpdate')
        )
        const bus = steps.flatMap((s) => s.bus)
        expect(bus).toHaveLength(progressEmits.length)
        expect(bus.map((b) => b.payload)).toEqual(
          progressEmits.map((m) => m.args[0])
        )

        writeOrCompareGolden(
          FAMILY,
          c.id,
          goldenCase(p, { family: FAMILY, case: c.id, tag: c.tag, steps }),
          MODE
        )
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, caseIds, PROGRESS_FLOOR, MODE)
    assertManifest(FAMILY, caseIds, PROGRESS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, PROGRESS_FLOOR)
  })
})
