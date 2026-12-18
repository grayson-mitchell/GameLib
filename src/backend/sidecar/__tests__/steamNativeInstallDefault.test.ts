/**
 * Quick 261024-exo: `AppSettings.enableSteamNativeInstall` ("Download Steam
 * games directly in GameLib") defaults to ON. An absent key reads true; a
 * persisted explicit false is ALWAYS respected, across a simulated restart.
 *
 * Same harness as `dismissedSignInNoticesSetting.test.ts`: the REAL
 * `backend/config` and `configStore` over a disposable
 * per-file profile; each "launch" is a fresh module graph. No child process
 * is spawned, so no fake-HOME profile is needed.
 *
 * The write and the renderer's read are the Rust shell's since 98.1-07
 * (`setSetting` and `requestAppSettings` are native `settings` channels):
 * that a `false` written through them lands in both documents and reads back is
 * `settings_native.rs`'s tests.
 */
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { existsSync, mkdirSync, realpathSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { dirname, sep } from 'path'
import { createStoreRegistry } from 'backend/stores/storeRegistry'

jest.mock('backend/utils/compatibility_layers', () => ({
  ...jest.requireActual('backend/utils/compatibility_layers'),
  getDefaultWineBinary: () => ({ bin: '', name: 'Wine - Test', type: 'wine' })
}))

interface Launch {
  /** `config.getSettings()` off the real file. */
  getSettings: () => Record<string, unknown>
  /** `config.getFactoryDefaults()`. */
  getFactoryDefaults: () => Record<string, unknown>
  configPath: string
  mirrorPath: string
}

/** One launch of the app: a fresh module graph over whatever is on disk. */
function launch(): Launch {
  let l!: Launch
  jest.isolateModules(() => {
    /* eslint-disable @typescript-eslint/no-require-imports */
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

    // The path comes off the live store instance (conf's own `path`), never reconstructed by hand.
    const mirrorPath = (configStore as unknown as { store: { path: string } })
      .store.path

    l = {
      getSettings: () => config.getSettings(),
      getFactoryDefaults: () => config.getFactoryDefaults(),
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

  it('a fresh profile (no config.json) reads true from getSettings', () => {
    expect(launch().getSettings().enableSteamNativeInstall).toBe(true)
  })

  it('a profile written without the key reads true', () => {
    writeProfileWithoutKey(paths)
    expect(launch().getSettings().enableSteamNativeInstall).toBe(true)
  })

  it('a profile with an explicit persisted false reads false, before and after a restart', () => {
    writeProfileWithExplicitFalse(paths)
    expect(launch().getSettings().enableSteamNativeInstall).toBe(false)
    expect(launch().getSettings().enableSteamNativeInstall).toBe(false)
  })
})
