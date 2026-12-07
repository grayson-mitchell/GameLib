/**
 * @jest-environment jsdom
 *
 * G-90.2-X-REFRESH (plan 90.2-35): an explicit Refresh must show what it found for Steam, as it
 * does for Epic, GOG and Amazon.
 *
 * The trace: Header button -> `refreshLibrary` -> `window.api.refreshLibrary` -> the shell -> the
 * Rust Steam library owner -> its `steam_library` write -> the shell's `storeChanged` push -> the
 * renderer's store snapshot (`steamLibraryStore`) -> `steamLibrary`. The last hop was missing:
 * `steamLibrary` was seeded once at boot and then changed only through per-game pushes and the
 * removal-only `reconcileSteamLibrary`, so a changed entry that reached the snapshot but arrived
 * with no per-game push was never shown.
 *
 * These tests drive the REAL transport (`tauriTransport` over `@tauri-apps/api`, routed by the
 * `tauriIpcRoute` helper), the REAL frontend stores and the REAL libraryState, and render a
 * component that reads `steamLibrary`, so they assert on what a user would see.
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { tauriRoute, emitTauriEvent } from '../../testUtils/tauriIpcRoute'
import { act, cleanup, render } from '@testing-library/react'
import { createElement } from 'react'
import type { GameInfo } from 'common/types'
import {
  FRONTEND_MESSAGE_EVENT,
  SIDECAR_INVOKE,
  SIDECAR_STORE_SNAPSHOT,
  STORE_CHANGED_CHANNEL,
  STORE_REV_KEY
} from 'common/types/sidecarTransport'
import { hydrateStoreSnapshot } from 'preload/tauriTransport'
import { resetAllStores } from '../storeKit'
import { reconcileSteamLibraryWithBackend } from '../initStateSubscriptions'
import useLibraryState, {
  readInitialLibrary,
  registerLibraryStoreFollowers
} from '../libraryState'

const route = tauriRoute

const steamGame = (appName: string, extra: Partial<GameInfo> = {}): GameInfo =>
  ({
    app_name: appName,
    runner: 'steam',
    title: `Title ${appName}`,
    is_installed: false,
    ...extra
  }) as GameInfo

const TIMESTAMP = '2026-12-06T00:00:00Z'

/** Strictly increasing across tests: the transport's stale-push guard remembers the newest rev per store. */
let revCounter = 1000
const nextRev = () => ++revCounter

function bootSnapshot() {
  const rev = nextRev()
  return {
    legendary_library: { library: [], __timestamp: { library: TIMESTAMP } },
    nile_library: { library: [], __timestamp: { library: TIMESTAMP } },
    gog_library: { games: [], __timestamp: { games: TIMESTAMP } },
    gogInstalledGamesStore: { installed: [] },
    steam_library: {
      games: [steamGame('41900'), steamGame('264160')],
      __timestamp: { games: TIMESTAMP }
    },
    sideloadedStore: { games: [] },
    configStore: {},
    gameOverridesStore: { overrides: {} },
    [STORE_REV_KEY]: {
      legendary_library: rev,
      nile_library: rev,
      gog_library: rev,
      gogInstalledGamesStore: rev,
      steam_library: rev,
      sideloadedStore: rev,
      configStore: rev,
      gameOverridesStore: rev
    }
  }
}

/** One shell push, as `tauriTransport` receives it. */
function pushFromShell(payload: Record<string, unknown>): void {
  emitTauriEvent(FRONTEND_MESSAGE_EVENT, {
    channel: STORE_CHANGED_CHANNEL,
    args: [{ ...payload, rev: nextRev() }]
  })
}

/** What the shell sends for the Rust owner's `steam_library` write: the value, then its timestamp. */
function announceSteamLibrary(games: GameInfo[]): void {
  act(() => {
    pushFromShell({ store: 'steam_library', key: 'games', value: games })
    pushFromShell({
      store: 'steam_library',
      key: '__timestamp.games',
      value: TIMESTAMP
    })
  })
}

/** The `steamLibrary` slice as a component shows it: one line per game. */
function SteamList() {
  const steamLibrary = useLibraryState((s) => s.steamLibrary)
  return createElement(
    'ul',
    null,
    steamLibrary.map((g) =>
      createElement(
        'li',
        { key: g.app_name, 'data-testid': g.app_name },
        `${g.title}:${g.is_installed ? 'installed' : 'not installed'}`
      )
    )
  )
}

const REFRESH = {
  checkForUpdates: true,
  origin: 'action-icons-refresh-button'
} as const

