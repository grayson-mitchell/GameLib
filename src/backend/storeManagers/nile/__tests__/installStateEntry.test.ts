/**
 * 90.3-11 (todo 23): after an Amazon install or uninstall, the nile library manager's `installState`
 * leaves the game's in-memory entry (what `getGameInfo` returns) and its entry in the stored library
 * list (what the renderer mirrors) saying what installed.json says, before the operation answers.
 * Until the next `refresh()` both stayed stale, so the page's refetch at `done` read installed=false.
 *
 * No module is mocked. The library manager and the game manager are real, and every collaborator
 * they call arrives through the ManagerDeps slice their constructors take, as in
 * installEndDiagnostics.test.ts. nile's installed.json and library.json are real files under a temp
 * AppPaths root, reached through `ManagerDeps.paths`. Sign-in comes from `stores.nile.configStore`.
 * The shortcut helpers reach Rust only through `deps.requestRustInvoke`, whose test-host default
 * resolves undefined. On Windows `setup()` runs for real and finds no fuel.json under the
 * never-created install path, so it takes its early return. The logger's transport is bound to a
 * recorder. `runRunnerCommand` is spied, so no binary is spawned and the fake-HOME rule does not apply.
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import type { ExecResult } from 'common/types'
import type { NileGameInfo } from 'common/types/nile'
import type { Stores } from 'backend/services/types'
import type { LogFrame } from 'common/types/sidecarTransport'
import { bindLogTransport, flushLogForwarder } from 'backend/logger'
import { getFileSize } from 'backend/utils'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'

import NileLibraryManager from '../library'
import NileGameManager from '../games'
import { deriveNilePaths } from '../constants'

const ROOT = mkdtempSync(join(tmpdir(), 'gamelib-nile-entry-'))
const PATHS = createTestAppPaths(ROOT)
const NILE = deriveNilePaths(PATHS)

const writeInstalled = (records: unknown[]) =>
  writeFileSync(NILE.nileInstalled, JSON.stringify(records))
const writeLibrary = (rows: unknown[]) =>
  writeFileSync(NILE.nileLibrary, JSON.stringify(rows))

const ID = 'amzn1.adg.product.entry'
const OTHER = 'amzn1.adg.product.other'
// Never created: on Windows the real setup() finds no fuel.json here and returns early.
const INSTALL_PATH = join(ROOT, 'games', 'Entry')

const INSTALLED_FIELDS = {
  is_installed: true,
  install: {
    install_path: INSTALL_PATH,
    install_size: getFileSize(1234),
    version: '1.0',
    platform: 'Windows'
  }
}
const NOT_INSTALLED_FIELDS = { is_installed: false, install: {} }

const frames: LogFrame[] = []
beforeAll(() => {
  mkdirSync(NILE.nileConfigPath, { recursive: true })
  bindLogTransport({
    send(frame, onWritten) {
      frames.push(frame)
      onWritten()
      return true
    },
    onReady() {
      // Never backed up.
    }
  })
})
afterAll(() => {
  rmSync(ROOT, { recursive: true, force: true })
})

/** The general-log lines sent so far, as message text. */
async function generalLines(): Promise<string[]> {
  await flushLogForwarder()
  return frames
    .flatMap((f) => f.batch)
    .filter((batch) => batch.target.kind === 'general')
    .flatMap((batch) =>
      batch.entries.map((entry) =>
        'line' in entry ? String(entry.line.msg) : entry.raw
      )
    )
}

const libraryRow = (id: string) => ({
  product: {
    id,
    title: `Game ${id}`,
    productDetail: {
      details: { shortDescription: '', developer: '', genres: [] },
      iconUrl: ''
    }
  }
})
const installedRecord = (id: string) => ({
  id,
  path: INSTALL_PATH,
  version: '1.0',
  size: 1234
})

interface Harness {
  mgr: NileLibraryManager
  game: NileGameManager
  /** Store writes and frontend pushes, in the order they happened. */
  events: string[]
  setCalls: () => number
  stored: () => NileGameInfo[]
  storedEntry: (id: string) => NileGameInfo | undefined
  seedStored: (list: NileGameInfo[]) => void
  installStoreDelete: jest.Mock
  /** Makes the next install or uninstall command answer with an error. */
  failCommands: () => void
}

