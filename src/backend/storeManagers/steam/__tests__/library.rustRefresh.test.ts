/**
 * Phase 79-31: the Rust Refresh input builder, known-fix catalogue enumeration and result applier.
 */
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import { withEmptyPollStatus } from 'backend/testUtils/steamPollStatusFake'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMLIB_APPLY_REFRESH,
  RUST_STEAMLIB_RECONCILE
} from 'common/types/sidecarTransport'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { nextSteamLibraryTestRev } from 'backend/testUtils/steamLibrarySeed'
import {
  createSteamLibShimFake,
  routeSteamLib
} from 'backend/testUtils/steamLibShimFake'
import type { RefreshResult } from '../cm/steamCmTypes'

jest.mock('backend/logger', () => ({
  logDebug: jest.fn(),
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))

const env = { isMac: false, isAppleSiliconMac: true }
jest.mock('backend/constants/environment', () => ({
  get isMac() {
    return env.isMac
  },
  get isAppleSiliconMac() {
    return env.isAppleSiliconMac
  },
  isWindows: false,
  isLinux: true
}))

jest.mock('backend/utils', () => ({
  getSteamLibraries: jest.fn(),
  getFileSize: jest.fn((n: number) => `${n} B`)
}))

jest.mock('../stores', () => ({
  steamLibraryStore: { get: jest.fn(), set: jest.fn() },
  steamMetadataStore: { get: jest.fn(), set: jest.fn(), entries: jest.fn() },
  steamSyncStore: { get: jest.fn(), set: jest.fn() }
}))

jest.mock('../bridge/allowlist', () => ({
  bridgeAllowlist: {
    has: jest.fn(),
    knownBadReason: jest.fn(),
    seedIds: jest.fn()
  }
}))
jest.mock('../bridgeBottle', () => ({
  createDrmBridgeRunners: () => ({}),
  listReadyBridgeBottleNames: jest.fn(() => [])
}))

jest.mock('../library/installedMap', () => ({
  installVersionField: jest.requireActual<
    typeof import('../library/installedMap')
  >('../library/installedMap').installVersionField,
  buildInstalledMap: jest.fn(),
  buildIncompleteInstallSet: jest.fn(),
  buildBottleInstalledMap: jest.fn(),
  buildBridgeInstalledMap: jest.fn()
}))

import { bridgeAllowlist } from '../bridge/allowlist'
import { listKnownFixMac32AppIds } from '../macArchKnownFix'
import {
  applyRustRefreshResult,
  buildRustRefreshInputs
} from '../library/rustRefresh'
import {
  buildBottleInstalledMap,
  buildIncompleteInstallSet,
  buildInstalledMap
} from '../library/installedMap'
import { getFileSize } from 'backend/utils'
import { listReadyBridgeBottleNames } from '../bridgeBottle'

const stores =
  jest.requireMock<ReturnType<typeof createTestStores>['steam']>('../stores')
const sendFrontendMessage = jest.fn()
const steamLib = createSteamLibShimFake()
const deps = createTestManagerDeps({
  config: createTestGlobalConfig({ defaultSteamPath: '/steam' }),
  stores: createTestStores({ steam: stores as never }),
  sendFrontendMessage,
  requestRustInvoke: routeSteamLib(
    steamLib,
    withEmptyPollStatus(() => Promise.resolve(undefined))
  )
})
const library = steamLibraryTestHandle(deps.steamSession.libraryState)
// Typed handles: reading .set off the mocked stores trips @typescript-eslint/unbound-method.
const storeMocks = stores as unknown as Record<
  'steamMetadataStore' | 'steamLibraryStore' | 'steamSyncStore',
  { set: jest.Mock }
>
const allowlistMocks = bridgeAllowlist as unknown as { seedIds: jest.Mock }

const game = (id: string, extra: Partial<SteamGameInfo> = {}): SteamGameInfo =>
  steamGameInfoFixture({ app_name: id, title: `Game ${id}`, ...extra })

const result = (over: Partial<RefreshResult> = {}): RefreshResult => ({
  games: [],
  metadataUpdates: {},
  ownedCount: 0,
  demoCount: 0,
  demosFailed: false,
  capture: {
    platforms: { scoped: 0, captured: 0, skipped: 0, failed: false },
    metacritic: { scoped: 0, captured: 0, skipped: 0, failed: false },
    anonCount: 0,
    heldCount: 0
  },
  enrich: {
    attempted: 0,
    enriched: 0,
    delisted: 0,
    failed: 0,
    rateLimited: false,
    budgetHit: false,
    notReached: []
  },
  source: 'cm',
  ...over
})

beforeEach(() => {
  jest.clearAllMocks()
  library.clear()
  steamLib.calls.length = 0
  env.isMac = false
  env.isAppleSiliconMac = true
  stores.steamMetadataStore.entries = jest.fn().mockReturnValue([])
  stores.steamMetadataStore.get = jest.fn()
  jest.mocked(getFileSize).mockImplementation((n: unknown) => `${n} B`)
  jest.mocked(buildInstalledMap).mockResolvedValue(new Map())
  jest.mocked(buildIncompleteInstallSet).mockResolvedValue(new Set())
  jest.mocked(listReadyBridgeBottleNames).mockReturnValue([])
  allowlistMocks.seedIds.mockReturnValue(['111'])
})

describe('listKnownFixMac32AppIds', () => {
  let root: string
  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'gl-fix-'))
    for (const d of ['local', 'bundled', 'remote']) mkdirSync(join(root, d))
    writeFileSync(join(root, 'bundled', '10-steam.json'), '{"macArch":"32"}')
    writeFileSync(join(root, 'remote', '20-steam.json'), '{"macArch":"64"}')
    writeFileSync(join(root, 'local', '30-steam.profile.json'), '{}')
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))
  const fixDeps = () => ({
    paths: {
      localFixesPath: join(root, 'local'),
      bundledFixesPath: join(root, 'bundled'),
      fixesPath: join(root, 'remote')
    }
  })

  it('returns exactly the 32-bit fix, not the 64-bit fix or a tier-2 profile', () => {
    expect(listKnownFixMac32AppIds(fixDeps())).toEqual(['10'])
  })

  it('is empty off Apple silicon', () => {
    env.isAppleSiliconMac = false
    expect(listKnownFixMac32AppIds(fixDeps())).toEqual([])
  })

  it('skips an unreadable layer', () => {
    rmSync(join(root, 'local'), { recursive: true })
    expect(listKnownFixMac32AppIds(fixDeps())).toEqual(['10'])
  })
})

