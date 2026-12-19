import { installAsyncArgs } from 'common/types/ipc/install'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'
const table: FixtureTable<typeof installAsyncArgs> = {
  checkGameUpdates: { valid: [[]], invalid: [['extra']] },
  // 90.2-22: listSteamLibraryTargets, getSteamDeleteRoute and getSteamInstallAppTargets went native (the
  // `steamlaunch` slice); their vectors live in nativeChannels.json.
  // 90.1-20: getSteamUpdateInfo and getSteamOptInDlc went native (the `steaminstall` slice); their vectors live in
  // nativeChannels.json.
  moveInstall: {
    valid: [
      [{ appName: '220', path: '/Volumes/Games', runner: 'steam' }],
      // Relative paths reach the handler on purpose: assertPlausibleAbsolutePath owns that
      // rejection (dialog + terminal 'done').
      [{ appName: '220', path: 'relative/dir', runner: 'steam' }]
    ],
    invalid: [
      [{ appName: '220', path: 42, runner: 'steam' }],
      [{ appName: '220', path: '/x', runner: 'steam', extra: 1 }]
    ]
  },
  importGame: {
    valid: [
      [
        {
          appName: 'abc',
          path: '/home/user/Games/abc',
          runner: 'legendary',
          platform: 'Windows',
          winePrefix: '/home/user/prefix',
          wineVersion: {
            bin: '/usr/bin/wine',
            name: 'Wine - System',
            type: 'wine'
          },
          wineCrossoverBottle: 'Default'
        }
      ],
      [
        {
          appName: 'abc',
          path: '/g',
          runner: 'sideload',
          platform: 'Windows',
          engineOverride: 'crossover'
        }
      ]
    ],
    invalid: [
      [
        {
          appName: 'abc',
          path: '/g',
          runner: 'sideload',
          platform: 'Windows',
          extra: 1
        }
      ],
      [{ appName: 'abc', path: '/g', runner: 'sideload', platform: 'Dos' }]
    ]
  }
}

describe('install IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(installAsyncArgs, table)
  })
  runFixtureTable(installAsyncArgs, table)
})
