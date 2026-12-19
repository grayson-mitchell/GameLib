/**
 * The settings-document seam (Phase 85 plan 15, D-01, research Pattern 3): `readSettingsDoc`,
 * `writeSettingsDoc`, `dropSettingsDoc` and the reset's `dropAllSettingsDocs` (C-WR-01), and
 * GameConfig reading on top of them (it has no write method since 98.1-06).
 *
 * Over the boot's root a per-game document is a mirror cell keyed `GamesConfig/<app>`: a write
 * through the seam is ONE `replace` frame, and GameConfig.getSettings sees it at once, before the
 * shell answers (no flag since 85-21, D-03). A caller with no root (a test) reads the file as it
 * stands and cannot write (85-23 deleted the TS writer). The Rust half (2-space bytes, the chain's
 * version, a set/delete/clear refused, a path-like app name refused) is `cargo test -p
 * gamelib-store host::doc_tests` and `cargo test --bin gamelib-shell store_frame`.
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
import type { AppSettings } from 'common/types'
import { createGameConfigs } from '../../game_config'
import {
  dropAllSettingsDocs,
  dropSettingsDoc,
  readSettingsDoc,
  settingsDocExists,
  writeSettingsDoc
} from '../settingsDocs'
import type { StoreFrame, StoreFrameSink } from '../storeFrames'
import type { StoreBootEnv } from '../storeRoot'
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { createTestAppPaths } from '../../testUtils/testAppPaths'
import { createTestAppRuntime } from '../../testUtils/testAppRuntime'
import { fakeSafetyRustInvoke } from '../../testUtils/fakeSafetyRust'
import { uninstallGameCallback } from '../../utils/uninstaller'
import { resetHeroic } from '../../utils'
import { isStoreMirrorEvent, type StoreMirrorEvent } from '../mirrorCell'
import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { RequestRustInvoke } from '../../host'
import { RUST_SAFETY_REMOVE_TREE } from 'common/types/sidecarTransport'

const APP = '1245620'

/** The global defaults GameConfig.readSettings destructures (only what it reads). */
const GLOBAL = {
  getSettings: () =>
    ({
      enviromentOptions: [],
      wrapperOptions: [],
      wineVersion: { bin: '/wine', name: 'wine', type: 'wine' },
      winePrefix: '/prefixes/shared',
      wineCrossoverBottle: 'GameLib',
      maxSharpness: 2,
      language: 'en'
    }) as unknown as AppSettings
}

/** A sink that records every frame and never answers: every write stays pending. */
function silentSink(frames: StoreFrame[]): StoreFrameSink {
  return { send: (frame) => frames.push(frame) }
}

let userData: string
beforeEach(() => {
  userData = mkdtempSync(join(tmpdir(), 'gamelib-settings-docs-'))
})
afterEach(() => {
  rmSync(userData, { recursive: true, force: true })
})

const gamesConfig = () => join(userData, 'GamesConfig')
const gamePath = (app = APP) => join(gamesConfig(), `${app}.json`)
const configPath = () => join(userData, 'config.json')

function paths() {
  return {
    configPath: configPath(),
    gamesConfigPath: gamesConfig(),
    sharedWinePrefix: '/prefixes/shared',
    userHome: '/home/u'
  }
}

/** A root over `userData`, its frames, and a per-game registry built on it (the boot's wiring). */
function build(
  opts: {
    silent?: boolean
    boot?: StoreBootEnv
  } = {}
) {
  const frames: StoreFrame[] = []
  const root = createTestStoreRoot(userData, {
    ...(opts.silent
      ? { frameSink: silentSink(frames) }
      : { recordFrames: frames }),
    ...(opts.boot ? { boot: opts.boot } : {})
  })
  const gameConfigs = createGameConfigs({
    config: GLOBAL,
    root,
    paths: paths()
  })
  return { root, frames, gameConfigs }
}

/** An existing global document. */
function seedGlobal() {
  writeFileSync(
    configPath(),
    JSON.stringify(
      { defaultSettings: { language: 'en' }, version: 'v2' },
      null,
      2
    )
  )
}

/** One per-game document, written through the seam. */
function writeGame(
  root: ReturnType<typeof build>['root'],
  settings: Record<string, unknown>
) {
  writeSettingsDoc(root, gamePath(), {
    [APP]: settings,
    version: 'v2',
    explicit: true
  })
}

