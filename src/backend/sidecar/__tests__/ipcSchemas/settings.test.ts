import { settingsAsyncArgs, settingsSyncArgs } from 'common/types/ipc/settings'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const syncTable: FixtureTable<typeof settingsSyncArgs> = {
  setSetting: {
    valid: [
      [{ appName: 'default', key: 'focusRow', value: null }],
      [{ appName: 'default', key: 'trayIconVariant', value: 'dark' }],
      [
        {
          appName: '1234',
          key: 'wineVersion',
          value: { bin: '/w', name: 'W', type: 'wine', legacyExtra: 1 }
        }
      ],
      [{ appName: 'default', key: 'wineVersion', value: {} }],
      [
        {
          appName: 'default',
          key: 'wineVersion',
          value: { bin: '', name: 'Default Wine - Not Found', type: 'wine' }
        }
      ]
    ],
    invalid: [
      [
        {
          appName: 'default',
          key: 'wineVersion',
          value: { bin: '', wineserver: 5 }
        }
      ],
      [{ appName: 'default', key: 'wineVersion', value: { smuggled: 1 } }],
      [
        {
          appName: 'default',
          key: 'wineVersion',
          value: { lib: 'x'.repeat(5000) }
        }
      ],
      [{ appName: 'default', key: 'unknownFutureKey', value: 1 }],
      [{ appName: 'default', key: 'darkTrayIcon', value: true }],
      [{ appName: 'default', key: 'autoUpdateGames', value: 'yes' }],
      [{ appName: '', key: 'focusRow', value: 1 }],
      [{ appName: 'default', key: '', value: 1 }],
      [{ appName: 'default', key: 'focusRow', value: 1, extra: 1 }],
      [{ key: 'focusRow', value: 1 }],
      ['default', 'focusRow', 1]
    ]
  }
}

const asyncTable: FixtureTable<typeof settingsAsyncArgs> = {
  getMaxCpus: { valid: [[]], invalid: [['x']] },
  showUpdateSetting: { valid: [[]], invalid: [[1]] },
  requestAppSettings: { valid: [[]], invalid: [['x']] },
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
  isNative: {
    valid: [[{ appName: 'abc', runner: 'gog' }]],
    invalid: [
      [{ appName: 'abc', runner: 'epic' }],
      [{ appName: 'abc' }],
      [{ appName: 'abc', runner: 'gog', extra: 1 }]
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
