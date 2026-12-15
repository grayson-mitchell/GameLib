import { enrichmentAsyncArgs } from 'common/types/ipc/enrichment'
import { channelSchemas } from 'common/types/ipc/channelSchemas'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const noArgs = { valid: [[]], invalid: [['x']] }

const table: FixtureTable<typeof enrichmentAsyncArgs> = {
  getRunsForMeMap: noArgs,
  setRunsForMe: {
    valid: [[{ appName: 'a', runner: 'gog', on: true }]],
    invalid: [
      [],
      [{ appName: 'a', runner: 'gog' }],
      [{ appName: 'a', runner: 'gog', on: true, x: 1 }]
    ]
  },
  getCrossoverIndex: noArgs
  // Phase 92.1 (92.1-04, D-21): `getGogDiscounts` is a native `gog` channel; its vectors are `nativeChannels.json`'s.
}

describe('enrichment channel schemas', () => {
  it('has a fixture for every key (3 total)', () => {
    expectFixtureCoverage(enrichmentAsyncArgs, table)
    expect(Object.keys(enrichmentAsyncArgs).length).toBe(3)
  })
  runFixtureTable(enrichmentAsyncArgs, table)

  it('registers every channel in channelSchemas', () => {
    for (const k of Object.keys(enrichmentAsyncArgs)) {
      expect(channelSchemas[k]).toBeDefined()
    }
  })

  // T-67-50 / T-47-42: a rejected API key never reaches the log. The key channels (`steamgriddb.*` since
  // Phase 86 Plan 15, `itad.setApiKey` since Plan 16) are native `info` channels; their rejections are
  // fixed literals in the Rust handlers (`info_dispatch.rs` tests assert the value is never echoed).
})