function build(): Harness {
  const events: string[] = []
  const data = new Map<string, unknown>()
  const installStoreDelete = jest.fn()
  const libraryStore = {
    get: (key: string, fallback: unknown) =>
      data.has(key) ? data.get(key) : fallback,
    set: jest.fn((key: string, value: unknown) => {
      events.push('store.set')
      data.set(key, value)
    })
  }
  const nile = {
    configStore: {
      get: jest.fn(),
      set: jest.fn(),
      delete: jest.fn(),
      // Plain function, not jest.fn: the jest config sets resetMocks. NileUser.isLoggedIn reads this.
      get_nodefault: (key: string) =>
        key === 'userData' ? { id: 'u' } : undefined
    },
    installStore: {
      get: jest.fn(),
      set: jest.fn(),
      delete: installStoreDelete
    },
    libraryStore
  } as unknown as Stores['nile']

  const mgr = new NileLibraryManager(
    createTestManagerDeps({ paths: PATHS, stores: createTestStores({ nile }) })
  )
  let failing = false
  jest.spyOn(mgr, 'runRunnerCommand').mockImplementation((parts: string[]) => {
    const result: ExecResult = { stdout: '', stderr: '' }
    const isChange = parts[0] === 'install' || parts[0] === 'uninstall'
    if (isChange && failing) {
      return Promise.resolve({ ...result, error: 'nile exited with 1' })
    }
    if (parts[0] === 'install') writeInstalled([installedRecord(ID)])
    if (parts[0] === 'uninstall') writeInstalled([])
    return Promise.resolve(result)
  })

  const game = new NileGameManager(
    ID,
    createTestManagerDeps({
      paths: PATHS,
      config: {
        getSettings: () => ({ maxWorkers: 0, disableLogs: true })
      } as never,
      libraryManagers: { nile: mgr } as never,
      sendFrontendMessage: ((channel: string) => {
        events.push(`send:${channel}`)
      }) as never
    }) as never
  )
  jest.spyOn(game, 'addShortcuts').mockResolvedValue(undefined)

  const stored = () => (data.get('library') ?? []) as NileGameInfo[]
  return {
    mgr,
    game,
    events,
    setCalls: () => libraryStore.set.mock.calls.length,
    stored,
    storedEntry: (id) => stored().find((g) => g.app_name === id),
    seedStored: (list) => data.set('library', list),
    installStoreDelete,
    failCommands: () => {
      failing = true
    }
  }
}

beforeEach(() => {
  frames.length = 0
  writeInstalled([])
  writeLibrary([libraryRow(ID), libraryRow(OTHER)])
})

/** A harness whose library was refreshed once, with the game installed or not. */
async function refreshed(installed: boolean): Promise<Harness> {
  writeInstalled(installed ? [installedRecord(ID)] : [])
  const h = build()
  await h.mgr.refresh()
  // Forget the setup refresh's own store write, so each case counts only its own.
  jest.clearAllMocks()
  h.events.length = 0
  return h
}