describe('the tracer: one per-game setting end to end', () => {
  it('a write is one replace frame on GamesConfig/<app> and GameConfig sees it before any ack', async () => {
    seedGlobal()
    const { root, frames, gameConfigs } = build({ silent: true })
    const game = gameConfigs.get(APP)
    // The first read finds no document: the defaults of a new game, and nothing written.
    expect((await game.getSettings()).disableUMU).toBe(false)
    expect(frames).toEqual([])

    writeGame(root, { maxSharpness: 7 })

    expect(frames).toHaveLength(1)
    const [frame] = frames as [StoreFrame]
    expect(frame).toMatchObject({
      kind: 'store',
      store: `GamesConfig/${APP}`,
      op: 'replace'
    })
    expect(frame.key).toBeUndefined()

    // Nothing answered the frame and nothing is on disk, yet the setting reads back (read-your-writes).
    expect(existsSync(gamePath())).toBe(false)
    expect((await game.getSettings()).maxSharpness).toBe(7)
    expect(
      readSettingsDoc(build({ silent: true }).root, gamePath())
    ).toBeUndefined()
  })

  it('the shell-side bytes are two-space JSON with no trailing newline and read back through the helper', async () => {
    seedGlobal()
    const { root, frames } = build()
    writeGame(root, { maxSharpness: 9 })

    expect(frames.map((f) => [f.store, f.op])).toEqual([
      [`GamesConfig/${APP}`, 'replace']
    ])
    const text = readFileSync(gamePath(), 'utf8')
    const doc = JSON.parse(text) as Record<string, unknown>
    expect(text).toBe(JSON.stringify(doc, null, 2))
    expect(text.endsWith('\n')).toBe(false)
    expect(text.startsWith(`{\n  "${APP}": {\n    `)).toBe(true)
    expect(doc.version).toBe('v2')

    // A fresh registry over the same root reads the document through the cell; a fresh root
    // (a later boot) reads it from disk.
    const again = createGameConfigs({
      config: GLOBAL,
      root: createTestStoreRoot(userData),
      paths: paths()
    })
    expect((await again.get(APP).getSettings()).maxSharpness).toBe(9)
  })

  it('a document the shell reported read-only at boot takes no write and sends nothing', () => {
    seedGlobal()
    const { root, frames } = build({
      silent: true,
      boot: {
        readOnly: new Map([[`GamesConfig/${APP}`, 'newer' as const]]),
        startEmpty: new Set()
      }
    })
    writeGame(root, { maxSharpness: 4 })
    expect(frames).toEqual([])
  })

  it('without a root (a test caller) a write throws: no frame, and no TS writer', () => {
    seedGlobal()
    mkdirSync(gamesConfig(), { recursive: true })
    expect(() => writeSettingsDoc({}, gamePath(), {})).toThrow(
      /needs the store root/
    )
    expect(existsSync(gamePath())).toBe(false)
  })
})

describe('readSettingsDoc / writeSettingsDoc / dropSettingsDoc', () => {
  it('a missing Rust-owned document reads as absent and creates no cell', () => {
    const { root } = build({ silent: true })
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
    expect(settingsDocExists(root, gamePath())).toBe(false)
    expect(root.mirrors.peek(gamePath())).toBeUndefined()
  })

  it('a written document exists before it is applied and reads back whole', () => {
    const { root, frames } = build({ silent: true })
    writeSettingsDoc(root, configPath(), {
      defaultSettings: { language: 'de' },
      version: 'v2'
    })
    expect(frames.map((f) => [f.store, f.op])).toEqual([
      ['settings/global', 'replace']
    ])
    expect(settingsDocExists(root, configPath())).toBe(true)
    expect(readSettingsDoc(root, configPath())).toEqual({
      defaultSettings: { language: 'de' },
      version: 'v2'
    })
  })

  it('dropSettingsDoc forgets the cell, so a later read goes to disk (absent after a removal)', () => {
    const { root } = build()
    writeSettingsDoc(root, gamePath(), {
      [APP]: { maxSharpness: 1 },
      version: 'v2'
    })
    expect(readSettingsDoc(root, gamePath())).toBeDefined()
    rmSync(gamePath())
    // The cell still holds the deleted document until it is dropped.
    expect(readSettingsDoc(root, gamePath())).toBeDefined()
    expect(dropSettingsDoc(root, gamePath())).toBe(true)
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
    expect(dropSettingsDoc(root, gamePath())).toBe(false)
  })

  it('a path that is not a settings document is read from the file and takes no write', () => {
    const { root, frames } = build({ silent: true })
    const elsewhere = join(userData, 'other', 'config.json')
    mkdirSync(join(userData, 'other'))
    writeFileSync(elsewhere, JSON.stringify({ version: 'v2' }))
    expect(readSettingsDoc(root, elsewhere)).toEqual({ version: 'v2' })
    expect(() => writeSettingsDoc(root, elsewhere, { version: 'v3' })).toThrow(
      /needs the store root/
    )
    expect(frames).toEqual([])
  })

  it('without a root a corrupt document throws, as the direct reads did', () => {
    const docs = {}
    mkdirSync(gamesConfig())
    writeFileSync(gamePath(), '{not json')
    expect(() => readSettingsDoc(docs, gamePath())).toThrow()
    expect(dropSettingsDoc(docs, gamePath())).toBe(false)
  })
})

