/**
 * The recorder of the 98.3-03 small-channel goldens: see `../harness.ts`. No `jest.mock`; every collaborator is injected
 * or spied for the length of one case. `GAMELIB_WRITE_SMALL_CHANNELS_GOLDEN=1` writes the goldens, a plain run compares.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  FAMILY,
  goldenOptions,
  recordRoute,
  recordSize,
  recordSweep,
  type Script,
  type SweepFacts
} from '../harness'

const FLOOR = 35

const APP = '730'

const sized = (storageBytes: unknown): Script => ({
  reply: { ok: true, result: { storageBytes } }
})

const SIZE_CASES: [string, unknown, Script][] = [
  ['size--positive', APP, sized(12_345_678_901)],
  ['size--kibibytes', APP, sized(1536)],
  ['size--round-up-to-next-unit', APP, sized(1_048_575)],
  ['size--one-byte', APP, sized(1)],
  ['size--zero-bytes', APP, sized(0)],
  ['size--no-figure', APP, sized(null)],
  [
    'size--store-failed',
    APP,
    { reply: { ok: false, kind: 'Network', error: 'offline' } }
  ],
  ['size--store-threw', APP, { reject: 'steamcm_store_appdetails:panic' }],
  ['size--non-numeric', 'abc', sized(1)],
  ['size--not-a-string', 730, sized(1)]
]

type Seed = Parameters<typeof recordRoute>[1]

const SEEDED: Seed = {
  art_cover: 'cover',
  art_square: 'square',
  extra: { reqs: [] },
  mac_arch: '32',
  bridge: { steamApi: 'x86', userRoute: 'bottle' }
}

const ROUTE_CASES: [string, unknown, Seed][] = [
  ['route--null-payload', null, null],
  ['route--string-payload', 'bridge', null],
  ['route--array-payload', ['bridge'], null],
  ['route--no-app-id', { userRoute: 'bridge' }, null],
  ['route--bad-app-id', { appId: '7x', userRoute: 'bridge' }, null],
  ['route--bad-route', { appId: APP, userRoute: 'both' }, null],
  ['route--no-route', { appId: APP }, null],
  [
    'route--bad-reason',
    { appId: APP, userRoute: 'bridge', acknowledgeReason: 'seed' },
    null
  ],
  [
    'route--null-reason',
    { appId: APP, userRoute: 'bridge', acknowledgeReason: null },
    null
  ],
  ['route--set-bridge', { appId: APP, userRoute: 'bridge' }, SEEDED],
  ['route--set-bottle-no-entry', { appId: APP, userRoute: 'bottle' }, null],
  ['route--clear', { appId: APP, userRoute: null }, SEEDED],
  ['route--clear-no-entry', { appId: APP, userRoute: null }, null],
  [
    'route--acknowledge',
    { appId: APP, userRoute: null, acknowledgeReason: 'known-bad' },
    SEEDED
  ],
  [
    'route--set-and-acknowledge-no-entry',
    { appId: APP, userRoute: 'bridge', acknowledgeReason: 'scan-miss' },
    null
  ]
]

const ROOTS = {
  steamRoot: '/steam',
  bottleSteamappsRoot: '/bottle/steamapps',
  bridgeSteamappsRoot: null
}

const REMOVAL = {
  knownInstalls: [{ key: 'gog:1', path: '/Games/One' }],
  selfKey: `steam:${APP}`,
  protectedRoots: ['/home/u'],
  protectedNames: ['GameLib']
}

const FACTS: SweepFacts = {
  roots: ROOTS,
  bridgeAuthoritative: false,
  removal: REMOVAL
}

const tallied = (reply: unknown): Script => ({ reply })

const SWEEP_CASES: [string, unknown, SweepFacts, Script][] = [
  ['removeall--removed', APP, FACTS, tallied({ removed: 2, refused: 0 })],
  [
    'removeall--removed-and-refused',
    APP,
    { ...FACTS, bridgeAuthoritative: true },
    tallied({ removed: 1, refused: 2 })
  ],
  [
    'removeall--observe-failed',
    APP,
    FACTS,
    tallied({ removed: 1, refused: 0, error: 'sweep failed' })
  ],
  [
    'removeall--unreadable-reply',
    APP,
    FACTS,
    tallied({ removed: -1, refused: 0 })
  ],
  [
    'removeall--busy',
    APP,
    FACTS,
    { reject: 'steambridge_uninstall:busy' } as Script
  ],
  [
    'removeall--census-unreadable',
    APP,
    { ...FACTS, removal: { ...REMOVAL, knownInstalls: null } },
    tallied({ removed: 0, refused: 2 })
  ],
  [
    'removeall--facts-threw',
    APP,
    { ...FACTS, removal: 'bottle settings unreadable' },
    tallied({ removed: 0, refused: 1 })
  ],
  [
    'removeall--roots-threw',
    APP,
    { ...FACTS, roots: 'no steam root' },
    tallied({ removed: 0, refused: 0 })
  ],
  [
    'removeall--invalid-app-id',
    '../730',
    FACTS,
    tallied({ removed: 9, refused: 9 })
  ],
  ['removeall--not-a-string', 730, FACTS, tallied({ removed: 9, refused: 9 })]
]

const CASE_IDS = [
  ...SIZE_CASES.map(([id]) => id),
  ...ROUTE_CASES.map(([id]) => id),
  ...SWEEP_CASES.map(([id]) => id)
]

describe('the small Steam bridge channels, recorded (98.3-03)', () => {
  beforeAll(() => {
    syncManifest(FAMILY, CASE_IDS, FLOOR, goldenOptions())
  })

  it.each(SIZE_CASES)('%s', async (id, input, script) => {
    const recorded = await recordSize(input, script)
    writeOrCompareGolden(FAMILY, id, recorded, goldenOptions())
  })

  it.each(ROUTE_CASES)('%s', async (id, input, seed) => {
    const recorded = await recordRoute(input, seed, APP)
    writeOrCompareGolden(FAMILY, id, recorded, goldenOptions())
  })

  it.each(SWEEP_CASES)('%s', async (id, input, facts, script) => {
    const recorded = await recordSweep(input, facts, script)
    writeOrCompareGolden(FAMILY, id, recorded, goldenOptions())
  })

  it('holds one golden per case, at or above the floor', () => {
    assertManifest(FAMILY, CASE_IDS, FLOOR, goldenOptions())
    expectEmptyCasesToFail(FAMILY, FLOOR, goldenOptions())
  })
})
