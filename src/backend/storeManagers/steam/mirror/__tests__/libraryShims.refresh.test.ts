/**
 * The Refresh, enrichment and reconcile shims (Phase 89-17, D-10, D-13): each is typed calls to the owner, a reply is in
 * the mirror before the promise resolves, and what Rust does with the entries is pinned by the owner's goldens, not here.
 * What lives here is what the TS adds: the roots and the bridge allowlist it gathers, the grouping of titles by the
 * bridge bottle that can hold them, the merge of several calls, and the boot bound.
 */
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMLIB_APPLY_ENRICHMENT,
  RUST_STEAMLIB_APPLY_REFRESH,
  RUST_STEAMLIB_RECONCILE
} from 'common/types/sidecarTransport'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { nextSteamLibraryTestRev } from 'backend/testUtils/steamLibrarySeed'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { logWarning } from 'backend/logger'
import { listReadyBridgeBottleNames } from '../../bridgeBottle'
import { bridgeAllowlist } from '../../bridge/allowlist'
import {
  getBottleSteamappsRoot,
  getBridgeBottleSteamappsRoot
} from '../../library/installRoot'
import {
  steamlibApplyEnrichment,
  steamlibApplyRefresh,
  steamlibReconcile
} from '../libraryShims'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_t, k) => String(k) })
}))

const env = { isMac: false }
jest.mock('backend/constants/environment', () =>
  Object.defineProperty(
    { ...jest.requireActual<object>('backend/constants/environment') },
    'isMac',
    { get: () => env.isMac, enumerable: true }
  )
)
jest.mock('../../bridgeBottle', () => ({
  ...jest.requireActual<object>('../../bridgeBottle'),
  listReadyBridgeBottleNames: jest.fn(() => [])
}))
jest.mock('../../library/installRoot', () => ({
  ...jest.requireActual<object>('../../library/installRoot'),
  getBridgeBottleSteamappsRoot: jest.fn(),
  getBottleSteamappsRoot: jest.fn(() => '/bottle/steamapps')
}))
jest.mock('../../bridge/allowlist', () => ({
  bridgeAllowlist: { seedIds: jest.fn() }
}))

const game = (appId: string, over: Partial<SteamGameInfo> = {}) =>
  steamGameInfoFixture({ app_name: appId, title: `Game ${appId}`, ...over })

function setup(ids: string[] = []) {
  const fake = createSteamLibShimFake()
  const base = createTestManagerDeps({
    config: createTestGlobalConfig({ defaultSteamPath: '/steam' }),
    requestRustInvoke: fake.requestRustInvoke as never
  })
  const mirror = base.steamSession.libraryState.library
  for (const id of ids) {
    mirror.applyReply(nextSteamLibraryTestRev(), id, game(id))
  }
  return { fake, mirror, deps: base }
}

const reconcileReply = (over: Record<string, unknown> = {}) => ({
  rev: nextSteamLibraryTestRev(),
  upserts: [],
  surfaced: [],
  flippedNative: [],
  complete: true,
  skipped: false,
  ...over
})

beforeEach(() => {
  jest.clearAllMocks()
  env.isMac = false
  jest.mocked(listReadyBridgeBottleNames).mockReturnValue([])
  jest.mocked(bridgeAllowlist.seedIds).mockReturnValue(['730'])
  jest.mocked(getBottleSteamappsRoot).mockReturnValue('/bottle/steamapps')
})

describe('steamlibApplyEnrichment', () => {
  test('sends the game, and the mirror holds what the owner left', async () => {
    const { fake, mirror, deps } = setup(['10'])
    const merged = game('10', { art_cover: 'merged' })
    fake.reply(RUST_STEAMLIB_APPLY_ENRICHMENT, () => ({
      rev: nextSteamLibraryTestRev(),
      entry: merged
    }))
    const enriched = game('10', { art_cover: 'fetched' })

    const answered = await steamlibApplyEnrichment(deps, '10', enriched)

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_APPLY_ENRICHMENT,
        args: [{ appId: '10', game: enriched }]
      }
    ])
    expect(answered).toEqual(merged)
    expect(mirror.get('10')).toEqual(merged)
  })
})

