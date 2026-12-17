/**
 * The `store` golden family (93-01, D-11, D-13, FND-06): what the real TypeScript download queue
 * writes to `store/download-manager`, write by write, with the file it leaves and the lines it
 * logs. Recorded with `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1`, compared otherwise.
 */
import { readFileSync } from 'fs'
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
  runStoreScenario,
  type StoreScenario
} from '../harness'

const FAMILY = 'store'
const OPTIONS = goldenOptions()

/** A persisted queue element. `update` elements run without the install path's extra work. */
function element(
  appName: string,
  runner: string,
  extra: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    type: 'update',
    addToQueueTime: 1000,
    startTime: 0,
    endTime: 0,
    params: {
      appName,
      runner,
      path: `/games/${appName}`,
      platformToInstall: 'Windows',
      size: '1 MiB',
      gameInfo: { app_name: appName, title: `Title of ${appName}`, runner }
    },
    ...extra
  }
}

const read = { do: 'read' } as const

const CASES: Record<string, StoreScenario> = {
  // No file at all: a startup pass and a read write nothing and create nothing.
  empty_store: {
    seed: null,
    inputs: [
      read,
      { do: 'initStartup' },
      { do: 'runQueue', outcomes: {} },
      { do: 'removeFromQueue', appName: 'nobody' },
      read
    ]
  },
  empty_arrays: {
    seed: { queue: [], finished: [] },
    inputs: [{ do: 'initStartup' }, read]
  },
  prune_unknown_runner: {
    seed: {
      queue: [element('z1', 'zoom'), {}, null],
      finished: [
        element('g1', 'gog', { status: 'done' }),
        element('z2', 'zoom', { status: 'done' }),
        element('n1', 'nile', { status: 'error' })
      ]
    },
    inputs: [{ do: 'initStartup' }, read]
  },
  // Only the list that lost an element is rewritten.
  prune_finished_only: {
    seed: {
      queue: [],
      finished: [element('z2', 'zoom', { status: 'done' })]
    },
    inputs: [{ do: 'initStartup' }, read]
  },
  // Nothing to drop: no write, no warning.
  prune_nothing_unknown: {
    seed: {
      queue: [],
      finished: [element('g1', 'gog', { status: 'done' })]
    },
    inputs: [{ do: 'initStartup' }, read]
  },
  upsert_finished_replace_default_abort: {
    seed: {
      queue: [element('a', 'gog')],
      finished: [
        element('a', 'gog', { status: 'done' }),
        element('b', 'nile', { status: 'error' })
      ]
    },
    inputs: [{ do: 'runQueue', outcomes: { a: {} } }, read]
  },
  upsert_finished_replace_status: {
    seed: {
      queue: [element('a', 'gog')],
      finished: [element('a', 'gog', { status: 'done', oldOnly: true })]
    },
    inputs: [{ do: 'runQueue', outcomes: { a: { status: 'error' } } }, read]
  },
  // The match is by appName alone: another runner's entry with the same id is replaced.
  upsert_finished_replace_other_runner: {
    seed: {
      queue: [element('a', 'nile')],
      finished: [element('a', 'gog', { status: 'done' })]
    },
    inputs: [{ do: 'runQueue', outcomes: { a: { status: 'done' } } }, read]
  },
  upsert_finished_append: {
    seed: {
      queue: [element('c', 'gog')],
      finished: [element('b', 'nile', { status: 'error' })]
    },
    inputs: [{ do: 'runQueue', outcomes: { c: { status: 'done' } } }, read]
  },
  // Only the replace branch defaults to 'abort': an appended element gets no `status` key.
  upsert_finished_append_undefined_status: {
    seed: { queue: [element('c', 'gog')] },
    inputs: [{ do: 'runQueue', outcomes: { c: {} } }, read]
  },
  remove_from_queue_delete_then_set: {
    seed: {
      queue: [element('a', 'gog'), element('b', 'nile'), element('c', 'gog')],
      finished: []
    },
    inputs: [
      { do: 'removeFromQueue', appName: 'b' },
      { do: 'removeFromQueue', appName: 'missing' },
      { do: 'removeFromQueue', appName: '' },
      { do: 'removeFromQueue', appName: 'a' },
      { do: 'removeFromQueue', appName: 'c' },
      read
    ]
  },
  // A Steam removal sends no 'done' status update unless it is forced.
  remove_from_queue_steam: {
    seed: { queue: [element('10', 'steam'), element('20', 'steam')] },
    inputs: [
      { do: 'removeFromQueue', appName: '10' },
      { do: 'removeFromQueue', appName: '20', forceStatusUpdate: true },
      read
    ]
  },
  // At startup a persisted Steam head is surfaced as resumable and the store is not written.
  startup_steam_head_deferred: {
    seed: { queue: [element('10', 'steam')] },
    inputs: [{ do: 'initStartup' }, read]
  },
  unknown_keys_survive: {
    seed: {
      futureTopLevel: { kept: [1, 2] },
      queue: [
        element('a', 'gog', {
          futureElementKey: { nested: true },
          params: {
            appName: 'a',
            runner: 'gog',
            path: '/games/a',
            futureParam: 'kept',
            gameInfo: { title: 'A', futureInfoKey: 7 }
          }
        }),
        element('b', 'nile', { futureElementKey: 'still here' })
      ],
      finished: [element('old', 'gog', { status: 'done', futureFinished: 1 })]
    },
    inputs: [
      { do: 'removeFromQueue', appName: 'b' },
      { do: 'runQueue', outcomes: { a: { status: 'done' } } },
      read
    ]
  },
  single_element_roundtrip: {
    seed: { queue: [element('solo', 'gog')] },
    inputs: [
      read,
      { do: 'runQueue', outcomes: { solo: { status: 'done' } } },
      read
    ]
  }
}

const IDS = Object.keys(CASES)
const FLOOR = 15

describe('store oracle', () => {
  it.each(IDS)('%s', async (id) => {
    const scenario = CASES[id]
    if (!scenario) throw new Error(`no case ${id}`)
    const steps = await runStoreScenario(scenario)
    writeOrCompareGolden(
      FAMILY,
      id,
      { family: FAMILY, case: id, input: scenario, steps },
      OPTIONS
    )
  })

  it('has cases at or above the floor, and the MANIFEST agrees', () => {
    syncManifest(FAMILY, IDS, FLOOR, OPTIONS)
    ensureDeltas(FAMILY)
    assertManifest(FAMILY, IDS, FLOOR, OPTIONS)
    // The file holds the Rust actor's recorded departures from the TS; only its shape is checked here.
    expect(
      typeof JSON.parse(
        readFileSync(join(goldenRoot, 'golden', FAMILY, 'deltas.json'), 'utf8')
      )
    ).toBe('object')
  })

  it('an empty case list fails', () => {
    expectEmptyCasesToFail(FAMILY, FLOOR, OPTIONS)
  })
})
