/**
 * The update-check oracle (98.2-21): drives the real `checkGameUpdates` handler, the real Steam list methods and the real
 * `autoUpdate` through each case and records, or compares, the golden the Rust port replays.
 * `GAMELIB_WRITE_CHECK_UPDATES_GOLDEN=1` records; the default run compares, so a hand edit of a golden or a change in the
 * TypeScript fails here.
 */
import * as logger from 'backend/logger'
import type { DownloadQueueClient } from 'backend/downloads/queueClient'
import { registerInstallFlows } from 'backend/sidecar/installFlowRegistration'
import { createStoreManagers } from 'backend/storeManagers'
import { createTestServices } from 'backend/testUtils/testServices'
import {
  assertUpdateManifest,
  PINNED_NOW_MS,
  runUpdateCase,
  syncUpdateManifest,
  writeOrCompareUpdateGolden,
  type UpdateCase,
  type UpdateGolden,
  type Wiring
} from '../harness'

/** The fewest cases the family may hold; the Rust replays carry the same number. */
const CASE_FLOOR = 23

const wiring: Wiring = {
  register: registerInstallFlows as unknown as Wiring['register'],
  buildManagers: ({ requestRustInvoke, queue, attempted }) => {
    const fakes = createTestServices()
    for (const [appId, build] of Object.entries(attempted)) {
      fakes.steamInstallRuntime.autoUpdateAttempts.set(appId, build)
    }
    return createStoreManagers({
      sendFrontendMessage: fakes.host.sendFrontendMessage,
      requestRustInvoke:
        requestRustInvoke as typeof fakes.host.requestRustInvoke,
      stores: fakes.stores,
      commandRunner: fakes.commandRunner,
      spawnAsync: fakes.spawnAsync,
      runner: fakes.runner,
      clock: fakes.clock,
      getQueueClient: () => queue as unknown as DownloadQueueClient,
      config: fakes.config,
      gameConfigs: fakes.gameConfigs,
      paths: fakes.paths,
      appInfo: fakes.appInfo,
      dialogs: fakes.host.dialogs,
      openExternal: fakes.host.openExternal,
      notifications: fakes.host.notifications,
      appState: fakes.host.appState,
      imageTools: fakes.host.imageTools,
      onlineMonitor: fakes.onlineMonitor,
      steamLaunchRuntime: fakes.steamLaunchRuntime,
      steamInstallRuntime: fakes.steamInstallRuntime,
      gogRuntime: fakes.gogRuntime,
      legendaryRuntime: fakes.legendaryRuntime,
      nileRuntime: fakes.nileRuntime,
      infoCaches: fakes.infoCaches,
      aborts: fakes.aborts,
      appRuntime: fakes.appRuntime,
      miscRuntime: fakes.miscRuntime,
      windowRaiser: fakes.windowRaiser,
      steamSession: fakes.steamSession,
      steamBottle: fakes.steamBottle,
      steamUser: fakes.steamUser,
      loginWindowSeam: fakes.loginWindowSeam
    }) as unknown as ReturnType<Wiring['buildManagers']>
  },
  captureLog: (sink) => {
    jest
      .spyOn(logger, 'logInfo')
      .mockImplementation((message, prefix) => sink('info', message, prefix))
    jest
      .spyOn(logger, 'logWarning')
      .mockImplementation((message, prefix) => sink('warning', message, prefix))
  }
}

const EACH_LISTS = {
  gog: ['g1'],
  legendary: ['e1'],
  nile: ['n1']
}