describe('steamlibApplyRefresh', () => {
  test('applies the reply as one frame: upserts in, removed out, the sync time kept', async () => {
    const { fake, mirror, deps } = setup(['stale', '1'])
    fake.reply(RUST_STEAMLIB_APPLY_REFRESH, () => ({
      rev: nextSteamLibraryTestRev(),
      upserts: [game('1', { title: 'Renamed' }), game('2')],
      removed: ['stale'],
      needsReconcile: ['2']
    }))

    const out = await steamlibApplyRefresh(deps, {
      entries: [game('1'), game('2')],
      syncedAtMs: 1234
    })

    expect(out).toEqual({ needsReconcile: ['2'] })
    expect(mirror.get('stale')).toBeUndefined()
    expect(mirror.get('1')?.title).toBe('Renamed')
    expect(mirror.has('2')).toBe(true)
    expect(mirror.syncedAt()).toBe(1234)
    expect(fake.calls[0]?.args).toEqual([
      { entries: [game('1'), game('2')], syncedAtMs: 1234 }
    ])
  })

  test('a reply that is not a Refresh answer is logged and applied to nothing', async () => {
    const { fake, mirror, deps } = setup(['1'])
    fake.reply(RUST_STEAMLIB_APPLY_REFRESH, () => ({ rev: 1, nope: true }))

    const out = await steamlibApplyRefresh(deps, {
      entries: [],
      syncedAtMs: 1
    })

    expect(out).toEqual({ needsReconcile: [] })
    expect(mirror.has('1')).toBe(true)
    expect(logWarning).toHaveBeenCalledWith(
      expect.stringContaining(RUST_STEAMLIB_APPLY_REFRESH),
      expect.anything()
    )
  })

  test('a rejection from the owner propagates', async () => {
    const { fake, deps } = setup()
    fake.reply(RUST_STEAMLIB_APPLY_REFRESH, () =>
      Promise.reject(new Error('refused'))
    )
    await expect(
      steamlibApplyRefresh(deps, { entries: [], syncedAtMs: 1 })
    ).rejects.toThrow('refused')
  })
})

