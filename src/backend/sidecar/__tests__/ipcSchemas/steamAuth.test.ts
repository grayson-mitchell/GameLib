import { steamAuthAsyncArgs } from 'common/types/ipc/steamAuth'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const engine = {
  bin: '/opt/crossover/bin/wine',
  name: 'CrossOver 24',
  type: 'crossover'
}

// Phase 90 (90-15): the twelve Steam sign-in, redeem, identity, client-setup and synced-at channels are native
// `steamsvc` channels; their vectors live in nativeChannels.json and run against the Rust decode
// (`cargo test --bin gamelib-shell native_manifest`), the value-free rejections in `steamsvc_dispatch`.

const asyncTable: FixtureTable<typeof steamAuthAsyncArgs> = {
  getSteamInstallSize: {
    valid: [['570']],
    invalid: [['abc'], [570], [''], ['12345678901']]
  },
  steamBottleProvision: {
    valid: [
      [],
      [{}],
      [{ bottleName: 'GameLibSteam', wineVersion: engine }],
      [{ bottleName: 'GameLibSteam' }]
    ],
    invalid: [
      [{ bottleName: '' }],
      [{ wineVersion: { bin: '/x' } }],
      [{ extra: 1 }],
      ['bottle']
    ]
  },
  isSteamBottleProvisioned: { valid: [[]], invalid: [['x']] },
  steamBottleStatus: { valid: [[]], invalid: [['x']] },
  isSteamBottleEligible: {
    valid: [['570']],
    invalid: [[''], [570], [], ['570', 'x']]
  },
  getSteamBridgeRoute: {
    valid: [['570'], ['570', true], ['570', false]],
    invalid: [['abc'], [570], ['570', 'yes'], []]
  },
  setSteamBridgeUserRoute: {
    valid: [
      [{ appId: '570', userRoute: 'bridge' }],
      [{ appId: '570', userRoute: null }],
      [{ appId: '570', userRoute: 'bottle', acknowledgeReason: 'known-bad' }]
    ],
    invalid: [
      [{ appId: 'x', userRoute: 'bridge' }],
      [{ appId: '570', userRoute: 'wine' }],
      [{ appId: '570', userRoute: 'bridge', acknowledgeReason: 'nope' }],
      [{ appId: '570' }],
      [{ appId: '570', userRoute: 'bridge', extra: 1 }]
    ]
  },
  steamRemoveAllCopies: {
    valid: [['570']],
    invalid: [[''], [570], []]
  },
  persistBottleWineVersion: {
    // persisted-config values may carry extra keys or null lib fields (67 review WR-04)
    valid: [
      [engine],
      [{ ...engine, legacyKey: 1 }],
      [{ ...engine, lib: null, lib32: null, wineserver: null }]
    ],
    invalid: [
      [{}],
      [{ bin: '/x', name: 'n', type: 'toolkit2' }],
      [{ name: 'n', type: 'wine' }],
      [],
      ['wine']
    ]
  }
}

describe('steamAuth IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(steamAuthAsyncArgs, asyncTable)
  })
  runFixtureTable(steamAuthAsyncArgs, asyncTable)
})