describe('buildRustRefreshInputs', () => {
  it('snapshots metadata, the previous library, native installs with formatted sizes and the allowlist', async () => {
    const entry = { art_cover: 'c', art_square: 's', extra: { reqs: [] } }
    stores.steamMetadataStore.entries = jest
      .fn()
      .mockReturnValue([['10', entry]])
    library.set('10', game('10'))
    jest
      .mocked(buildInstalledMap)
      .mockResolvedValue(
        new Map([[10, { installPath: '/p', sizeOnDisk: '2048', buildid: '5' }]])
      )
    jest.mocked(buildIncompleteInstallSet).mockResolvedValue(new Set([11]))

    const inputs = await buildRustRefreshInputs(deps)

    expect(inputs.metadata).toEqual({ '10': entry })
    expect(inputs.metadata['10']).not.toBe(entry)
    expect(inputs.previousGames).toHaveLength(1)
    expect(inputs.installState).toEqual({
      native: {
        '10': { installPath: '/p', installSize: '2048 B', buildid: '5' }
      },
      incomplete: [11]
    })
    expect(inputs.bridgeAllowlist).toEqual(['111'])
    expect(inputs.isMac).toBe(false)
    expect(inputs.bridgeAppIds).toEqual([])
  })

  it('omits bottle and bridge off macOS', async () => {
    const inputs = await buildRustRefreshInputs(deps)
    expect(inputs.installState).not.toHaveProperty('bottle')
    expect(inputs.installState).not.toHaveProperty('bridge')
    expect(buildBottleInstalledMap).not.toHaveBeenCalled()
  })
})