describe('steamlibReconcile', () => {
  test('one call carries the roots, the allowlist and the in-flight installs, and its upserts reach the mirror', async () => {
    const { fake, mirror, deps } = setup(['10', '20'])
    deps.steamSession.gameSession.nativeInstallsInFlight.set('20', {} as never)
    fake.reply(RUST_STEAMLIB_RECONCILE, () =>
      reconcileReply({
        upserts: [game('10', { is_installed: true })],
        flippedNative: ['10'],
        surfaced: ['20']
      })
    )

    const out = await steamlibReconcile(deps, { mode: 'focus' })

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_RECONCILE,
        args: [
          {
            roots: {
              steamRoot: '/steam',
              bottleSteamappsRoot: null,
              bridgeSteamappsRoot: null
            },
            mode: 'focus',
            inFlight: ['20'],
            bridgeAllowlist: ['730']
          }
        ]
      }
    ])
    expect(out).toEqual({
      surfaced: ['20'],
      flippedNative: ['10'],
      complete: true,
      skipped: false
    })
    expect(mirror.get('10')?.is_installed).toBe(true)
  })

  test('afterRefresh names its appIds and reads nothing when there are none', async () => {
    const { fake, deps } = setup(['10'])
    await steamlibReconcile(deps, { mode: 'afterRefresh', appIds: ['10'] })
    expect(fake.calls[0]?.args).toEqual([
      expect.objectContaining({ mode: 'afterRefresh', appIds: ['10'] })
    ])
    fake.calls.length = 0
    await steamlibReconcile(deps, { mode: 'afterRefresh', appIds: [] })
    expect(fake.calls).toEqual([])
  })

  test('restoreLocal and boot with an empty library still make their one call (the push and the surface are the owner)', async () => {
    const { fake, deps } = setup()
    await steamlibReconcile(deps, { mode: 'restoreLocal' })
    await steamlibReconcile(deps, { mode: 'boot' })
    expect(fake.calls.map((c) => (c.args[0] as { mode: string }).mode)).toEqual(
      ['restoreLocal', 'boot']
    )
  })

  test('titles in different bridge bottles are never decided against one root: the mode call takes the first group and afterRefresh each other', async () => {
    env.isMac = true
    jest
      .mocked(listReadyBridgeBottleNames)
      .mockReturnValue(['GameLibSteamBridge-10', 'GameLibSteamBridge-20'])
    jest
      .mocked(getBridgeBottleSteamappsRoot)
      .mockImplementation((_d, id) => `/bottles/${id}/steamapps`)
    const { fake, deps } = setup(['10', '20'])
    deps.steamBottle.isSteamBottleProvisioned = () => false
    fake.reply(RUST_STEAMLIB_RECONCILE, () =>
      reconcileReply({ flippedNative: ['x'], complete: true })
    )

    const out = await steamlibReconcile(deps, { mode: 'restoreLocal' })

    const sent = fake.calls.map((c) => c.args[0] as Record<string, unknown>)
    expect(
      sent.map((a) => [
        a.mode,
        a.appIds,
        (a.roots as { bridgeSteamappsRoot: string }).bridgeSteamappsRoot
      ])
    ).toEqual([
      ['restoreLocal', ['10'], '/bottles/10/steamapps'],
      ['afterRefresh', ['20'], '/bottles/20/steamapps']
    ])
    expect(out.flippedNative).toEqual(['x', 'x'])
  })

  test('one bridge bottle for every title is one unscoped call', async () => {
    env.isMac = true
    jest
      .mocked(listReadyBridgeBottleNames)
      .mockReturnValue(['GameLibSteamBridge'])
    jest
      .mocked(getBridgeBottleSteamappsRoot)
      .mockReturnValue('/bottles/shared/steamapps')
    const { fake, deps } = setup(['10', '20'])
    deps.steamBottle.isSteamBottleProvisioned = () => false

    await steamlibReconcile(deps, { mode: 'focus' })

    expect(fake.calls).toHaveLength(1)
    expect(fake.calls[0]?.args[0]).not.toHaveProperty('appIds')
    expect(fake.calls[0]?.args[0]).toMatchObject({
      roots: { bridgeSteamappsRoot: '/bottles/shared/steamapps' }
    })
  })

  test('merges the calls: incomplete and skipped are sticky, a reply that is not a reconcile answer marks it incomplete', async () => {
    env.isMac = true
    jest
      .mocked(listReadyBridgeBottleNames)
      .mockReturnValue(['GameLibSteamBridge-10', 'GameLibSteamBridge-20'])
    jest
      .mocked(getBridgeBottleSteamappsRoot)
      .mockImplementation((_d, id) => `/bottles/${id}/steamapps`)
    const { fake, deps } = setup(['10', '20'])
    deps.steamBottle.isSteamBottleProvisioned = () => false
    let n = 0
    fake.reply(RUST_STEAMLIB_RECONCILE, () =>
      n++ === 0 ? reconcileReply({ skipped: true }) : { rev: 1 }
    )

    const out = await steamlibReconcile(deps, { mode: 'focus' })

    expect(out).toMatchObject({ complete: false, skipped: true })
  })

  test('a boot reconcile that never answers rejects at the 12 s bound and leaves no timer behind', async () => {
    jest.useFakeTimers()
    try {
      const { fake, deps } = setup(['10'])
      fake.reply(RUST_STEAMLIB_RECONCILE, () => new Promise(() => undefined))
      const pending = steamlibReconcile(deps, { mode: 'boot' })
      const settled = expect(pending).rejects.toThrow(/timed out after 12000ms/)
      await jest.advanceTimersByTimeAsync(12_000)
      await settled
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })

  test('a boot reconcile that answers in time clears its bound', async () => {
    jest.useFakeTimers()
    try {
      const { fake, deps } = setup(['10'])
      fake.reply(RUST_STEAMLIB_RECONCILE, () => reconcileReply())
      await expect(
        steamlibReconcile(deps, { mode: 'boot' })
      ).resolves.toMatchObject({ complete: true })
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })

  test('a non-boot reconcile has no bound of its own', async () => {
    jest.useFakeTimers()
    try {
      const { fake, deps } = setup(['10'])
      fake.reply(RUST_STEAMLIB_RECONCILE, () => reconcileReply())
      await steamlibReconcile(deps, { mode: 'focus' })
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })
})
