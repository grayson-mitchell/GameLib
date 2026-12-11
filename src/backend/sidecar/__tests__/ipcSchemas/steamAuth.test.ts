import { steamAuthAsyncArgs } from 'common/types/ipc/steamAuth'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

// Phase 90 (90-15): the twelve Steam sign-in, redeem, identity, client-setup and synced-at channels are native
// `steamsvc` channels; their vectors live in nativeChannels.json and run against the Rust decode
// (`cargo test --bin gamelib-shell native_manifest`), the value-free rejections in `steamsvc_dispatch`.

const asyncTable: FixtureTable<typeof steamAuthAsyncArgs> = {
  getSteamInstallSize: {
    valid: [['570']],
    invalid: [['abc'], [570], [''], ['12345678901']]
  },
  // 96.3-09: steamBottleProvision, steamBottleStatus and persistBottleWineVersion went native (the `steamlaunch`
  // slice); their vectors live in nativeChannels.json. The provisioned-read channel is retired.
  // 90.2-22: isSteamBottleEligible and getSteamBridgeRoute went native (the `steamlaunch` slice); their vectors live
  // in nativeChannels.json.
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
  }
}

describe('steamAuth IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(steamAuthAsyncArgs, asyncTable)
  })
  runFixtureTable(steamAuthAsyncArgs, asyncTable)
})
