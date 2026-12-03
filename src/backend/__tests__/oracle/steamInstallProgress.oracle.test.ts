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
export const PROGRESS_FLOOR = 1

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
