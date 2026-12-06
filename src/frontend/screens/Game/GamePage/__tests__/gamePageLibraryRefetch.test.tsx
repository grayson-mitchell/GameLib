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

// vite `?url` asset import: not resolvable under Jest, so it needs `virtual: true`.
jest.mock('frontend/assets/gamelib_card.svg?url', () => 'mock-fallback.svg', {
  virtual: true
})

// The real module imports raw svg and png assets that jest cannot transform.
jest.mock('frontend/components/UI/StoreLogos', () => ({
  __esModule: true,
  default: () => null
}))

// ESM-only; the page only needs the string back.
jest.mock('sanitize-html', () => ({
  __esModule: true,
  default: (html: string) => html
}))

// GamePage only uses LaunchOptionSelector; the real barrel drags in the whole
// Settings screen and a png.
jest.mock('frontend/screens/Settings/components', () => ({
  LaunchOptionSelector: () => null
}))

// Plain functions behind mock-prefixed variables, not jest.fn(): the frontend
// jest config sets resetMocks, which drops a jest.fn implementation before each test.
let mockGetGameInfoCalls: Array<[string, string]> = []
let mockGetGameInfoImpl: () => Promise<GameInfo | null> = () =>
  Promise.resolve(null)

jest.mock('frontend/helpers', () => ({
  ...jest.requireActual('frontend/helpers'),
  getGameInfo: (appName: string, runner: string) => {
    mockGetGameInfoCalls.push([appName, runner])
    return mockGetGameInfoImpl()
  },
  getInstallInfo: () => Promise.resolve(null)
}))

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
      if (name === 'getAchievements') return () => Promise.resolve([])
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
  mockGetGameInfoCalls = []
  mockGetGameInfoImpl = () => Promise.resolve(game('nile', false))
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

    expect(mockGetGameInfoCalls.length).toBeGreaterThanOrEqual(1)
    for (const call of mockGetGameInfoCalls) {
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
      const before = mockGetGameInfoCalls.length

      await pushLibrary(key, game(runner, true))

      expect(mockGetGameInfoCalls.length).toBeGreaterThan(before)
      expect(mockGetGameInfoCalls[mockGetGameInfoCalls.length - 1]).toEqual([
        'kib',
        'nile'
      ])
    }
  )
})
