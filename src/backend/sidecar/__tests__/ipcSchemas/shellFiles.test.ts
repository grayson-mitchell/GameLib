import { shellFilesSyncArgs } from 'common/types/ipc/shellFiles'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const noArgs = { valid: [[]], invalid: [['unexpected']] }

const syncTable: FixtureTable<typeof shellFilesSyncArgs> = {
  clearCache: {
    valid: [[true], [false, true], [], [null, null]],
    invalid: [['yes'], [true, true, true]]
  },
  clearAchievementCache: {
    valid: [['1245620']],
    invalid: [[''], [null]]
  },
  resetHeroic: noArgs
}

describe('shellFiles IPC schemas', () => {
  it('has a fixture for every sync channel', () => {
    expectFixtureCoverage(shellFilesSyncArgs, syncTable)
  })
  runFixtureTable(shellFilesSyncArgs, syncTable)
})
