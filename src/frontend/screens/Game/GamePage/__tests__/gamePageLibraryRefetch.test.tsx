/**
 * @jest-environment jsdom
 */
/**
 * quick 261207-hqh: an open game page refetches its GameInfo when the library
 * of its own store changes (todo 2026-12-07-amazon-game-page-not-updated-after-
 * install). The real GamePage default export is mounted; each row replaces one
 * store's library and expects another `getGameInfo` call. Epic, gog and steam
 * are the controls that prove the harness can see a refetch; the nile row is the
 * one that was missing.
 *
 * No module is mocked. `getGameInfo` is observed through `window.api`, because the
 * frontend helper is a thin wrapper over `window.api.getGameInfo(appName, runner)`.
 * Asset and sanitize-html imports resolve through the frontend jest config's
 * moduleNameMapper (see src/frontend/__mocks__/assetUrlStub.js and sanitizeHtmlStub.js).
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { use as registerI18nextPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { act, cleanup, render } from '@testing-library/react'
import type { GameInfo } from 'common/types'
import useLibraryState from 'frontend/state/libraryState'
import { resetAllStores } from 'frontend/state/storeKit'
import GamePage from '../index'

void registerI18nextPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

// Plain variables and functions, not jest.fn(): the frontend jest config sets
// resetMocks, which drops a jest.fn implementation before each test.
let getGameInfoCalls: Array<[string, string]> = []
let getGameInfoImpl: () => Promise<GameInfo | null> = () =>
  Promise.resolve(null)

const game = (runner: string, isInstalled: boolean): GameInfo =>
  ({
    app_name: 'kib',
    title: 'Kiborg',
    runner,
    is_installed: isInstalled,
    install: {}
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
      if (name === 'getGameInfo')
        return (appName: string, runner: string) => {
          getGameInfoCalls.push([appName, runner])
          return getGameInfoImpl()
        }
      if (name === 'getInstallInfo') return () => Promise.resolve(null)
      return () => Promise.resolve(null)
    }
  }
)

const mountGamePage = async (gameInfo: GameInfo) => {
  const view = render(
    <MemoryRouter
      initialEntries={[{ pathname: '/gamepage/nile/kib', state: { gameInfo } }]}
    >
      <Routes>
        <Route path="/gamepage/:runner/:appName" element={<GamePage />} />
      </Routes>
    </MemoryRouter>
  )
  // hasStatus resolves its status asynchronously and the refetch effect only
  // runs once status is set.
  await act(async () => {})
  await act(async () => {})
  return view
}

const pushLibrary = async (key: string, entry: GameInfo) => {
  act(() => useLibraryState.setState({ [key]: [entry] }))
  await act(async () => {})
}

beforeEach(() => {
  getGameInfoCalls = []
  getGameInfoImpl = () => Promise.resolve(game('nile', false))
  Object.assign(window, { api: apiProxy })
  useLibraryState.setState({
    epicLibrary: [],
    gogLibrary: [],
    amazonLibrary: [game('nile', false)],
    steamLibrary: [],
    sideloadedLibrary: []
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

describe('GamePage library refetch', () => {
  it('Test 1: mounting a nile game page fetches its game info', async () => {
    await mountGamePage(game('nile', false))

    expect(getGameInfoCalls.length).toBeGreaterThanOrEqual(1)
    for (const call of getGameInfoCalls) {
      expect(call).toEqual(['kib', 'nile'])
    }
  })

  it.each([
    ['legendary', 'epicLibrary'],
    ['gog', 'gogLibrary'],
    ['nile', 'amazonLibrary'],
    ['steam', 'steamLibrary']
  ])(
    "Test 2: a %s library push refetches this page's game info",
    async (runner, key) => {
      await mountGamePage(game('nile', false))
      const before = getGameInfoCalls.length

      await pushLibrary(key, game(runner, true))

      expect(getGameInfoCalls.length).toBeGreaterThan(before)
      expect(getGameInfoCalls[getGameInfoCalls.length - 1]).toEqual([
        'kib',
        'nile'
      ])
    }
  )
})
