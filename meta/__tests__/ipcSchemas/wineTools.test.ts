import {
  wineToolsAsyncArgs,
  wineToolsFrontendMessagesArgs
} from '../../../src/common/types/ipc/wineTools'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from '../../testUtils/ipcSchemaFixtures'

// Every wine tool invoke is a native `wine` channel (the DXVK and Winetricks calls since 98.1-12, `runWineCommand` and
// `runWineCommandForGame` since 98.1-13, the rest since Phase 87); their vectors are in `nativeChannels.json`, so the
// domain has no zod invoke left to fixture.
const asyncTable: FixtureTable<typeof wineToolsAsyncArgs> = {}

// D-12: push schemas are typing only, never parsed at runtime; these fixtures just pin the
// declared shapes against the backend senders' real arguments.
const pushTable: FixtureTable<typeof wineToolsFrontendMessagesArgs> = {
  wineVersionsUpdated: { valid: [[]], invalid: [['x']] },
  progressOfWinetricks: {
    valid: [
      [
        {
          messages: ['Executing w_do_call'],
          installingComponent: 'vcrun2019',
          lines: [{ kind: 'info', text: 'x' }],
          percent: 40
        }
      ],
      [{ messages: ['Done'], installingComponent: 'vcrun2019', failed: false }]
    ],
    invalid: [[{ messages: 'Done', installingComponent: 'x' }]]
  },
  'installing-winetricks-component': {
    valid: [['vcrun2019'], ['']],
    invalid: [[7]]
  },
  winetricksQueueChanged: { valid: [[{ runner: 'legendary' }]], invalid: [[]] }
}

describe('wineTools IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(wineToolsAsyncArgs, asyncTable)
    expectFixtureCoverage(wineToolsFrontendMessagesArgs, pushTable)
  })
  runFixtureTable(wineToolsAsyncArgs, asyncTable)
  runFixtureTable(wineToolsFrontendMessagesArgs, pushTable)
})