const CASES: UpdateCase[] = [
  { id: 'off--nothing-listed', autoUpdateGames: false },
  {
    id: 'off--each-runner',
    autoUpdateGames: false,
    lists: EACH_LISTS,
    steam: [{ appId: '10' }]
  },
  {
    id: 'off--one-runner-fails',
    autoUpdateGames: false,
    lists: { ...EACH_LISTS, gog: { error: 'gog list failed' } }
  },
  {
    id: 'off--steam-detect-fails',
    autoUpdateGames: false,
    lists: EACH_LISTS,
    steam: { error: 'detection failed' }
  },
  { id: 'on--nothing-listed' },
  {
    id: 'on--each-runner',
    lists: EACH_LISTS,
    steam: [{ appId: '10', targetBuild: '123' }]
  },
  {
    id: 'on--runner-order',
    lists: { gog: ['g2', 'g1'], legendary: ['e2', 'e1'], nile: ['n1'] },
    steam: [{ appId: '30' }, { appId: '20' }]
  },
  {
    id: 'on--one-runner-fails',
    lists: { ...EACH_LISTS, legendary: { error: 'legendary list failed' } }
  },
  {
    id: 'on--every-list-fails',
    lists: {
      gog: { error: 'gog list failed' },
      legendary: { error: 'legendary list failed' },
      nile: { error: 'nile list failed' }
    },
    steam: { error: 'detection failed' }
  },
  {
    id: 'on--steam-stale-bridge',
    steam: [
      { appId: '10', targetBuild: '123' },
      { appId: '11' },
      { appId: '12', state: 'current' },
      { appId: '13', state: 'unknown' }
    ]
  },
  {
    id: 'on--steam-stale-registered',
    steam: [{ appId: '10', kind: 'registered', targetBuild: '123' }]
  },
  {
    id: 'on--steam-attempted-same-build',
    steam: [
      { appId: '10', targetBuild: '123' },
      { appId: '11', targetBuild: '7' }
    ],
    attempted: { '10': '123' }
  },
  {
    id: 'on--steam-attempted-newer-build',
    steam: [{ appId: '10', targetBuild: '124' }],
    attempted: { '10': '123' }
  },
  {
    id: 'on--steam-attempted-any-build',
    steam: [{ appId: '10', targetBuild: '124' }, { appId: '11' }],
    attempted: { '10': '*', '11': '*' }
  },
  {
    id: 'on--steam-attempted-no-target',
    steam: [{ appId: '10' }],
    attempted: { '10': '123' }
  },
  {
    id: 'on--steam-detect-fails',
    lists: EACH_LISTS,
    steam: { error: 'detection failed' }
  },
  {
    id: 'on--ignored',
    lists: { gog: ['g1', 'g2'] },
    steam: [{ appId: '10' }],
    ignored: ['gog/g1', 'steam/10']
  },
  {
    id: 'on--unavailable',
    lists: { legendary: ['e1', 'e2'] },
    unavailable: ['legendary/e1']
  },
  {
    id: 'on--already-queued',
    lists: { gog: ['g1', 'g2'] },
    queued: [{ runner: 'gog', appName: 'g1' }]
  },
  {
    id: 'on--queued-under-another-runner',
    lists: { gog: ['g1'] },
    queued: [{ runner: 'legendary', appName: 'g1' }]
  },
  {
    id: 'on--queue-info-fails',
    lists: { gog: ['g1', 'g2'] },
    ignored: ['gog/g2'],
    queueError: 'info down'
  },
  {
    id: 'on--enqueue-fails',
    lists: { gog: ['g1', 'g2'] },
    steam: [
      { appId: '10', targetBuild: '123' },
      { appId: '11', targetBuild: '5' }
    ],
    enqueueErrors: { g1: 'queue closed', '10': 'queue busy' }
  },
  {
    id: 'on--mixed',
    lists: {
      gog: ['g1', 'g2', 'g3'],
      legendary: { error: 'legendary list failed' },
      nile: ['n1', 'n2']
    },
    steam: [
      { appId: '10', targetBuild: '123' },
      { appId: '11', kind: 'registered' },
      { appId: '12', targetBuild: '9' }
    ],
    attempted: { '12': '9' },
    ignored: ['gog/g2'],
    unavailable: ['nile/n2'],
    queued: [{ runner: 'gog', appName: 'g3' }]
  }
]

const IDS = CASES.map((testCase) => testCase.id)

const enqueuedApps = (golden: UpdateGolden): string[] =>
  golden.effects
    .filter((effect) => 'enqueue' in effect)
    .map(
      (effect) =>
        (effect['enqueue'] as { params: { appName: string } }).params.appName
    )

describe('update-check goldens recorded from the TypeScript (98.2-21)', () => {
  const goldens = new Map<string, UpdateGolden>()

  beforeEach(() => {
    jest.spyOn(Date, 'now').mockReturnValue(PINNED_NOW_MS)
  })
  afterEach(() => jest.restoreAllMocks())

  it.each(CASES.map((testCase) => [testCase.id, testCase] as const))(
    '%s',
    async (id, testCase) => {
      const golden = await runUpdateCase(testCase, wiring)
      goldens.set(id, golden)
      writeOrCompareUpdateGolden(id, golden)
    }
  )

  it('keeps a manifest at or above the floor', () => {
    syncUpdateManifest(IDS, CASE_FLOOR)
    assertUpdateManifest(IDS, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertUpdateManifest([], CASE_FLOOR)).toThrow(
      /below the floor|at or above/
    )
  })

  it('enqueued only what each case means to', () => {
    const enqueued = (id: string) => {
      const golden = goldens.get(id)
      if (!golden) throw new Error(`no golden ${id}`)
      return enqueuedApps(golden)
    }
    for (const [id, golden] of goldens) {
      if (!golden.input.autoUpdateGames)
        expect([id, enqueued(id)]).toEqual([id, []])
    }
    expect(enqueued('on--each-runner')).toEqual(['g1', 'e1', 'n1', '10'])
    expect(enqueued('on--steam-stale-registered')).toEqual([])
    expect(enqueued('on--steam-attempted-same-build')).toEqual(['11'])
    expect(enqueued('on--steam-attempted-newer-build')).toEqual(['10'])
    expect(enqueued('on--ignored')).toEqual(['g2'])
    expect(enqueued('on--already-queued')).toEqual(['g2'])
    expect(enqueued('on--queue-info-fails')).toEqual([])
    expect(enqueued('on--enqueue-fails')).toEqual(['g1', 'g2', '10', '11'])
    expect(enqueued('on--mixed')).toEqual(['g1', 'n1', '10'])
  })
})
