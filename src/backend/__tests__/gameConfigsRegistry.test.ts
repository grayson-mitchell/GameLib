import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { createGlobalConfig } from '../config'
import { createGameConfigs } from '../game_config'
import { mkdirSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import {
  createTestGameConfigs,
  createTestGlobalConfig
} from '../testUtils/testConfig'

describe('createGameConfigs', () => {
  const profile = createFakeHomeProfile()
  afterAll(() => profile.dispose())
  const pathsModule = createTestAppPaths(profile.root)
  const root = createTestStoreRoot(dirname(pathsModule.configPath))

  // The per-game defaults read these two keys of the global settings.
  const config = createTestGlobalConfig({
    enviromentOptions: [],
    wineVersion: { name: 'Wine', type: 'wine', bin: '' }
  })

  it('returns the same object on repeated gets', () => {
    const configs = createGameConfigs({
      config,
      root,
      paths: pathsModule
    })
    expect(configs.get('a')).toBe(configs.get('a'))
  })

  it('returns a different object for a different game', () => {
    const configs = createGameConfigs({
      config,
      root,
      paths: pathsModule
    })
    expect(configs.get('a')).not.toBe(configs.get('b'))
  })

  it('two registries never share an instance', () => {
    expect(
      createGameConfigs({
        config,
        root,
        paths: pathsModule
      }).get('a')
    ).not.toBe(
      createGameConfigs({
        config,
        root,
        paths: pathsModule
      }).get('a')
    )
  })
})

describe('settings reads are never cached (98.1-06, research Pitfall 1)', () => {
  const profile = createFakeHomeProfile()
  afterAll(() => profile.dispose())
  const paths = createTestAppPaths(profile.root)

  it('a document the Rust writer changed is what the next read of the same boot returns', async () => {
    const gamePath = join(paths.gamesConfigPath, 'a.json')
    mkdirSync(paths.gamesConfigPath, { recursive: true })
    writeFileSync(
      paths.configPath,
      JSON.stringify({
        defaultSettings: { language: 'fr', launcherArgs: '-old' },
        version: 'v2'
      })
    )
    writeFileSync(
      gamePath,
      JSON.stringify({ a: { targetExe: 'old.exe' }, version: 'v2' })
    )
    const root = createTestStoreRoot(dirname(paths.configPath))
    const global = createGlobalConfig({
      requestRustInvoke: jest.fn(),
      root,
      paths
    })
    const game = createGameConfigs({ config: global, root, paths }).get('a')

    expect(global.getSettings().language).toBe('fr')
    expect(await game.getSettings()).toMatchObject({
      targetExe: 'old.exe',
      launcherArgs: '-old'
    })

    // A Rust write reaches the sidecar's mirror as a `changed` event with no `originSeq`.
    const rustWrote = (store: string, document: Record<string, unknown>) =>
      expect(
        root.mirrors.applyEvent({
          store,
          rev: 1,
          op: 'changed',
          valueJson: JSON.stringify(document)
        })
      ).toBe(true)
    rustWrote('settings/global', {
      defaultSettings: { language: 'de', launcherArgs: '-new' },
      version: 'v2'
    })
    rustWrote('GamesConfig/a', { a: { targetExe: 'new.exe' }, version: 'v2' })

    expect(global.getSettings().language).toBe('de')
    expect(await game.getSettings()).toMatchObject({
      targetExe: 'new.exe',
      launcherArgs: '-new'
    })
  })
})

describe('test fakes', () => {
  it('createTestGameConfigs seeds per-game settings', async () => {
    const configs = createTestGameConfigs({ app: { verboseLogs: true } })
    expect((await configs.get('app').getSettings()).verboseLogs).toBe(true)
    expect(configs.get('app')).toBe(configs.get('app'))
  })

  it('createTestGameConfigs setSetting updates getSettings', async () => {
    const config = createTestGameConfigs().get('other')
    config.setSetting('verboseLogs', true)
    expect((await config.getSettings()).verboseLogs).toBe(true)
  })

  it('createTestGlobalConfig reads seeded settings and applies setSetting', () => {
    const config = createTestGlobalConfig({ disableLogs: true })
    expect(config.getSettings().disableLogs).toBe(true)
    // The fake ignores the kvs deps the real setSetting persists through.
    const deps = {} as Parameters<typeof config.setSetting>[2]
    config.setSetting('disableLogs', false, deps)
    expect(config.getSettings().disableLogs).toBe(false)
  })
})
