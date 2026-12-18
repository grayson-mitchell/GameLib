/**
 * Phase 49 Plan 07 (D-10): the persisted per-store dismissed set is the
 * `AppSettings.dismissedSignInNotices` key, factory default `[]`.
 *
 * Same harness as `focusRowFirstLaunchHydration.test.ts`: the REAL
 * `backend/config`, `configStore`, `settingsFlowRegistration` and platform
 * registries over a disposable per-file profile; each "launch" is a fresh
 * module graph (`jest.isolateModules`) and the disk is the only state carried
 * between launches.
 *
 * Mocked, and why: `backend/storeManagers`, `steam/state` and `backend/game_config`
 * sit only on the per-game branch of the settings
 * channels, which this suite never takes; `getDefaultWineBinary` is host discovery and
 * non-deterministic across machines.
 *
 * The two-store hazard (`common/focusRowMigration.ts`, CR-01) is CHECKED here,
 * not assumed: an absent key is `[]` on both sides, and a write lands in both
 * `config.json` and the `store/config.json` `settings` mirror the renderer seeds
 * from.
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
  /** The launch's global config `getSettings()` off the real file. */
  getSettings: () => Record<string, unknown>
  /** The launch's global config `getFactoryDefaults()`. */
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

/** A profile written before this key existed: no `dismissedSignInNotices` anywhere. */
function writeProfileWithoutKey(paths: {
  configPath: string
  mirrorPath: string
}): void {
  mkdirSync(dirname(paths.configPath), { recursive: true })
  mkdirSync(dirname(paths.mirrorPath), { recursive: true })
  writeFileSync(
    paths.configPath,
    JSON.stringify({ version: 'v0', defaultSettings: { language: 'en' } })
  )
  writeFileSync(
    paths.mirrorPath,
    JSON.stringify({ settings: { language: 'en' } })
  )
}

describe('D-10: AppSettings.dismissedSignInNotices persists, defaults to [], survives a restart', () => {
  let paths: { configPath: string; mirrorPath: string }

  beforeAll(() => {
    // Containment guard, BEFORE any write: resolving paths writes nothing.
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

  it('the factory defaults carry an empty dismissed set', () => {
    expect(launch().getFactoryDefaults().dismissedSignInNotices).toEqual([])
  })

  it('an existing profile without the key reads [] with no migration', async () => {
    writeProfileWithoutKey(paths)
    const first = launch()

    expect(first.getSettings().dismissedSignInNotices).toEqual([])
    const requested = await first.requestAppSettings()
    expect(requested.dismissedSignInNotices).toEqual([])
    // Both sides of the two-store hazard agree: the mirror has no key, and the
    // renderer's `normalizeSignInDismissals(undefined)` is [] as well.
    expect(first.mirrorSettings()?.dismissedSignInNotices).toBeUndefined()
  })

  it('a value written through setSetting survives a simulated restart', async () => {
    writeProfileWithoutKey(paths)
    const first = launch()
    await first.setSetting({
      appName: 'default',
      key: 'dismissedSignInNotices',
      value: ['gog']
    })

    // Launch 2: a fresh GlobalConfig instance over the same disk.
    const second = launch()
    expect(second.getSettings().dismissedSignInNotices).toEqual(['gog'])
  })

  it('setSetting lands the value in BOTH config.json and the settings mirror the renderer seeds from', async () => {
    writeProfileWithoutKey(paths)
    await launch().setSetting({
      appName: 'default',
      key: 'dismissedSignInNotices',
      value: ['gog', 'steam']
    })

    const config = readJson(paths.configPath) as {
      defaultSettings: Record<string, unknown>
    }
    const mirror = readJson(paths.mirrorPath) as {
      settings: Record<string, unknown>
    }
    expect(config.defaultSettings.dismissedSignInNotices).toEqual([
      'gog',
      'steam'
    ])
    expect(mirror.settings.dismissedSignInNotices).toEqual(['gog', 'steam'])

    // The renderer's module-scope seed on the next launch reads the mirror.
    expect(launch().mirrorSettings()?.dismissedSignInNotices).toEqual([
      'gog',
      'steam'
    ])
  })
})
