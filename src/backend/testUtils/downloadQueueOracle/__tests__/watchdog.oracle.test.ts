/**
 * The `watchdog` golden family (93-01, D-05, D-06, D-07, D-11): what the real TypeScript
 * `withStallTimeout` does for each scenario. Recorded with `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1`,
 * compared otherwise.
 */
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  ensureDeltas,
  goldenOptions,
  goldenRoot,
  runWatchdogScenario,
  watchdogScenario,
  type Effect,
  type WatchdogScenario
} from '../harness'

const FAMILY = 'watchdog'
const OPTIONS = goldenOptions()

const APP = 'app1'
const WINDOW = 8 * 60 * 1000
const MINUTE = 60 * 1000

const progress = (percent: number, bytes: string) =>
  ({ do: 'progress', appName: APP, percent, bytes }) as const
const advance = (ms: number) => ({ do: 'advance', ms }) as const
const awaiting = (value: boolean) =>
  ({ do: 'awaiting', appName: APP, value }) as const
const controller = { do: 'controller', present: true } as const

/** Waits out a full window: nothing may happen 1 ms short of it, the trip lands on it. */
const fullWindow = [advance(WINDOW - 1), advance(1)]
const RUNNERS = ['legendary', 'gog', 'nile', 'sideload', 'steam'] as const

const CASES: Record<string, WatchdogScenario> = {
  trip_with_controller: watchdogScenario([
    controller,
    progress(1, '1 MiB'),
    ...fullWindow
  ]),
  trip_without_controller: watchdogScenario([
    progress(1, '1 MiB'),
    ...fullWindow
  ]),
  // A runner that never reports progress: the window armed at call time is a fixed ceiling.
  no_progress_fixed_ceiling: watchdogScenario([...fullWindow]),
  // lastPercent starts at -1, so a first report of 0 is an advance.
  first_percent_zero_rearms: watchdogScenario([
    advance(7 * MINUTE),
    { do: 'progress', appName: APP, percent: 0 },
    ...fullWindow
  ]),
  // Neither percent nor bytes in the payload: not an advance.
  empty_progress_no_rearm: watchdogScenario([
    advance(7 * MINUTE),
    { do: 'progress', appName: APP },
    advance(MINUTE - 1),
    advance(1)
  ]),
  advance_percent_rearms: watchdogScenario([
    progress(1, '1 MiB'),
    advance(7 * MINUTE),
    progress(2, '1 MiB'),
    ...fullWindow
  ]),
  bytes_change_rearms: watchdogScenario([
    progress(1, '1 MiB'),
    advance(7 * MINUTE),
    progress(1, '2 MiB'),
    ...fullWindow
  ]),
  // The changed bytes make the lower report an advance, which overwrites lastPercent with 10.
  // The last report (11, same bytes) only re-arms because of that: it is below the earlier 50.
  lower_percent_changed_bytes: watchdogScenario([
    progress(50, '1 MiB'),
    advance(7 * MINUTE),
    progress(10, '2 MiB'),
    advance(7 * MINUTE),
    progress(11, '2 MiB'),
    ...fullWindow
  ]),
  lower_percent_same_bytes_no_rearm: watchdogScenario([
    progress(50, '1 MiB'),
    advance(7 * MINUTE),
    progress(10, '1 MiB'),
    advance(MINUTE - 1),
    advance(1)
  ]),
  // A Steam-style heartbeat: events keep arriving, nothing advances (D-07).
  heartbeat_no_rearm: watchdogScenario([
    progress(5, '10 MiB'),
    ...Array.from({ length: 7 }, () => [
      advance(MINUTE),
      progress(5, '10 MiB')
    ]).flat(),
    advance(MINUTE - 1),
    advance(1)
  ]),
  awaiting_suspends_then_full_window: watchdogScenario([
    controller,
    progress(1, '1 MiB'),
    advance(7 * MINUTE),
    awaiting(true),
    advance(60 * MINUTE),
    awaiting(false),
    ...fullWindow
  ]),
  nested_awaiting_depth: watchdogScenario([
    awaiting(true),
    advance(10 * MINUTE),
    awaiting(true),
    advance(10 * MINUTE),
    awaiting(false),
    advance(10 * MINUTE),
    awaiting(false),
    ...fullWindow
  ]),
  unmatched_awaiting_end_ignored: watchdogScenario([
    advance(5 * MINUTE),
    awaiting(false),
    advance(3 * MINUTE - 1),
    advance(1)
  ]),
  // The advance during the wait arms nothing, but it is remembered: the same payload after the
  // wait is not an advance, so the trip lands one window after the wait ended.
  progress_while_awaiting_no_rearm: watchdogScenario([
    awaiting(true),
    progress(10, '1 MiB'),
    advance(20 * MINUTE),
    awaiting(false),
    advance(7 * MINUTE),
    progress(10, '1 MiB'),
    advance(MINUTE - 1),
    advance(1)
  ]),
  settle_before_trip: watchdogScenario([
    controller,
    progress(1, '1 MiB'),
    advance(MINUTE),
    { do: 'settle' },
    advance(2 * WINDOW)
  ]),
  settle_while_awaiting: watchdogScenario([
    awaiting(true),
    advance(MINUTE),
    { do: 'settle' },
    advance(2 * WINDOW)
  ]),
  other_app_progress_ignored: watchdogScenario([
    advance(7 * MINUTE),
    { do: 'progress', appName: 'app2', percent: 99, bytes: '9 GiB' },
    { do: 'awaiting', appName: 'app2', value: true },
    advance(MINUTE - 1),
    advance(1)
  ]),
  // D-06: one window for every runner.
  ...Object.fromEntries(
    RUNNERS.map((runner) => [
      `window_${runner}`,
      watchdogScenario([
        controller,
        {
          do: 'progress',
          appName: APP,
          percent: 1,
          bytes: '1 MiB',
          runner
        },
        ...fullWindow
      ])
    ])
  )
}

