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

const CASES: Record<string, WatchdogScenario> = {
  trip_with_controller: watchdogScenario([
    controller,
    progress(1, '1 MiB'),
    advance(WINDOW - 1),
    advance(1)
  ])
}

const IDS = Object.keys(CASES)
const FLOOR = 1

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