/**
 * T-85-38, the TS half: an uninstall whose settings removal reports `removed` drops the document's
 * cell, so this process stops serving the deleted settings and the next read goes to disk. The
 * Rust half (eviction of open and queued stores, nothing recreated, the drain included) is `cargo
 * test --bin gamelib-shell safety`.
 */
describe('uninstall drops the settings cell when the removal reports removed (T-85-38)', () => {
  function uninstallDeps(
    root: ReturnType<typeof build>['root'],
    requestRustInvoke: RequestRustInvoke,
    gameConfigs?: ReturnType<typeof build>['gameConfigs']
  ) {
    const game = {
      uninstall: async () => ({}),
      getSettings: async () => ({ winePrefix: '' }),
      getGameInfo: () => ({ title: 'Game' })
    }
    return {
      libraryManagers: {
        sideload: {
          getGame: () => game,
          getListOfGames: () => []
        }
      },
      paths: createTestAppPaths(userData, {
        configPath: configPath(),
        gamesConfigPath: gamesConfig()
      }),
      sendFrontendMessage: jest.fn(),
      notifications: { show: jest.fn() },
      config: {
        getSettings: () => ({ defaultInstallPath: '', sharedWinePrefix: '' })
      },
      requestRustInvoke,
      appRuntime: createTestAppRuntime(),
      storeRoot: root,
      gameConfigs
    } as unknown as Parameters<typeof uninstallGameCallback>[0]
  }

  it('a removed settings document reads absent afterwards; the cell is gone', async () => {
    seedGlobal()
    const { root } = build()
    writeGame(root, { maxSharpness: 3 })
    expect(existsSync(gamePath())).toBe(true)
    expect(root.mirrors.peek(gamePath())).toBeDefined()

    const { requestRustInvoke, calls } = fakeSafetyRustInvoke()
    await uninstallGameCallback(
      uninstallDeps(root, requestRustInvoke),
      undefined,
      APP,
      'sideload',
      false,
      true
    )

    const removal = calls.find((c) => c.channel === RUST_SAFETY_REMOVE_TREE)
    expect(JSON.stringify(removal?.args)).toContain(`${APP}.json`)
    expect(existsSync(gamePath())).toBe(false)
    expect(root.mirrors.peek(gamePath())).toBeUndefined()
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
  })

  it('a removed settings document also drops the GameConfig instance, and its old overrides are gone (C-WR-02)', async () => {
    seedGlobal()
    const { root, gameConfigs } = build()
    const before = gameConfigs.get(APP)
    writeGame(root, { maxSharpness: 3 })
    expect((await before.getSettings()).maxSharpness).toBe(3)

    const { requestRustInvoke } = fakeSafetyRustInvoke()
    await uninstallGameCallback(
      uninstallDeps(root, requestRustInvoke, gameConfigs),
      undefined,
      APP,
      'sideload',
      false,
      true
    )

    const after = gameConfigs.get(APP)
    expect(after).not.toBe(before)
    expect((await after.getSettings()).maxSharpness).not.toBe(3)
  })

  it('a written-but-unapplied document is sent for removal and its cell dropped too', async () => {
    seedGlobal()
    const { root, frames } = build({ silent: true })
    writeGame(root, { maxSharpness: 3 })
    expect(frames).toHaveLength(1)
    expect(existsSync(gamePath())).toBe(false)

    const { requestRustInvoke, calls } = fakeSafetyRustInvoke()
    await uninstallGameCallback(
      uninstallDeps(root, requestRustInvoke),
      undefined,
      APP,
      'sideload',
      false,
      true
    )
    const removal = calls.find((c) => c.channel === RUST_SAFETY_REMOVE_TREE)
    expect(JSON.stringify(removal?.args)).toContain(`${APP}.json`)
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
  })

  it('a refused removal keeps the cell and the settings', async () => {
    seedGlobal()
    const { root } = build()
    writeGame(root, { maxSharpness: 3 })
    const { requestRustInvoke } = fakeSafetyRustInvoke({
      checkVerdict: 'no',
      reason: 'nested-known-install'
    })
    await uninstallGameCallback(
      uninstallDeps(root, requestRustInvoke),
      undefined,
      APP,
      'sideload',
      false,
      true
    )
    expect(existsSync(gamePath())).toBe(true)
    expect(root.mirrors.peek(gamePath())).toBeDefined()
    expect(
      (readSettingsDoc(root, gamePath())?.[APP] as Record<string, unknown>)
        .maxSharpness
    ).toBe(3)
  })
})