describe('NileLibraryManager.installState keeps the entry and the stored entry in step', () => {
  it('installed: getGameInfo and the stored entry carry the install fields, one store write, other entries untouched', async () => {
    const h = await refreshed(false)
    const before = h.stored()
    const otherBefore = h.storedEntry(OTHER)
    expect(h.mgr.getGameInfo(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    writeInstalled([installedRecord(ID)])

    h.mgr.installState(ID, true)

    expect(h.mgr.getGameInfo(ID)).toMatchObject(INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(INSTALLED_FIELDS)
    expect(h.storedEntry(OTHER)).toBe(otherBefore)
    expect(h.stored()).not.toBe(before)
    expect(h.stored()).toHaveLength(before.length)
    expect(h.setCalls()).toBe(1)
  })

  it('not installed: getGameInfo and the stored entry drop the install fields, installStore.delete still runs', async () => {
    const h = await refreshed(true)
    expect(h.storedEntry(ID)).toMatchObject(INSTALLED_FIELDS)
    writeInstalled([])

    h.mgr.installState(ID, false)

    expect(h.mgr.getGameInfo(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.installStoreDelete).toHaveBeenCalledWith(ID)
    expect(h.setCalls()).toBe(1)
  })

  it('writes nothing when the stored entry already holds the same fields', async () => {
    const h = await refreshed(false)
    writeInstalled([installedRecord(ID)])
    h.mgr.installState(ID, true)
    expect(h.setCalls()).toBe(1)

    h.mgr.installState(ID, true)

    expect(h.setCalls()).toBe(1)
  })

  it('writes nothing when the stored list lacks the game, and still updates the in-memory entry', async () => {
    const h = await refreshed(false)
    h.seedStored(h.stored().filter((g) => g.app_name !== ID))
    writeInstalled([installedRecord(ID)])

    h.mgr.installState(ID, true)

    expect(h.setCalls()).toBe(0)
    expect(h.stored().map((g) => g.app_name)).toEqual([OTHER])
    expect(h.mgr.getGameInfo(ID)).toMatchObject(INSTALLED_FIELDS)
  })

  it('never writes the in-memory map: before the first refresh the stored list keeps every entry', () => {
    const h = build()
    // No refresh() ran, so the in-memory map is empty; the stored list holds both games.
    const list = [libraryRow(ID), libraryRow(OTHER)].map(
      (row) =>
        ({
          app_name: row.product.id,
          runner: 'nile',
          ...NOT_INSTALLED_FIELDS
        }) as unknown as NileGameInfo
    )
    h.seedStored(list)
    writeInstalled([installedRecord(ID)])

    h.mgr.installState(ID, true)

    expect(h.stored().map((g) => g.app_name)).toEqual([ID, OTHER])
    expect(h.storedEntry(ID)).toMatchObject(INSTALLED_FIELDS)
    expect(h.storedEntry(OTHER)).toBe(list[1])
    expect(h.setCalls()).toBe(1)
  })

  it('changes nothing and logs the error when installed.json has no metadata for the game', async () => {
    const h = await refreshed(false)
    writeInstalled([])

    h.mgr.installState(ID, true)

    expect(h.mgr.getGameInfo(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.setCalls()).toBe(0)
    expect(
      (await generalLines()).some((l) =>
        l.includes('Could not find install metadata for')
      )
    ).toBe(true)
  })

  it('writes the same fields a following refresh() builds for the game', async () => {
    const h = await refreshed(false)
    writeInstalled([installedRecord(ID)])
    h.mgr.installState(ID, true)
    const viaInstallState = h.storedEntry(ID)

    await h.mgr.refresh()

    const viaRefresh = h.storedEntry(ID)
    expect(viaInstallState).toEqual(viaRefresh)
    expect(viaRefresh).toMatchObject(INSTALLED_FIELDS)
  })
})

describe('NileGameManager.install() and uninstall() answer with the entry already right', () => {
  it('install resolves done with the library entry and the stored entry installed, and the 90.3-10 line says true', async () => {
    const h = await refreshed(false)

    await expect(h.game.install({ path: '/games' } as never)).resolves.toEqual({
      status: 'done'
    })

    expect(h.mgr.getGameInfo(ID)).toMatchObject(INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(INSTALLED_FIELDS)
    const lines = (await generalLines()).filter((l) =>
      l.includes(`install end for ${ID}: library says installed=`)
    )
    expect(lines).toEqual([expect.stringMatching(/installed=true$/)])
  })

  it('a failed install leaves the entry and the stored entry as they were', async () => {
    const h = await refreshed(false)
    h.failCommands()

    await expect(h.game.install({ path: '/games' } as never)).resolves.toEqual({
      status: 'error',
      error: 'nile exited with 1'
    })

    expect(h.mgr.getGameInfo(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.setCalls()).toBe(0)
  })

  it('uninstall leaves the entry and the stored entry not installed before the refreshLibrary push goes out', async () => {
    const h = await refreshed(true)
    expect(h.mgr.getGameInfo(ID)).toMatchObject(INSTALLED_FIELDS)

    await h.game.uninstall()

    expect(h.mgr.getGameInfo(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(NOT_INSTALLED_FIELDS)
    expect(h.events).toEqual(['store.set', 'send:refreshLibrary'])
  })

  it('a failed uninstall leaves both installed', async () => {
    const h = await refreshed(true)
    h.failCommands()

    await h.game.uninstall()

    expect(h.mgr.getGameInfo(ID)).toMatchObject(INSTALLED_FIELDS)
    expect(h.storedEntry(ID)).toMatchObject(INSTALLED_FIELDS)
    expect(h.setCalls()).toBe(0)
  })
})