const IDS = Object.keys(CASES)
const FLOOR = 22

const effectsOf = (id: string): Promise<Effect[]> => {
  const scenario = CASES[id]
  if (!scenario) throw new Error(`no case ${id}`)
  return runWatchdogScenario(scenario)
}

describe('watchdog oracle', () => {
  it.each(IDS)('%s', async (id) => {
    const effects = await effectsOf(id)
    writeOrCompareGolden(
      FAMILY,
      id,
      { family: FAMILY, case: id, input: CASES[id], effects },
      OPTIONS
    )
  })

  it('has cases at or above the floor, and the MANIFEST agrees', () => {
    syncManifest(FAMILY, IDS, FLOOR, OPTIONS)
    ensureDeltas(FAMILY)
    assertManifest(FAMILY, IDS, FLOOR, OPTIONS)
    expect(
      readFileSync(join(goldenRoot, 'golden', FAMILY, 'deltas.json'), 'utf8')
    ).toBe('{}\n')
  })

  it('an empty case list fails', () => {
    expectEmptyCasesToFail(FAMILY, FLOOR, OPTIONS)
  })

  it('compare mode fails when one byte of a golden is changed', () => {
    const id = 'trip_with_controller'
    const text = readFileSync(
      join(goldenRoot, 'golden', FAMILY, `${id}.json`),
      'utf8'
    )
    const value: unknown = JSON.parse(text)
    const root = mkdtempSync(join(tmpdir(), 'gamelib-downloads-golden-'))
    try {
      mkdirSync(join(root, 'golden', FAMILY), { recursive: true })
      const file = join(root, 'golden', FAMILY, `${id}.json`)
      const compare = () =>
        writeOrCompareGolden(FAMILY, id, value, { root, mode: 'compare' })
      writeFileSync(file, text)
      expect(compare).not.toThrow()
      writeFileSync(file, text.replace('abort', 'abors'))
      expect(compare).toThrow()
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })

  it('the trip logs, aborts, then rejects, at exactly the window', async () => {
    const effects = await effectsOf('trip_with_controller')
    expect(effects.map((e) => e.kind)).toEqual([
      'log',
      'abort',
      'reject',
      'listeners'
    ])
    expect(effects.slice(0, 3).map((e) => e.atMs)).toEqual([
      WINDOW,
      WINDOW,
      WINDOW
    ])
    expect(effects[3]).toMatchObject({ progress: 0, awaiting: 0 })
  })
})