/**
 * C-WR-01, the TS half: a reset whose removal reports `removed` drops every settings cell, so this
 * process stops serving the deleted documents and the next write, which the shell acks at rev 1
 * after it evicted the stores, is not swallowed as a no-op. A silent sink with hand-written acks
 * arms the bug: the disk sink keeps a rev counter that survives the deletion and would ack at N+1.
 */
describe('the shell drops a document it deleted itself (98.2-10)', () => {
  // The exact payload `uninstall_native` sends after its guarded removal of the settings.
  const dropped = {
    store: `GamesConfig/${APP}`,
    rev: 0,
    op: 'dropped'
  } as const

  it('is a storeMirrorEvent the channel schema and the sidecar both take', () => {
    expect(
      sidecarInternalSendArgs.storeMirrorEvent.safeParse([dropped]).success
    ).toBe(true)
    expect(isStoreMirrorEvent(dropped)).toBe(true)
  })

  it('no cell serves the removed document afterwards', () => {
    seedGlobal()
    const { root } = build()
    writeGame(root, { maxSharpness: 3 })
    rmSync(gamePath())
    // The shell's own eviction tells this process nothing: the cell still answers.
    expect(readSettingsDoc(root, gamePath())).toBeDefined()

    expect(root.mirrors.applyEvent(dropped)).toBe(true)

    expect(root.mirrors.peek(gamePath())).toBeUndefined()
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
    // a repeat, or one for a document never read, finds no cell
    expect(root.mirrors.applyEvent(dropped)).toBe(false)
  })
})