describe('applyRustRefreshResult', () => {
  it('writes changed entries that still equal the sent snapshot and skips a concurrently changed one', async () => {
    const sent = {
      a: { art_cover: '1', art_square: '', extra: { reqs: [] } },
      b: { art_cover: '2', art_square: '', extra: { reqs: [] } }
    }
    const current: Record<string, unknown> = {
      a: { ...sent.a },
      b: { ...sent.b, art_cover: 'lazy-write' }
    }
    stores.steamMetadataStore.get = jest.fn(
      (id: string) => current[id]
    ) as never
    const upd = (c: string) => ({
      art_cover: c,
      art_square: '',
      extra: { reqs: [] }
    })

    const out = await applyRustRefreshResult(
      deps,
      sent as never,
      result({ metadataUpdates: { a: upd('new-a'), b: upd('new-b') } })
    )

    expect(out).toEqual({ written: 1, staleSkipped: 1 })
    expect(storeMocks.steamMetadataStore.set).toHaveBeenCalledTimes(1)
    expect(storeMocks.steamMetadataStore.set).toHaveBeenCalledWith(
      'a',
      upd('new-a')
    )
  })

  it('sends the Refresh entries and the time to the owner in one call, and the mirror holds its answer', async () => {
    library.set('stale', game('stale'))
    const entries = [game('1'), game('2')]
    steamLib.reply(RUST_STEAMLIB_APPLY_REFRESH, (args) => ({
      rev: nextSteamLibraryTestRev(),
      upserts: (args[0] as { entries: SteamGameInfo[] }).entries,
      removed: ['stale'],
      needsReconcile: []
    }))
    const before = Date.now()
    await applyRustRefreshResult(deps, {}, result({ games: entries }))

    const calls = steamLib.callsOn(RUST_STEAMLIB_APPLY_REFRESH)
    expect(calls).toHaveLength(1)
    expect(calls[0]?.args).toEqual([
      { entries, syncedAtMs: expect.any(Number) }
    ])
    expect(
      (calls[0]?.args[0] as { syncedAtMs: number }).syncedAtMs
    ).toBeGreaterThanOrEqual(before)
    expect([...library.keys()]).toEqual(['1', '2'])
  })

  it('writes neither the library store nor the sync store, and pushes nothing itself (the owner does)', async () => {
    await applyRustRefreshResult(deps, {}, result({ games: [game('1')] }))
    expect(storeMocks.steamLibraryStore.set).not.toHaveBeenCalled()
    expect(storeMocks.steamSyncStore.set).not.toHaveBeenCalled()
    expect(sendFrontendMessage).not.toHaveBeenCalled()
  })

  it('reads no install state after the op: the owner merges by field group, nothing is overlaid', async () => {
    await applyRustRefreshResult(deps, {}, result({ games: [game('1')] }))
    expect(buildInstalledMap).not.toHaveBeenCalled()
    expect(buildIncompleteInstallSet).not.toHaveBeenCalled()
  })

  it('runs one afterRefresh reconcile over the appIds the owner did not hold, and none when there are none', async () => {
    steamLib.reply(RUST_STEAMLIB_APPLY_REFRESH, () => ({
      rev: nextSteamLibraryTestRev(),
      upserts: [],
      removed: [],
      needsReconcile: ['7', '9']
    }))
    await applyRustRefreshResult(deps, {}, result({ games: [game('7')] }))
    const reconciles = steamLib.callsOn(RUST_STEAMLIB_RECONCILE)
    expect(reconciles).toHaveLength(1)
    expect(reconciles[0]?.args).toEqual([
      expect.objectContaining({ mode: 'afterRefresh', appIds: ['7', '9'] })
    ])

    steamLib.calls.length = 0
    steamLib.reply(RUST_STEAMLIB_APPLY_REFRESH, () => ({
      rev: nextSteamLibraryTestRev(),
      upserts: [],
      removed: [],
      needsReconcile: []
    }))
    await applyRustRefreshResult(deps, {}, result({ games: [game('7')] }))
    expect(steamLib.callsOn(RUST_STEAMLIB_RECONCILE)).toHaveLength(0)
  })

  it('lets a refusal from the owner propagate: there is no TS fallback write', async () => {
    steamLib.reply(RUST_STEAMLIB_APPLY_REFRESH, () =>
      Promise.reject(new Error('steamlib_apply_refresh:bad-args'))
    )
    await expect(
      applyRustRefreshResult(deps, {}, result({ games: [game('1')] }))
    ).rejects.toThrow('bad-args')
    expect([...library.keys()]).toEqual([])
    expect(storeMocks.steamLibraryStore.set).not.toHaveBeenCalled()
  })
})
