/**
 * Quick 261024-exo: `AppSettings.enableSteamNativeInstall` ("Download Steam
 * games directly in GameLib") defaults to ON. An absent key reads true; a
 * persisted explicit false is ALWAYS respected, across a simulated restart.
 *
 * Same harness as `dismissedSignInNoticesSetting.test.ts`: the REAL
 * `backend/config`, `configStore` and settings flows over a disposable
 * per-file profile; each "launch" is a fresh module graph. No child process
 * is spawned, so no fake-HOME profile is needed.
 */
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { ipcViews } from 'backend/testUtils/ipcViews'
import { defined } from 'backend/testUtils/indexed'
import { fakeSettingsSet } from 'backend/testUtils/fakeSettingsSet'
import {
  existsSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, sep } from 'path'
import { createStoreRegistry } from 'backend/stores/storeRegistry'

jest.mock('backend/storeManagers', () => ({
  libraryManagerMap: {
    steam: { getGame: jest.fn() },
    gog: { getGame: jest.fn() }
  }
}))

jest.mock('../../storeManagers/steam/state', () => ({
  library: new Map()
}))

jest.mock('backend/game_config', () => ({
  GameConfig: { get: jest.fn() }
}))

jest.mock('backend/utils/compatibility_layers', () => ({
  ...jest.requireActual('backend/utils/compatibility_layers'),
  getDefaultWineBinary: () => ({ bin: '', name: 'Wine - Test', type: 'wine' })
}))

interface Launch {
  /** The real `requestAppSettings` handler, as the renderer would invoke it. */
  requestAppSettings: () => Promise<Record<string, unknown>>
  /** The real `setSetting` listener, as `window.api.setSetting` would reach it. */
  setSetting: (payload: {
    appName: 'default'
    key: string
    value: unknown
  }) => Promise<void>
  /** `config.getSettings()` off the real file. */
  getSettings: () => Record<string, unknown>
  /** `config.getFactoryDefaults()`. */
  getFactoryDefaults: () => Record<string, unknown>
  /** What the renderer's module-scope seed reads: `configStore.get_nodefault('settings')`. */
  mirrorSettings: () => Record<string, unknown> | undefined
  configPath: string
  mirrorPath: string
}

/** `setSetting` is a send: its write runs on the turns after it. */
const written = () => new Promise((resolve) => setImmediate(resolve))

/** One launch of the app: a fresh module graph over whatever is on disk. */
function launch(): Launch {
  let l!: Launch
  jest.isolateModules(() => {
    /* eslint-disable @typescript-eslint/no-require-imports */
    const { createIpcRegistry } = require('backend/sidecar/ipcRegistry')
    const {
      registerSettingsFlows
    } = require('backend/sidecar/settingsFlowRegistration')
    const { configStore } =
      require('backend/constants/key_value_stores').createKvsStores({
        registry: createStoreRegistry(),
        root: createTestStoreRoot()
      })
    const paths =
      require('backend/testUtils/testAppPaths').createContainedHomeAppPaths()
    const { configPath } = paths
    const { createGlobalConfig } = require('backend/config')
    /* eslint-enable @typescript-eslint/no-require-imports */

    const config = createGlobalConfig({
      root: createTestStoreRoot(),
      // The jest-contained AppPaths is this launch's AppPaths.
      paths
    })
    const ipc = createIpcRegistry()
    const { handlerRegistry, listenerRegistry } = ipcViews(ipc)

    // The path comes off the live store instance (conf's own `path`), never reconstructed by hand.
    const mirrorPath = (configStore as unknown as { store: { path: string } })
      .store.path

    registerSettingsFlows({
      ipc,
      config,
      gameConfigs: { get: jest.fn() },
      stores: { kvs: { configStore } },
      // 98.1-05: `setSetting` writes through the shell; this is its global write.
      requestRustInvoke: fakeSettingsSet({ configPath, mirrorPath })
    })

    const handler = handlerRegistry.get('requestAppSettings') as (
      event: unknown
    ) => Promise<Record<string, unknown>>
    const listener = defined(
      (
        listenerRegistry.get('setSetting') as Array<
          (event: unknown, payload: unknown) => void
        >
      )[0],
      'setSetting listener'
    )
    l = {
      requestAppSettings: () => handler({}),
      setSetting: async (payload) => {
        listener({}, payload)
        await written()
      },
      getSettings: () => config.getSettings(),
      getFactoryDefaults: () => config.getFactoryDefaults(),
      mirrorSettings: () => configStore.get_nodefault('settings'),
      configPath,
      mirrorPath
    }
  })
  return l
}

