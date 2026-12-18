/**
 * The settings family moves to the Rust owner, last (Phase 85 plan 15, FND-06, D-01).
 *
 * The three settings stores are mirror-backed and every write is a frame for the shell's single
 * writer (no flag and no conf owner since 85-21, D-03): the renderer's settings mirror
 * `store/config.json` (configStore, a store-flavour file: `set` frames), the global document
 * `config.json` and every per-game `GamesConfig/<app>.json` (whole-document `replace` frames,
 * settingsDocs.ts). This suite covers GlobalConfig on the seam and the two direct per-game readers
 * (engine, Steam title). The Rust half (boot migration of older documents with backups, the boot bound,
 * the document keys) is `cargo test --bin gamelib-shell store_boot`; the boot's fresh-profile write and
 * settings mirror resync are Rust's too (98.1-04, `cargo test --bin gamelib-shell settings_native`).
 */
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import tableFile from 'common/types/ipc/storeTable.json'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createGlobalConfig } from '../../config'
import { readStoredTitleConfig } from '../../storeManagers/steam/titleSettings'
import { createStores } from '../createStores'
import { writeSettingsDoc } from '../settingsDocs'
import { createStoreRegistry } from '../storeRegistry'
import {
  isRustOwnedStoreKey,
  type StoreFrame,
  type StoreFrameSink
} from '../storeFrames'
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'

const SETTINGS_ROWS = tableFile.rows.filter((row) => row.family === 'settings')

/** A sink that records every frame and never answers: every write stays pending. */
function silentSink(frames: StoreFrame[]): StoreFrameSink {
  return { send: (frame) => frames.push(frame) }
}

let userData: string
beforeEach(() => {
  userData = mkdtempSync(join(tmpdir(), 'gamelib-settings-family-'))
})
afterEach(() => {
  rmSync(userData, { recursive: true, force: true })
})

const configPath = () => join(userData, 'config.json')
const gamesConfig = () => join(userData, 'GamesConfig')

function paths() {
  return createTestAppPaths(userData, {
    configPath: configPath(),
    gamesConfigPath: gamesConfig(),
    sharedWinePrefix: join(userData, 'prefixes'),
    userHome: userData
  })
}

/** The boot's wiring over one root: the stores, the global config built on the root, the frames. */
function build(opts: { silent?: boolean } = {}) {
  const frames: StoreFrame[] = []
  const root = createTestStoreRoot(
    userData,
    opts.silent ? { frameSink: silentSink(frames) } : { recordFrames: frames }
  )
  const stores = createStores({ registry: createStoreRegistry(), root })
  const config = () =>
    createGlobalConfig({
      requestRustInvoke: jest.fn(),
      root,
      paths: paths()
    })
  return { root, stores, frames, config }
}

function seedGlobal(defaultSettings: Record<string, unknown>) {
  writeFileSync(
    configPath(),
    JSON.stringify({ defaultSettings, version: 'v2' }, null, 2)
  )
}

describe(`the settings family (${SETTINGS_ROWS.length} settings rows)`, () => {
  it('names the three settings rows', () => {
    expect(SETTINGS_ROWS.map((row) => row.key).sort()).toEqual([
      'settings/game',
      'settings/global',
      'store/config'
    ])
  })

  it('owns configStore, config.json and GamesConfig/<app>', () => {
    for (const key of ['store/config', 'settings/global', 'GamesConfig/480']) {
      expect(isRustOwnedStoreKey(key)).toBe(true)
    }
  })

  it('configStore is mirror-backed (a set frame)', () => {
    const rust = build()
    rust.stores.kvs.configStore.set('settings', { language: 'de' } as never)
    expect(rust.frames.map((f) => [f.store, f.op, f.key])).toEqual([
      ['store/config', 'set', 'settings']
    ])
    // The disk sink stands in for the shell: tab-indented with the version envelope, as conf wrote.
    const text = readFileSync(join(userData, 'store', 'config.json'), 'utf8')
    expect(text).toContain('\t"settings": {\n\t\t"language": "de"\n\t}')
    expect(text).toContain('"__internal__"')
  })
})

describe('GlobalConfig on the settings-document seam', () => {
  it('a fresh profile sends no frame and getSettings answers the factory defaults (98.1-04)', () => {
    const { frames, config } = build({ silent: true })
    expect(existsSync(configPath())).toBe(false)

    const global = config()

    // The shell writes a fresh profile's config.json at boot; the TS only reads.
    expect(global.getSettings()).toEqual(global.getFactoryDefaults())
    expect(frames).toEqual([])
    expect(existsSync(configPath())).toBe(false)
  })

  it('an existing config.json is read through readSettingsDoc; a setSetting flush is one replace with the whole document', () => {
    seedGlobal({ language: 'de', maxWorkers: 3 })
    const { frames, config, stores } = build({ silent: true })
    const global = config()
    expect(frames).toEqual([])
    expect(global.getSettings().language).toBe('de')

    global.setSetting('maxWorkers', 8, { configStore: stores.kvs.configStore })

    expect(frames.map((f) => [f.store, f.op])).toEqual([
      ['store/config', 'set'],
      ['settings/global', 'replace']
    ])
    const doc = JSON.parse(frames[1]?.valueJson as string) as {
      defaultSettings: Record<string, unknown>
      version: string
    }
    expect(doc.version).toBe('v2')
    expect(doc.defaultSettings.maxWorkers).toBe(8)
    expect(doc.defaultSettings.language).toBe('de')
    // The file on disk is still the seeded one: the write is pending, the read is from memory.
    expect(
      JSON.parse(readFileSync(configPath(), 'utf8')).defaultSettings
    ).toEqual({ language: 'de', maxWorkers: 3 })
    expect(global.getSettings().maxWorkers).toBe(8)
  })
})

describe('the direct per-game readers see a document written a moment earlier', () => {
  const APP = '1245620'
  const gameDoc = (override: string) => ({
    [APP]: { engineOverride: override, steamOverlayOverride: 'off' },
    version: 'v2',
    explicit: true
  })

  it('steam readStoredTitleConfig reads (the generic engineOverride key and the Steam keys alike) through the cell before any ack', () => {
    const { root, frames } = build({ silent: true })
    const path = join(gamesConfig(), `${APP}.json`)
    writeSettingsDoc(root, path, gameDoc('automatic'))
    expect(frames.map((f) => [f.store, f.op])).toEqual([
      [`GamesConfig/${APP}`, 'replace']
    ])
    expect(existsSync(path)).toBe(false)

    const read = () =>
      readStoredTitleConfig(APP, {
        paths: { gamesConfigPath: gamesConfig() },
        storeRoot: root
      })
    expect(read()?.engineOverride).toBe('automatic')
    expect(read()?.steamOverlayOverride).toBe('off')

    writeSettingsDoc(root, path, gameDoc('crossover'))
    expect(read()?.engineOverride).toBe('crossover')
  })

  it('without the root (a test caller) they read the file, as before', () => {
    mkdirSync(gamesConfig(), { recursive: true })
    writeFileSync(
      join(gamesConfig(), `${APP}.json`),
      JSON.stringify(gameDoc('automatic'), null, 2)
    )
    const read = readStoredTitleConfig(APP, {
      paths: { gamesConfigPath: gamesConfig() }
    })
    expect(read?.engineOverride).toBe('automatic')
    expect(read?.steamOverlayOverride).toBe('off')
  })
})
