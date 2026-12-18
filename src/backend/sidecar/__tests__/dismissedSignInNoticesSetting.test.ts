/**
 * Phase 49 Plan 07 (D-10): the persisted per-store dismissed set is the
 * `AppSettings.dismissedSignInNotices` key, factory default `[]`.
 *
 * The REAL `backend/config` and `configStore` over a disposable per-file profile;
 * each "launch" is a fresh module graph (`jest.isolateModules`) and the disk is the
 * only state carried between launches.
 *
 * `getDefaultWineBinary` is mocked: it is host discovery and non-deterministic
 * across machines.
 *
 * The write and the renderer's read are the Rust shell's since 98.1-07
 * (`setSetting` and `requestAppSettings` are native `settings` channels): that a
 * write lands in both `config.json` and the `store/config.json` `settings` mirror
 * (the two-store hazard, `common/focusRowMigration.ts`, CR-01), and that a read
 * answers `[]` for a profile without the key, are `settings_native.rs`'s tests.
 * What TypeScript still does is read the document, proved here.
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
  /** The launch's global config `getSettings()` off the real file. */
  getSettings: () => Record<string, unknown>
  /** The launch's global config `getFactoryDefaults()`. */
  getFactoryDefaults: () => Record<string, unknown>
  /** What the renderer's module-scope seed reads: `configStore.get_nodefault('settings')`. */
  mirrorSettings: () => Record<string, unknown> | undefined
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

/** A profile written before this key existed: no `dismissedSignInNotices` anywhere. */
function writeProfileWithoutKey(paths: {
  configPath: string
  mirrorPath: string
}): void {
  writeProfile(paths, { language: 'en' })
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

  it('an existing profile without the key reads [] with no migration', () => {
    writeProfileWithoutKey(paths)
    const first = launch()

    expect(first.getSettings().dismissedSignInNotices).toEqual([])
    // Both sides of the two-store hazard agree: the mirror has no key, and the
    // renderer's `normalizeSignInDismissals(undefined)` is [] as well.
    expect(first.mirrorSettings()?.dismissedSignInNotices).toBeUndefined()
  })

  it('a value stored in config.json is what the next launch reads', () => {
    writeProfile(paths, {
      language: 'en',
      dismissedSignInNotices: ['gog', 'steam']
    })

    expect(launch().getSettings().dismissedSignInNotices).toEqual([
      'gog',
      'steam'
    ])
    // The renderer's module-scope seed on the next launch reads the mirror.
    expect(launch().mirrorSettings()?.dismissedSignInNotices).toEqual([
      'gog',
      'steam'
    ])
  })
})