describe('reset drops every settings cell when the removal reports removed (C-WR-01)', () => {
  const OTHER = '2050650'
  const WIKI = 'store_cache/wikigameinfo'

  beforeEach(() => {
    jest.useFakeTimers({
      doNotFake: ['nextTick', 'setImmediate', 'queueMicrotask']
    })
  })
  afterEach(() => {
    jest.useRealTimers()
  })

  function resetDeps(
    root: ReturnType<typeof build>['root'],
    requestRustInvoke: RequestRustInvoke
  ) {
    const appState = { relaunch: jest.fn(), quit: jest.fn() }
    const deps = {
      appState,
      paths: createTestAppPaths(userData, {
        appFolder: userData,
        configPath: configPath(),
        gamesConfigPath: gamesConfig()
      }),
      config: {
        getSettings: () => ({ defaultInstallPath: '', sharedWinePrefix: '' })
      },
      libraryManagers: {},
      requestRustInvoke,
      sendFrontendMessage: jest.fn(),
      storeRoot: root
    } as unknown as Parameters<typeof resetHeroic>[0]
    return { deps, appState }
  }

  const ack = (
    root: ReturnType<typeof build>['root'],
    frame: StoreFrame,
    rev: number
  ) =>
    root.mirrors.applyEvent({
      store: frame.store,
      rev,
      op: 'applied',
      originSeq: frame.seq
    } as StoreMirrorEvent)

  /** The global document and two game documents, written through the cells and acked at rev 3. */
  function populate() {
    mkdirSync(gamesConfig())
    writeFileSync(configPath(), '{"version":"v2"}')
    writeFileSync(gamePath(), '{}')
    writeFileSync(gamePath(OTHER), '{}')
    const built = build({ silent: true })
    const { root, frames } = built
    const docs = [configPath(), gamePath(), gamePath(OTHER)]
    for (const path of docs) {
      const before = frames.length
      writeSettingsDoc(root, path, { marker: path })
      ack(root, frames[before] as StoreFrame, 3)
    }
    for (const path of docs) {
      expect(root.mirrors.peek(path)?.baseRev).toBe(3)
      expect(readSettingsDoc(root, path)).toEqual({ marker: path })
    }
    return { ...built, docs }
  }

  it('drops the global and every per-game cell; a write acked at rev 1 afterwards stays visible', async () => {
    const { root, frames, docs } = populate()
    const { requestRustInvoke, calls } = fakeSafetyRustInvoke()
    const { deps, appState } = resetDeps(root, requestRustInvoke)

    await resetHeroic(deps)

    expect(calls.some((c) => c.channel === RUST_SAFETY_REMOVE_TREE)).toBe(true)
    expect(existsSync(configPath())).toBe(false)
    expect(existsSync(gamesConfig())).toBe(false)
    for (const path of docs) {
      expect(root.mirrors.peek(path)).toBeUndefined()
      expect(readSettingsDoc(root, path)).toBeUndefined()
      expect(settingsDocExists(root, path)).toBe(false)
    }
    expect(appState.relaunch).not.toHaveBeenCalled()

    jest.advanceTimersByTime(1000)
    expect(appState.relaunch).toHaveBeenCalledTimes(1)
    expect(appState.quit).toHaveBeenCalledTimes(1)

    // The shell restarted the evicted store's revs, so the next write is acked at rev 1.
    mkdirSync(gamesConfig())
    const fresh = { maxSharpness: 9 }
    writeSettingsDoc(root, gamePath(), fresh)
    const frame = frames[frames.length - 1] as StoreFrame
    expect(frame.store).toBe(`GamesConfig/${APP}`)
    expect(frame.op).toBe('replace')
    expect(ack(root, frame, 1)).toBe(true)
    expect(readSettingsDoc(root, gamePath())).toEqual(fresh)
    const cell = root.mirrors.peek(gamePath())
    expect(cell?.baseRev).toBe(1)
    expect(cell?.pendingCount).toBe(0)
  })

  it('a refused reset keeps every cell, its data and the files, and schedules no relaunch', async () => {
    const { root, docs } = populate()
    const cells = docs.map((path) => root.mirrors.peek(path))
    const { requestRustInvoke } = fakeSafetyRustInvoke({
      checkVerdict: 'no',
      reason: 'nested-known-install'
    })
    const { deps, appState } = resetDeps(root, requestRustInvoke)

    await resetHeroic(deps)

    expect(existsSync(configPath())).toBe(true)
    expect(existsSync(gamePath())).toBe(true)
    docs.forEach((path, i) => {
      expect(root.mirrors.peek(path)).toBe(cells[i])
      expect(readSettingsDoc(root, path)).toEqual({ marker: path })
    })
    jest.advanceTimersByTime(1000)
    expect(appState.relaunch).not.toHaveBeenCalled()
    expect(appState.quit).not.toHaveBeenCalled()
  })

  it('leaves a cell docKeyOf does not recognise alone', async () => {
    const { root } = populate()
    const wikiPath = join(userData, 'store_cache', 'wikigameinfo.json')
    const wiki = root.mirrors.cellFor({
      path: wikiPath,
      storeKey: WIKI,
      dotPaths: true
    })
    const { requestRustInvoke } = fakeSafetyRustInvoke()
    const { deps } = resetDeps(root, requestRustInvoke)

    await resetHeroic(deps)

    expect(root.mirrors.peek(configPath())).toBeUndefined()
    expect(root.mirrors.peek(wikiPath)).toBe(wiki)
  })

  it('dropAllSettingsDocs: 0 for a root without userData or mirrors; counts only the settings cells', () => {
    expect(dropAllSettingsDocs({})).toBe(0)
    const { root } = build({ silent: true })
    expect(dropAllSettingsDocs({ userData })).toBe(0)
    expect(dropAllSettingsDocs({ mirrors: root.mirrors })).toBe(0)

    const wikiPath = join(userData, 'store_cache', 'wikigameinfo.json')
    root.mirrors.cellFor({
      path: configPath(),
      storeKey: 'settings/global',
      dotPaths: true
    })
    root.mirrors.cellFor({
      path: gamePath(),
      storeKey: `GamesConfig/${APP}`,
      dotPaths: true
    })
    const wiki = root.mirrors.cellFor({
      path: wikiPath,
      storeKey: WIKI,
      dotPaths: true
    })

    expect(dropAllSettingsDocs(root)).toBe(2)
    expect(root.mirrors.peek(wikiPath)).toBe(wiki)
    expect(dropAllSettingsDocs(root)).toBe(0)
  })
})
