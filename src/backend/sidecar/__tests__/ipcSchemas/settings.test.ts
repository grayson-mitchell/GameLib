import { settingsAsyncArgs, settingsSyncArgs } from 'common/types/ipc/settings'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

// Phase 98.1 (98.1-07): `setSetting` and `requestAppSettings` are native `settings` channels; their vectors are
// `nativeChannels.json`'s and the Rust handlers are tested against them. The sync table is empty.
const syncTable: FixtureTable<typeof settingsSyncArgs> = {}

const asyncTable: FixtureTable<typeof settingsAsyncArgs> = {
  showUpdateSetting: { valid: [[]], invalid: [[1]] },
  requestGameSettings: {
    valid: [['default'], ['Fortnite']],
    invalid: [[''], [5], []]
  },
  writeConfig: {
    valid: [
      [{ appName: 'default', config: {} }],
      [
        {
          appName: 'abc',
          config: {
            autoUpdateGames: true,
            wineVersion: { bin: '/w', name: 'W', type: 'wine', legacy: 'x' }
          }
        }
      ]
    ],
    invalid: [
      [{ appName: 'abc', config: {}, extra: 1 }],
      [{ appName: '', config: {} }],
      [{ appName: 'abc' }],
      [{ appName: 'abc', config: 'nope' }],
      [{ appName: 'abc', config: null }],
      // D-11: an undeclared key and a wrong value type are rejected.
      [{ appName: 'abc', config: { unknownFutureKey: [1, 2] } }],
      [{ appName: 'abc', config: { autoUpdateGames: 'yes' } }]
    ]
  },
  hasExecutable: {
    valid: [['/usr/bin/wine'], ['wine']],
    invalid: [[''], [5], []]
  }
  // Phase 92.1 (92.1-04, D-21): `getPrivateBranchPassword` and `setPrivateBranchPassword` are native `gog` channels; their vectors are
  // `nativeChannels.json`'s, and the Rust handlers' tests assert a rejection never echoes the password.
}

describe('settings IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(settingsSyncArgs, syncTable)
    expectFixtureCoverage(settingsAsyncArgs, asyncTable)
  })
  runFixtureTable(settingsSyncArgs, syncTable)
  runFixtureTable(settingsAsyncArgs, asyncTable)
})
