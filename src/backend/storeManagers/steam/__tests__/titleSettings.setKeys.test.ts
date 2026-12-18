// D-981-01: a game's file holds only the keys its user set. The TS readers of that file have to take
// the rest from the global settings, or from the bottle for a bridged Steam title, and must not read
// an absent key as an empty one.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

jest.mock('backend/constants/environment', () => ({
  isMac: true,
  isWindows: false,
  isLinux: false
}))

import { createGameConfigs } from 'backend/game_config'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { getBottleGameSettings } from '../bridge/bottleGameSettings'
import { readSteamEngineOverride } from '../engine/steamEngineDeps'
import { pickTitleSettings, readStoredTitleConfig } from '../titleSettings'

const APP = '480'
const dir = mkdtempSync(join(tmpdir(), 'gamelib-set-keys-'))
const games = join(dir, 'GamesConfig')
mkdirSync(games)
writeFileSync(
  join(games, `${APP}.json`),
  JSON.stringify({ [APP]: { showFps: true }, version: 'v0', explicit: true })
)
writeFileSync(join(dir, 'config.json'), '{}')

const paths = createTestAppPaths(dir, {
  configPath: join(dir, 'config.json'),
  gamesConfigPath: games,
  sharedWinePrefix: join(dir, 'prefixes'),
  userHome: dir
})

const oldGlobals = {
  showFps: false,
  launcherArgs: '--old',
  enviromentOptions: [{ key: 'OLD', value: '1' }],
  wineVersion: { bin: '/opt/old/wine', name: 'Old Wine', type: 'wine' }
}
const newGlobals = {
  showFps: false,
  launcherArgs: '--new',
  enviromentOptions: [{ key: 'NEW', value: '2' }],
  wineVersion: { bin: '/opt/new/wine', name: 'New Wine', type: 'wine' }
}

afterAll(() => rmSync(dir, { recursive: true, force: true }))

describe('readers of a game file holding only the keys set', () => {
  it('a game settings read takes the global values as they are now', async () => {
    let globals = oldGlobals
    const config = createGameConfigs({
      paths,
      root: createTestStoreRoot(dir),
      config: { getSettings: () => globals as never }
    }).get(APP)

    expect(await config.getSettings()).toMatchObject({
      ...oldGlobals,
      showFps: true
    })

    globals = newGlobals
    expect(await config.getSettings()).toMatchObject({
      ...newGlobals,
      showFps: true
    })
  })

  it('a title read picks only the key the file holds', () => {
    const entry = readStoredTitleConfig(APP, { paths })

    expect(pickTitleSettings(entry)).toEqual({ showFps: true })
    expect(readSteamEngineOverride({ paths }, APP)).toBeUndefined()
  })

  it('a bridged title takes every other setting from its bottle', async () => {
    const bottle = {
      showFps: false,
      launcherArgs: '--global',
      wineCrossoverBottle: 'B'
    }
    const settings = await getBottleGameSettings({
      appId: APP,
      deps: {
        paths,
        steamBottle: { getSteamBottleSettings: () => bottle }
      } as never
    })

    expect(settings).toEqual({ ...bottle, showFps: true })
  })
})
