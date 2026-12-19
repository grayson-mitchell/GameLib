import { installAsyncArgs } from 'common/types/ipc/install'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'
const table: FixtureTable<typeof installAsyncArgs> = {
  checkGameUpdates: { valid: [[]], invalid: [['extra']] }
  // 90.2-22: listSteamLibraryTargets, getSteamDeleteRoute and getSteamInstallAppTargets went native (the
  // `steamlaunch` slice); their vectors live in nativeChannels.json.
  // 90.1-20: getSteamUpdateInfo and getSteamOptInDlc went native (the `steaminstall` slice); their vectors live in
  // nativeChannels.json.
  // 98.2-20: moveInstall went native (the `app-shell` slice); its vectors live in nativeChannels.json.
}

describe('install IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(installAsyncArgs, table)
  })
  runFixtureTable(installAsyncArgs, table)
})
