import { downloadQueueFrontendMessagesArgs } from '../../../src/common/types/ipc/downloadQueue'
import { steamFrontendMessagesArgs } from '../../../src/common/types/ipc/steam'
import { legendaryFrontendMessagesArgs } from '../../../src/common/types/ipc/legendary'
import { gogFrontendMessagesArgs } from '../../../src/common/types/ipc/gog'
import { channelSchemas } from '../../../src/common/types/ipc/channelSchemas'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from '../../testUtils/ipcSchemaFixtures'

const queuePush: FixtureTable<typeof downloadQueueFrontendMessagesArgs> = {
  changedDMQueueInformation: {
    valid: [[[], 'idle']],
    invalid: [[], [{}, 'idle'], [[], 1]]
  }
}

const steamPush: FixtureTable<typeof steamFrontendMessagesArgs> = {
  steamBottleSetupRequired: {
    valid: [[{ appName: '1' }]],
    invalid: [[], [null]]
  },
  steamSetupDownloadProgress: {
    valid: [[{ kind: 'client', state: 'running', bytes: 1, percent: 2 }]],
    invalid: [[], ['x']]
  },
  steamBridgeSetupRequired: { valid: [[{ appName: '1' }]], invalid: [[], [1]] },
  steamRequestNotice: {
    valid: [[{ appId: '1', title: 't', kind: 'install-not-started' }]],
    invalid: [[], [1]]
  },
  steamAdoptionStatusChanged: {
    valid: [
      [
        {
          appName: '1',
          pending: true,
          steamSignedIn: null,
          steamRunning: null,
          seq: 1
        }
      ]
    ],
    invalid: [[], [1]]
  },
  steamClientUpdates: {
    valid: [[{ updates: [{ appName: '1', percent: 2 }], finished: ['3'] }]],
    invalid: [[], [1]]
  },
  steamBridgeRouteNotice: {
    valid: [
      [
        {
          appName: '1',
          reason: 'seed',
          knownBadReason: null,
          missingSymbols: [],
          route: 'bridge',
          userRoute: null
        }
      ]
    ],
    invalid: [[], [null]]
  },
  steamBottleLaunchWaiting: {
    valid: [[{ appName: '1', detectedCause: null }]],
    invalid: [[], [1]]
  },
  steamClientSetupRequired: {
    valid: [[{ appName: '1', reason: 'install' }]],
    invalid: [[], [1]]
  },
  steamMetadataSyncing: {
    valid: [[{ syncing: true }]],
    invalid: [[], [{ syncing: 'y' }], [{ syncing: true, x: 1 }]]
  },
  steamSyncStatus: { valid: [[{ status: 'idle' }]], invalid: [[], [1]] },
  progressUpdate: {
    valid: [[{ appName: '1', status: 'done' }]],
    invalid: [[], [null]]
  }
}

const legendaryPush: FixtureTable<typeof legendaryFrontendMessagesArgs> = {
  refreshLibrary: { valid: [[], ['legendary']], invalid: [['bogus']] }
}
const gogPush: FixtureTable<typeof gogFrontendMessagesArgs> = {
  pushGameToLibrary: {
    valid: [[{ app_name: 'a', runner: 'gog' }]],
    invalid: [[], [null]]
  }
}

describe('queue, steam, legendary and gog channel schemas', () => {
  it('has a fixture for every key', () => {
    expectFixtureCoverage(downloadQueueFrontendMessagesArgs, queuePush)
    expectFixtureCoverage(steamFrontendMessagesArgs, steamPush)
    expectFixtureCoverage(legendaryFrontendMessagesArgs, legendaryPush)
    expectFixtureCoverage(gogFrontendMessagesArgs, gogPush)
  })
  runFixtureTable(downloadQueueFrontendMessagesArgs, queuePush)
  runFixtureTable(steamFrontendMessagesArgs, steamPush)
  runFixtureTable(legendaryFrontendMessagesArgs, legendaryPush)
  runFixtureTable(gogFrontendMessagesArgs, gogPush)

  it('registers every channel in channelSchemas', () => {
    for (const k of [
      ...Object.keys(downloadQueueFrontendMessagesArgs),
      ...Object.keys(steamFrontendMessagesArgs),
      ...Object.keys(legendaryFrontendMessagesArgs),
      ...Object.keys(gogFrontendMessagesArgs)
    ]) {
      expect(channelSchemas[k]).toBeDefined()
    }
  })
})