function realpathOfNearestAncestor(target: string): string {
  let current = target
  while (!existsSync(current)) {
    const parent = dirname(current)
    if (parent === current) {
      break
    }
    current = parent
  }
  return realpathSync(current)
}

function readJson(path: string): Record<string, unknown> {
  return JSON.parse(readFileSync(path, 'utf-8')) as Record<string, unknown>
}

/** A profile written before this key existed: no `enableSteamNativeInstall`. */
function writeProfileWithoutKey(paths: {
  configPath: string
  mirrorPath: string
}): void {
  writeProfile(paths, { language: 'en' })
}

/** A profile whose config.json carries an explicit persisted false. */
function writeProfileWithExplicitFalse(paths: {
  configPath: string
  mirrorPath: string
}): void {
  writeProfile(paths, { language: 'en', enableSteamNativeInstall: false })
}

function writeProfile(
  paths: { configPath: string; mirrorPath: string },
  defaultSettings: Record<string, unknown>
): void {
  mkdirSync(dirname(paths.configPath), { recursive: true })
  mkdirSync(dirname(paths.mirrorPath), { recursive: true })
  writeFileSync(
    paths.configPath,
    JSON.stringify({ version: 'v0', defaultSettings })
  )
  writeFileSync(
    paths.mirrorPath,
    JSON.stringify({ settings: { ...defaultSettings } })
  )
}

describe('quick 261024-exo: enableSteamNativeInstall defaults ON, explicit false is respected', () => {
  let paths: { configPath: string; mirrorPath: string }

  beforeAll(() => {
    const probe = launch()
    paths = { configPath: probe.configPath, mirrorPath: probe.mirrorPath }
    const tmpRoot = realpathSync(tmpdir())
    for (const target of [paths.configPath, paths.mirrorPath]) {
      const real = realpathOfNearestAncestor(dirname(target))
      expect(real === tmpRoot || real.startsWith(tmpRoot + sep)).toBe(true)
    }
  })

  beforeEach(() => {
    for (const target of [paths.configPath, paths.mirrorPath]) {
      rmSync(target, { force: true })
    }
  })

  it('the factory default is true', () => {
    expect(launch().getFactoryDefaults().enableSteamNativeInstall).toBe(true)
  })

  it('a fresh profile (no config.json) reads true from getSettings and requestAppSettings', async () => {
    const first = launch()
    expect(first.getSettings().enableSteamNativeInstall).toBe(true)
    const requested = await first.requestAppSettings()
    expect(requested.enableSteamNativeInstall).toBe(true)
  })

  it('a profile written without the key reads true', async () => {
    writeProfileWithoutKey(paths)
    const first = launch()
    expect(first.getSettings().enableSteamNativeInstall).toBe(true)
    const requested = await first.requestAppSettings()
    expect(requested.enableSteamNativeInstall).toBe(true)
  })

  it('a profile with an explicit persisted false reads false, before and after a restart', () => {
    writeProfileWithExplicitFalse(paths)
    expect(launch().getSettings().enableSteamNativeInstall).toBe(false)
    expect(launch().getSettings().enableSteamNativeInstall).toBe(false)
  })

  it('setSetting(false) on a default profile survives a simulated restart in config.json and the mirror', async () => {
    writeProfileWithoutKey(paths)
    await launch().setSetting({
      appName: 'default',
      key: 'enableSteamNativeInstall',
      value: false
    })

    const second = launch()
    expect(second.getSettings().enableSteamNativeInstall).toBe(false)

    const config = readJson(paths.configPath) as {
      defaultSettings: Record<string, unknown>
    }
    const mirror = readJson(paths.mirrorPath) as {
      settings: Record<string, unknown>
    }
    expect(config.defaultSettings.enableSteamNativeInstall).toBe(false)
    expect(mirror.settings.enableSteamNativeInstall).toBe(false)
    expect(second.mirrorSettings()?.enableSteamNativeInstall).toBe(false)
  })
})
