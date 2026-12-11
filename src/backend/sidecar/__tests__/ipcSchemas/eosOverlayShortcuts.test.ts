import { shortcutsAsyncArgs } from 'common/types/ipc/shortcuts'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const pair = {
  valid: [
    ['abc', 'legendary'],
    ['1234', 'steam']
  ],
  invalid: [['', 'gog'], ['abc', 'epic'], ['abc'], [5, 'gog']]
}

const shortcutsAsyncTable: FixtureTable<typeof shortcutsAsyncArgs> = {
  shortcutsExists: pair,
  addShortcut: {
    valid: [
      ['abc', 'gog', true],
      ['abc', 'gog', false],
      ['abc', 'gog'],
      ['abc', 'gog', null]
    ],
    invalid: [
      ['abc', 'epic', true],
      ['', 'gog', true],
      ['abc', 'gog', 'yes']
    ]
  },
  removeShortcut: pair,
  addToSteam: pair,
  removeFromSteam: pair,
  isAddedToSteam: pair
}

describe('shortcuts IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(shortcutsAsyncArgs, shortcutsAsyncTable)
  })
  runFixtureTable(shortcutsAsyncArgs, shortcutsAsyncTable)
})
