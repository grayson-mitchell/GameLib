/**
 * @jest-environment jsdom
 */
/**
 * quick 261220-gss: an open game page asks for install info once per title and
 * platform, not once per `gameInfo` or library object change (todo
 * 2026-12-11-legendary-info-runs-duplicated-per-game-page). The real GamePage
 * default export is mounted and `getInstallInfo` is observed through
 * `window.api`. The harness is the one of gamePageLibraryRefetch.test.tsx.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { use as registerI18nextPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { act, cleanup, render } from '@testing-library/react'
import type { GameInfo } from 'common/types'
import useLibraryState from 'frontend/state/libraryState'
import { resetAllStores } from 'frontend/state/storeKit'
import useUiState from 'frontend/state/uiState'
import GamePage from '../index'

void registerI18nextPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

// Plain variables and functions, not jest.fn(): the frontend jest config sets
// resetMocks, which drops a jest.fn implementation before each test.
let getInstallInfoCalls: unknown[][] = []
let getGameInfoImpl: () => Promise<GameInfo | null> = () =>
  Promise.resolve(null)

const game = (install: Record<string, unknown> = {}): GameInfo =>
  ({
    app_name: 'kib',
    title: 'Kiborg',
    runner: 'legendary',
    is_installed: Object.keys(install).length > 0,
    install
  }) as unknown as GameInfo

const noopUnsubscribe = () => undefined

const apiProxy = new Proxy(
  {},
  {
    get: (_target, name: string) => {
      if (name.startsWith('handle')) return () => noopUnsubscribe
      if (name.startsWith('request'))
        return () => Promise.resolve({ wineVersion: { type: 'wine' } })
      if (name === 'getAchievements' || name === 'getLaunchOptions')
        return () => Promise.resolve([])
      if (name === 'getGameInfo') return () => getGameInfoImpl()
      if (name === 'getInstallInfo')
        return (...args: unknown[]) => {
          getInstallInfoCalls.push(args)
          // Truthy, with non-zero sizes: null swaps in the error page and a
          // zero size marks the title not installable.
          return Promise.resolve({
            game: { id: 'kib' },
            manifest: { disk_size: 1, download_size: 1, languages: [] }
          })
        }
      return () => Promise.resolve(null)
    }
  }
)

const settle = async () => {
  await act(async () => {})
  await act(async () => {})
}

const mountGamePage = async () => {
  render(
    <MemoryRouter
      initialEntries={[
        { pathname: '/gamepage/legendary/kib', state: { gameInfo: game() } }
      ]}
    >
      <Routes>
        <Route path="/gamepage/:runner/:appName" element={<GamePage />} />
      </Routes>
    </MemoryRouter>
  )
  await settle()
}

const pushEpicLibrary = async (entry: GameInfo) => {
  act(() => useLibraryState.setState({ epicLibrary: [entry] }))
  await settle()
}

const setConnectivity = async (status: 'online' | 'offline') => {
  act(() => useUiState.setState({ connectivity: { status, retryIn: 0 } }))
  await settle()
}

beforeEach(() => {
  getInstallInfoCalls = []
  getGameInfoImpl = () => Promise.resolve(game())
  Object.assign(window, { api: apiProxy })
  useLibraryState.setState({
    epicLibrary: [game()],
    gogLibrary: [],
    amazonLibrary: [],
    steamLibrary: [],
    sideloadedLibrary: []
  })
  useUiState.setState({ connectivity: { status: 'online', retryIn: 0 } })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

describe('GamePage install info', () => {
  it('Test 1: a page open asks once across a refetch and a library push', async () => {
    await mountGamePage()

    await pushEpicLibrary(game())

    expect(getInstallInfoCalls).toHaveLength(1)
    expect(getInstallInfoCalls[0].slice(0, 3)).toEqual([
      'kib',
      'legendary',
      'Windows'
    ])
  })

  it('Test 2: a changed install platform asks again', async () => {
    await mountGamePage()
    const before = getInstallInfoCalls.length
    const installed = game({
      platform: 'Mac',
      install_path: '/games/kib',
      install_size: '1 GB',
      version: '1'
    })
    getGameInfoImpl = () => Promise.resolve(installed)

    await pushEpicLibrary(installed)

    expect(getInstallInfoCalls.length).toBeGreaterThan(before)
    expect(
      getInstallInfoCalls[getInstallInfoCalls.length - 1].slice(0, 3)
    ).toEqual(['kib', 'legendary', 'Mac'])
  })

  it('Test 3: offline asks nothing, going online asks once', async () => {
    await setConnectivity('offline')
    await mountGamePage()
    expect(getInstallInfoCalls).toHaveLength(0)

    await setConnectivity('online')

    expect(getInstallInfoCalls).toHaveLength(1)
  })
})
