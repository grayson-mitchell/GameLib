/**
 * Behavioural gate for `refresh()`'s cache guards (moved from the GlobalState
 * class into libraryState.ts in 69-17; formerly a source-text gate).
 *
 * WHAT IT PINS
 *
 * `refresh()` only READS each runner's cache; it never asks the backend to
 * refresh a runner, because `refreshLibrary` has already done that for the
 * same scope before it calls `refresh()`. Two defects pinned here:
 *
 * 1. The blocks used to test the length of the in-memory array too and refetch
 *    when that was empty even though the cache was full. A fresh login empties
 *    the array before triggering the refresh, so the guard went to the network
 *    for data the cache already held. Measured on the live GOG login: a full
 *    second library fetch, ~10 seconds
 *    (debug/resolved/gog-login-ui-never-updates.md).
 * 2. The GOG and Amazon blocks re-requested the backend when the cache read
 *    empty. Since 85-17 the RPC reply and the store push have no relative
 *    order, so an empty read only means the refill has not landed yet, and
 *    registerLibraryStoreFollowers applies it when it does. The re-request cost
 *    a second full GOG library + gamesdb fetch on every reconnect after an
 *    offline version-change launch
 *    (todo 2026-11-25-gog-double-refresh-on-reconnect).
 *
 * Behaviour asserted: refresh never calls `window.api.refreshLibrary(runner)`,
 * neither for a runner whose cache is non-empty (even when the in-memory array
 * is empty) nor for one whose cache is empty.
 *
 * Self-tested: a variant that re-adds the in-memory-length clause, and one that
 * re-requests an empty cache, are each CONVICTED by the same assertions
 * (anti-vacuity).
 */
import '../../testUtils/tauriWindow'
import type { GameInfo } from 'common/types'
import { resetAllStores } from '../storeKit'
import useLibraryState from '../libraryState'
import useAuthState from '../authState'

const mirror: Record<string, unknown> = {}
let fetched: string[] = []

const game = (name: string, runner: GameInfo['runner']) =>
  ({ app_name: name, runner, title: name }) as GameInfo

beforeEach(() => {
  for (const k of Object.keys(mirror)) delete mirror[k]
  fetched = []
  ;(window as unknown as { api: unknown }).api = {
    storeNew: () => undefined,
    storeHas: (store: string, key: string) => `${store}:${key}` in mirror,
    storeGet: (store: string, key: string, dflt?: unknown) => {
      if (key.startsWith('__timestamp.')) return '2026-01-01T00:00:00Z'
      return `${store}:${key}` in mirror ? mirror[`${store}:${key}`] : dflt
    },
    storeSet: () => undefined,
    logInfo: () => undefined,
    logError: () => undefined,
    refreshLibrary: async (runner: string) => {
      fetched.push(runner)
    },
    checkGameUpdates: async () => []
  }
  useLibraryState.setState({ gameOverrides: {} })
  useAuthState.setState({
    epicUsername: null,
    gogUsername: 'g',
    amazonUserId: 'a'
  })
})

afterEach(() => {
  resetAllStores()
})

type Refresh = () => Promise<void>

/** The contract; returns the list of violated rules (empty = conforming). */
async function cacheGuardViolations(refresh: Refresh): Promise<string[]> {
  const violations: string[] = []

  // Non-empty caches with EMPTY in-memory arrays (the post-login shape).
  mirror['gog_library:games'] = [game('g', 'gog')]
  mirror['nile_library:library'] = [game('a', 'nile')]
  useLibraryState.setState({ gogLibrary: [], amazonLibrary: [] })
  await refresh()
  if (fetched.length) {
    violations.push(`fetched ${fetched.join(',')} despite a full cache`)
  }

  // Empty caches are not re-requested either: the store followers fill them.
  fetched = []
  delete mirror['gog_library:games']
  delete mirror['nile_library:library']
  await refresh()
  if (fetched.length) {
    violations.push(
      `asked the backend again for an empty cache (fetched: ${fetched.join()})`
    )
  }
  return violations
}

describe('libraryState.refresh() cache guards', () => {
  it('reads the CACHE only and never asks the backend again, full cache or empty', async () => {
    await expect(
      cacheGuardViolations(() => useLibraryState.getState().refresh())
    ).resolves.toEqual([])
  })

  describe('self-test (anti-vacuity)', () => {
    it('convicts a guard that re-adds the in-memory-length clause', async () => {
      // Regressed shape: refetch whenever the in-memory array is empty.
      const regressed: Refresh = async () => {
        const s = useLibraryState.getState()
        if (!s.gogLibrary.length) await window.api.refreshLibrary('gog')
        if (!s.amazonLibrary.length) await window.api.refreshLibrary('nile')
        await s.refresh()
      }
      const violations = await cacheGuardViolations(regressed)
      expect(violations[0]).toContain('despite a full cache')
    })

    it('convicts the pre-fix shape that re-requests an empty cache', async () => {
      // Regressed shape: read each cache, and ask the backend again for an empty one.
      const reRequests: Refresh = async () => {
        const gog = window.api.storeGet('gog_library', 'games', []) as unknown[]
        if (!gog.length) await window.api.refreshLibrary('gog')
        const nile = window.api.storeGet(
          'nile_library',
          'library',
          []
        ) as unknown[]
        if (!nile.length) await window.api.refreshLibrary('nile')
        await useLibraryState.getState().refresh()
      }
      const violations = await cacheGuardViolations(reRequests)
      expect(violations).toHaveLength(1)
      expect(violations[0]).toContain(
        'asked the backend again for an empty cache'
      )
    })
  })

  describe('applyGamePush legendary branch (quick 261029-t39)', () => {
    it('pushes Epic library entries live', () => {
      useLibraryState.getState().applyGamePush(game('e', 'legendary'))
      useLibraryState.getState().applyGamePush(game('e', 'legendary'))
      expect(useLibraryState.getState().epicLibrary).toHaveLength(1)
    })

    it('negative control: a push for another runner does not land in the Epic array', () => {
      useLibraryState.getState().applyGamePush(game('a', 'nile'))
      expect(useLibraryState.getState().epicLibrary).toEqual([])
    })
  })
})
