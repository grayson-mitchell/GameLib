import {
  gameDetailsAsyncArgs,
  gameDetailsSyncArgs
} from 'common/types/ipc/gameDetails'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'
// The strict sideload game-info vectors `addNewApp` carried here moved to the native contract (`nativeChannels.json`, 92.3-11):
// the Rust validator is tested against them.

const pair = ['Fortnite', 'legendary']

// Phase 98 (98-12): `changeGameVersionPinnedStatus`, `changeInstallPath` and `isGameAvailable` are native `app-shell` channels; their vectors are in
// `nativeChannels.json` and the Rust validators are tested against them.
const syncTable: FixtureTable<typeof gameDetailsSyncArgs> = {}

const asyncTable: FixtureTable<typeof gameDetailsAsyncArgs> = {
  kill: { valid: [pair], invalid: [['', 'gog'], ['x'], ['x', 'epic'], []] },
  getGameSettings: { valid: [pair], invalid: [['x', 'nope'], []] },
  repair: { valid: [pair], invalid: [['x'], ['', 'gog']] }
  // Phase 92.1 (92.1-09, D-21): `getAvailableCyberpunkMods` and `setCyberpunkModConfig` are native `gog` channels; their vectors are in
  // `nativeChannels.json`.
}

describe('gameDetails IPC schemas', () => {
  it('has a fixture for every channel', () => {
    expectFixtureCoverage(gameDetailsSyncArgs, syncTable)
    expectFixtureCoverage(gameDetailsAsyncArgs, asyncTable)
  })
  runFixtureTable(gameDetailsSyncArgs, syncTable)
  runFixtureTable(gameDetailsAsyncArgs, asyncTable)
})
