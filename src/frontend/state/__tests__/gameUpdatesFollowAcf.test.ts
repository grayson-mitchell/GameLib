/**
 * @jest-environment jsdom
 *
 * G-90.2-2-STALE (plan 90.2-37): the update badge follows the ACF and an explicit Refresh.
 *
 * The renderer's side of the trace: the badge on the library list and the game page is
 * `gameUpdates.includes(appName)` (`GamesList` and `GamePage` read the one store slice). The slice is
 * written by `refresh()` from `window.api.checkGameUpdates()` (the Rust detection pass's stale list),
 * by the status handler when an update ends, and by `dropGameUpdate`; every change is copied to
 * localStorage 'updates' by `registerLibrarySideEffects`, which `restoreStoredGameUpdates` reads at
 * the next boot. These tests drive the real store and a component that reads the slice the way those
 * two screens do.
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { act, cleanup, render } from '@testing-library/react'
import { createElement } from 'react'
import SteamUpdateInfo from 'frontend/screens/Game/GamePage/components/SteamUpdateInfo'
import { resetAllStores } from '../storeKit'
import useLibraryState, { registerLibrarySideEffects } from '../libraryState'

const lib = () => useLibraryState.getState()
const WAZHACK = '264160'
const OTHER = '41900'

let listed: string[] = []
let infoState: 'stale' | 'current' | 'unknown' | null = 'stale'
let infoCalls = 0
let infos: string[] = []

/** What `GamesList` and `GamePage` derive: one badge line per game that `gameUpdates` lists. */
function Badges() {
  const gameUpdates = useLibraryState((s) => s.gameUpdates)
  return createElement(
    'ul',
    null,
    [WAZHACK, OTHER].map((appName) =>
      createElement(
        'li',
        { key: appName, 'data-testid': appName },
        gameUpdates.includes(appName) ? 'update available' : 'current'
      )
    )
  )
}

beforeAll(() => {
  registerLibrarySideEffects()
})

beforeEach(() => {
  listed = []
  infoState = 'stale'
  infoCalls = 0
  infos = []
  ;(window as unknown as { api: unknown }).api = {
    logError: () => undefined,
    logInfo: (m: string) => infos.push(m),
    storeNew: () => undefined,
    storeHas: () => false,
    storeGet: (_store: string, key: string, dflt?: unknown) =>
      key.startsWith('__timestamp.') ? '2026-01-01T00:00:00Z' : dflt,
    storeSet: () => undefined,
    refreshLibrary: async () => undefined,
    checkGameUpdates: async () => listed,
    getSteamUpdateInfo: async () => {
      infoCalls += 1
      return infoState === null
        ? null
        : {
            kind: 'registered',
            state: infoState,
            installedBuild: '100',
            targetBuild: '200',
            branch: 'public'
          }
    }
  }
  window.localStorage.clear()
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

describe('a Refresh follows the detection pass', () => {
  it('drops a Steam game the pass no longer lists, from the store, localStorage and the page', async () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK, OTHER] })
    const view = render(createElement(Badges))
    expect(view.getByTestId(WAZHACK).textContent).toBe('update available')

    // The ACF was restored: the pass lists only the game still behind.
    listed = [OTHER]
    await act(async () => {
      await lib().refresh(
        'steam',
        true,
        undefined,
        'action-icons-refresh-button'
      )
    })

    expect(lib().gameUpdates).toEqual([OTHER])
    expect(
      JSON.parse(window.localStorage.getItem('updates') ?? 'null')
    ).toEqual([OTHER])
    expect(view.getByTestId(WAZHACK).textContent).toBe('current')
    expect(view.getByTestId(OTHER).textContent).toBe('update available')
  })

  it('keeps a game the pass still lists', async () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK] })
    const view = render(createElement(Badges))

    listed = [WAZHACK]
    await act(async () => {
      await lib().refresh(
        'steam',
        true,
        undefined,
        'action-icons-refresh-button'
      )
    })

    expect(lib().gameUpdates).toEqual([WAZHACK])
    expect(
      JSON.parse(window.localStorage.getItem('updates') ?? 'null')
    ).toEqual([WAZHACK])
    expect(view.getByTestId(WAZHACK).textContent).toBe('update available')
  })
})

describe('the game page follows the ACF', () => {
  async function mountInfo(appName: string) {
    const view = render(
      createElement(
        'div',
        null,
        createElement(Badges),
        createElement(SteamUpdateInfo, { appName, hasUpdate: true })
      )
    )
    await act(async () => {
      await Promise.resolve()
    })
    return view
  }

  it('drops the badge, in the store and localStorage, when the info answers current', async () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK, OTHER] })
    infoState = 'current'
    const view = await mountInfo(WAZHACK)

    expect(infoCalls).toBeGreaterThan(0)
    expect(lib().gameUpdates).toEqual([OTHER])
    expect(
      JSON.parse(window.localStorage.getItem('updates') ?? 'null')
    ).toEqual([OTHER])
    expect(view.getByTestId(WAZHACK).textContent).toBe('current')
    expect(
      infos.filter((m) => m.includes('[gameUpdates] dropped appIds=264160'))
    ).toHaveLength(1)
  })

  it('drops the badge when the info answers unknown', async () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK] })
    infoState = 'unknown'
    await mountInfo(WAZHACK)
    expect(lib().gameUpdates).toEqual([])
  })

  it('keeps the badge when the info answers stale', async () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK] })
    infoState = 'stale'
    const view = await mountInfo(WAZHACK)

    expect(infoCalls).toBeGreaterThan(0)
    expect(lib().gameUpdates).toEqual([WAZHACK])
    expect(view.getByTestId(WAZHACK).textContent).toBe('update available')
  })

  it('keeps the badge when the info could not be read (null)', async () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK] })
    infoState = null
    await mountInfo(WAZHACK)
    expect(lib().gameUpdates).toEqual([WAZHACK])
  })

  it('dropGameUpdate leaves other badges and a game not listed alone', () => {
    useLibraryState.setState({ gameUpdates: [WAZHACK, OTHER] })
    lib().dropGameUpdate('999', 'test')
    expect(lib().gameUpdates).toEqual([WAZHACK, OTHER])
    lib().dropGameUpdate(OTHER, 'test')
    expect(lib().gameUpdates).toEqual([WAZHACK])
  })
})
