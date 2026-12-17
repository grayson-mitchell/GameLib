/**
 * The `queue` golden family (93-06, D-11): what the real TypeScript download queue does, step by
 * step, for every state transition. Recorded with `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1`, compared
 * otherwise.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  ensureDeltas,
  goldenOptions,
  runQueueScenario,
  type QueueScenario
} from '../harness'

const FAMILY = 'queue'
const OPTIONS = goldenOptions()
const FLOOR = 1

function element(
  appName: string,
  runner: string,
  params: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    type: 'install',
    addToQueueTime: 1000,
    startTime: 0,
    endTime: 0,
    params: {
      appName,
      runner,
      path: '{home}/games',
      platformToInstall: 'osx',
      gameInfo: { app_name: appName, title: `Title of ${appName}`, runner },
      ...params
    }
  }
}

const enqueue = (row: Record<string, unknown>) =>
  ({ do: 'enqueue', element: row }) as const
const done = (appName: string) =>
  ({
    do: 'settle',
    appName,
    result: { resolve: { status: 'done' } }
  }) as const
const info = { do: 'info' } as const

const CASES: Record<string, QueueScenario> = {
  single_enqueue_runs_and_finishes: {
    seed: null,
    steps: [enqueue(element('a', 'gog')), info, done('a'), info]
  }
}

describe('download queue oracle: queue', () => {
  const ids = Object.keys(CASES)

  beforeAll(() => {
    ensureDeltas(FAMILY)
    syncManifest(FAMILY, ids, ids.length, OPTIONS)
  })

  test.each(ids)('%s', async (id) => {
    const recording = await runQueueScenario(CASES[id]!)
    // A case that recorded nothing at all proves nothing.
    expect(recording.steps.length).toBe(CASES[id]!.steps.length)
    writeOrCompareGolden(
      FAMILY,
      id,
      { family: FAMILY, case: id, input: CASES[id], ...recording },
      OPTIONS
    )
  })

  test('the manifest holds every case', () => {
    assertManifest(FAMILY, ids, FLOOR, OPTIONS)
  })

  test('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, FLOOR, OPTIONS)
  })

  test('a scenario path outside the fake HOME is refused', async () => {
    await expect(
      runQueueScenario({
        seed: null,
        steps: [enqueue(element('a', 'gog', { path: '/games' }))]
      })
    ).rejects.toThrow(/outside the fake HOME/)
    await expect(
      runQueueScenario({ seed: null, files: ['../escape'], steps: [] })
    ).rejects.toThrow(/outside the fake HOME/)
  })
})
