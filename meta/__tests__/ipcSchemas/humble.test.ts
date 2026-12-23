import { humbleFrontendMessagesArgs } from '../../../src/common/types/ipc/humble'
import { channelSchemas } from '../../../src/common/types/ipc/channelSchemas'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from '../../testUtils/ipcSchemaFixtures'

// Phase 94 (94-29, D-16): every Humble renderer channel is a native `humble` channel (nativeChannels.json); the vectors
// that pinned their zod schemas moved to the manifest, and the Rust decode (`native_args.rs`) pins the no-echo rule.
// Only the push messages stay a schema here.

const pushTable: FixtureTable<typeof humbleFrontendMessagesArgs> = {
  openScreen: { valid: [['humble']], invalid: [[], [1]] },
  humbleAuthState: {
    valid: [[{ isLoggedIn: true, username: 'u' }]],
    invalid: [[], [null]]
  },
  humbleKeysUpdated: { valid: [[[]]], invalid: [[], [{}]] },
  humbleSyncProgress: {
    valid: [[{ done: 1, total: 4 }]],
    invalid: [[], [{ done: 1 }], [{ done: 1, total: 4, x: 1 }]]
  },
  humbleSyncStateChanged: {
    valid: [[{ syncedAt: null, syncError: 'none' }]],
    invalid: [[], ['x']]
  }
}

describe('humble channel schemas', () => {
  it('has a fixture for every key (5 push messages)', () => {
    expectFixtureCoverage(humbleFrontendMessagesArgs, pushTable)
    expect(Object.keys(humbleFrontendMessagesArgs).length).toBe(5)
  })
  runFixtureTable(humbleFrontendMessagesArgs, pushTable)

  it('registers every channel in channelSchemas', () => {
    for (const k of Object.keys(humbleFrontendMessagesArgs)) {
      expect(channelSchemas[k]).toBeDefined()
    }
  })
})