/** Answers every sidecar call at once; `onRefreshRpc` runs when the shell is asked to refresh. */
function routeBackend(onRefreshRpc: () => void = () => undefined): void {
  route.handler = (cmd, payload) => {
    if (cmd === SIDECAR_STORE_SNAPSHOT) return Promise.resolve(bootSnapshot())
    if (cmd === SIDECAR_INVOKE) {
      const { channel } = payload as { channel: string }
      if (channel === 'refreshLibrary') onRefreshRpc()
      if (channel === 'checkGameUpdates') return Promise.resolve([])
    }
    return Promise.resolve(undefined)
  }
}

let disposeFollowers: (() => void) | undefined

beforeEach(async () => {
  ;(window as unknown as { localStorage: unknown }).localStorage = {
    getItem: () => null,
    setItem: () => undefined
  }
  routeBackend()
  await hydrateStoreSnapshot()
  useLibraryState.setState(readInitialLibrary())
  disposeFollowers = registerLibraryStoreFollowers()
})

afterEach(() => {
  cleanup()
  disposeFollowers?.()
  disposeFollowers = undefined
  resetAllStores()
})

const line = (utils: ReturnType<typeof render>, appName: string) =>
  utils.queryByTestId(appName)?.textContent ?? null

describe('a Refresh that changes the Steam library shows the change (G-90.2-X-REFRESH)', () => {
  it('refresh_that_changes_a_steam_entry_re_renders_it', async () => {
    const utils = render(createElement(SteamList))
    expect(line(utils, '41900')).toBe('Title 41900:not installed')

    // The shell answers the RPC at once; the Rust owner's write is announced after it (no fixed order).
    await act(async () => {
      await useLibraryState.getState().refreshLibrary(REFRESH)
    })
    expect(line(utils, '41900')).toBe('Title 41900:not installed')

    announceSteamLibrary([
      steamGame('41900', { is_installed: true, title: 'Renamed 41900' }),
      steamGame('264160')
    ])

    expect(line(utils, '41900')).toBe('Renamed 41900:installed')
    expect(line(utils, '264160')).toBe('Title 264160:not installed')
  })

  it('refresh_that_removes_a_steam_app_drops_it', async () => {
    const utils = render(createElement(SteamList))
    expect(line(utils, '264160')).not.toBeNull()

    await act(async () => {
      await useLibraryState.getState().refreshLibrary(REFRESH)
    })
    announceSteamLibrary([steamGame('41900')])

    expect(line(utils, '264160')).toBeNull()
    expect(line(utils, '41900')).toBe('Title 41900:not installed')
  })

  it('announcement_before_the_rpc_answer_is_applied_too', async () => {
    const utils = render(createElement(SteamList))
    routeBackend(() =>
      announceSteamLibrary([
        steamGame('41900', { is_installed: true }),
        steamGame('264160'),
        steamGame('999999')
      ])
    )

    await act(async () => {
      await useLibraryState.getState().refreshLibrary(REFRESH)
    })

    expect(line(utils, '41900')).toBe('Title 41900:installed')
    expect(line(utils, '999999')).toBe('Title 999999:not installed')
  })
})

describe('a per-game push against the snapshot follower (T-90.2-83, Pitfall 8)', () => {
  it('a_game_push_after_the_snapshot_survives_an_unrelated_snapshot_change', () => {
    const utils = render(createElement(SteamList))

    act(() => {
      useLibraryState
        .getState()
        .applyGamePush(steamGame('41900', { is_installed: true }))
    })
    expect(line(utils, '41900')).toBe('Title 41900:installed')

    // S2 changes only app 264160; its 41900 is the older, uninstalled one.
    announceSteamLibrary([
      steamGame('41900'),
      steamGame('264160', { title: 'Renamed 264160' })
    ])

    expect(line(utils, '264160')).toBe('Renamed 264160:not installed')
    expect(line(utils, '41900')).toBe('Title 41900:installed')
  })

  it('a_snapshot_that_changes_the_pushed_entry_wins', () => {
    const utils = render(createElement(SteamList))

    act(() => {
      useLibraryState
        .getState()
        .applyGamePush(steamGame('41900', { is_installed: true }))
    })
    announceSteamLibrary([
      steamGame('41900', { title: 'From the snapshot' }),
      steamGame('264160')
    ])

    expect(line(utils, '41900')).toBe('From the snapshot:not installed')
  })

  it('reconcile_on_sync_idle_still_drops_removed_apps', () => {
    const utils = render(createElement(SteamList))

    // 777 was pushed but never persisted; 264160 leaves the snapshot.
    act(() => {
      useLibraryState.getState().applyGamePush(steamGame('777'))
    })
    announceSteamLibrary([steamGame('41900')])
    expect(line(utils, '264160')).toBeNull()
    expect(line(utils, '777')).not.toBeNull()

    act(() => {
      reconcileSteamLibraryWithBackend()
    })

    expect(line(utils, '777')).toBeNull()
    expect(line(utils, '264160')).toBeNull()
    expect(line(utils, '41900')).toBe('Title 41900:not installed')
  })
})
