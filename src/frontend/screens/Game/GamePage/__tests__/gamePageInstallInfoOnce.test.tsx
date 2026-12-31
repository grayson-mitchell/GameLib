/**
 * @jest-environment jsdom
 */
/**
 * quick 261220-gss: an open game page asks for install info once per title and
 * platform, not once per `gameInfo` or library object change (todo
 * 2026-12-11-legendary-info-runs-duplicated-per-game-page). The real GamePage
 * default export is mounted and `getInstallInfo` is observed through
 * `window.api`. The harness is the one of gamePageLibraryRefetch.test.tsx.
 *
 * quick 261227-hqh: a failed read of the install details leaves the page in
 * place, is logged once, and is said only where the details are needed.
 *
 * quick 261231-dm2: a read refused for the store's certificate says so.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { use as registerI18nextPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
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

// The answer of `getInstallInfo` and of the game settings read, and every line
// the page writes to the log.
const sizes = () =>
  Promise.resolve({
    game: { id: 'kib' },
    // Non-zero sizes: a zero size marks the title not installable.
    manifest: { disk_size: 1, download_size: 1, languages: [] }
  })
let installInfoImpl: () => Promise<unknown> = sizes
let gameSettingsImpl: () => Promise<unknown> = () =>
  Promise.resolve({ wineVersion: { type: 'wine' } })
let errorLines: string[] = []

const apiProxy = new Proxy(
  {},
  {
    get: (_target, name: string) => {
      if (name.startsWith('handle')) return () => noopUnsubscribe
      if (name === 'logError')
        return (line: string) => {
          errorLines.push(line)
        }
      if (name === 'requestGameSettings') return () => gameSettingsImpl()
      if (name.startsWith('request'))
        return () => Promise.resolve({ wineVersion: { type: 'wine' } })
      if (name === 'getAchievements' || name === 'getLaunchOptions')
        return () => Promise.resolve([])
      if (name === 'getGameInfo') return () => getGameInfoImpl()
      if (name === 'getInstallInfo')
        return (...args: unknown[]) => {
          getInstallInfoCalls.push(args)
          return installInfoImpl()
        }
      return () => Promise.resolve(null)
    }
  }
)

const settle = async () => {
  await act(async () => {})
  await act(async () => {})
}

const mountGamePage = async (entry: GameInfo = game()) => {
  render(
    <MemoryRouter
      initialEntries={[
        {
          pathname: `/gamepage/${entry.runner}/${entry.app_name}`,
          state: { gameInfo: entry }
        }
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
  errorLines = []
  installInfoImpl = sizes
  gameSettingsImpl = () => Promise.resolve({ wineVersion: { type: 'wine' } })
  jest.spyOn(console, 'error').mockImplementation(() => undefined)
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
  jest.restoreAllMocks()
})

describe('GamePage install info', () => {
  it('Test 1: a page open asks once across a refetch and a library push', async () => {
    await mountGamePage()

    await pushEpicLibrary(game())

    expect(getInstallInfoCalls).toHaveLength(1)
    expect(getInstallInfoCalls[0]?.slice(0, 3)).toEqual([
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
    expect(getInstallInfoCalls.at(-1)?.slice(0, 3)).toEqual([
      'kib',
      'legendary',
      'Mac'
    ])
  })

  it('Test 3: offline asks nothing, going online asks once', async () => {
    await setConnectivity('offline')
    await mountGamePage()
    expect(getInstallInfoCalls).toHaveLength(0)

    await setConnectivity('online')

    expect(getInstallInfoCalls).toHaveLength(1)
  })
})

const FAILURE = "Couldn't load the install details. Details are in the log."

const balrum = {
  app_name: '1207658930',
  title: 'Balrum',
  runner: 'gog',
  is_installed: true,
  install: {
    platform: 'windows',
    install_path: 'C:/Games/Balrum',
    install_size: '1 GB',
    version: '1'
  }
} as unknown as GameInfo

const errorPage = () => document.querySelector('.errorComponent')
const installFacts = () => document.querySelector('.installTab .installFacts')
const installInfoLines = () =>
  errorLines.filter((line) => line.includes('install details'))

// The sizes are fact rows: the label, then the value.
const factValue = (label: string) =>
  screen.getByText(label).closest('.fact')?.querySelector('.fact__value')
    ?.textContent

describe('GamePage with the install details unread', () => {
  it.each([
    ['answers nothing', () => Promise.resolve(null)],
    ['rejects', () => Promise.reject(new Error('gogdl'))]
  ])(
    'keeps the page of a running game when the read %s, with one error line',
    async (_name, answer) => {
      installInfoImpl = answer
      // The Install tab of an installed game names its Wine.
      gameSettingsImpl = () =>
        Promise.resolve({
          wineVersion: { type: 'wine', name: 'Wine - 10' },
          winePrefix: '/tmp/prefix'
        })
      getGameInfoImpl = () => Promise.resolve(balrum)
      useLibraryState.setState({
        gogLibrary: [balrum],
        libraryStatus: [
          { appName: balrum.app_name, runner: 'gog', status: 'playing' }
        ]
      })

      await mountGamePage(balrum)
      // Renders again and again, asking nothing new.
      await setConnectivity('online')
      act(() => useLibraryState.setState({ gogLibrary: [{ ...balrum }] }))
      await settle()

      expect(getInstallInfoCalls).toHaveLength(1)
      expect(errorPage()).toBeNull()
      expect(installFacts()).not.toBeNull()
      // The running game's Stop button is still there.
      expect(document.querySelector('[data-icon="stop"]')).not.toBeNull()
      expect(installInfoLines()).toHaveLength(1)
      expect(installInfoLines()[0]).toContain('Balrum')
      expect(installInfoLines()[0]).toContain('gog')
    }
  )

  it('says both sizes are unknown with Retry, and a Retry that answers shows them', async () => {
    installInfoImpl = () => Promise.resolve(null)
    await mountGamePage()

    expect(errorPage()).toBeNull()
    expect(factValue('Download size')).toBe('Unknown')
    expect(factValue('Install size')).toBe('Unknown')
    expect(screen.getByRole('alert').textContent).toContain(FAILURE)

    installInfoImpl = () =>
      Promise.resolve({
        game: { id: 'kib' },
        manifest: {
          disk_size: 2048,
          download_size: 1024,
          languages: []
        }
      })
    fireEvent.click(screen.getByText('Retry'))
    await settle()

    expect(getInstallInfoCalls).toHaveLength(2)
    expect(screen.queryByRole('alert')).toBeNull()
    expect(factValue('Download size')).toContain('1')
    expect(factValue('Download size')).not.toBe('Unknown')
    expect(factValue('Install size')).not.toBe('Unknown')
  })

  it('asks again for another platform and starts without the old failure', async () => {
    installInfoImpl = () => Promise.resolve(null)
    await mountGamePage()
    expect(screen.getByRole('alert')).toBeTruthy()

    installInfoImpl = () => new Promise(() => undefined)
    const onMac = {
      ...game(),
      install: { platform: 'Mac' }
    } as unknown as GameInfo
    getGameInfoImpl = () => Promise.resolve(onMac)
    await pushEpicLibrary(onMac)

    expect(getInstallInfoCalls.at(-1)?.[2]).toBe('Mac')
    expect(screen.queryByRole('alert')).toBeNull()
    expect(factValue('Download size')).not.toBe('Unknown')
  })

  it('still shows the error page for unreadable game settings, with no log from the render', async () => {
    let settingsReads = 0
    gameSettingsImpl = () => {
      settingsReads += 1
      return Promise.reject(new Error('settings unreadable'))
    }
    await mountGamePage()
    await setConnectivity('offline')

    expect(errorPage()).not.toBeNull()
    const lines = errorLines.filter((line) =>
      line.includes('settings unreadable')
    )
    // At most one line per read, so the render adds none. useSettingsContext
    // reads the settings too and writes no line here.
    expect(lines.length).toBeGreaterThan(0)
    expect(lines.length).toBeLessThanOrEqual(settingsReads)
  })
})

const CERTIFICATE_FAILURE =
  "Couldn't load the install details: the store's security certificate was rejected. Check that this computer's date and time are right."

const refused = () => Promise.resolve({ failure: 'certificate' })

const retry = async () => {
  fireEvent.click(screen.getByText('Retry'))
  await settle()
}

describe('GamePage with the store certificate refused', () => {
  it('names the certificate, logs it once, and a Retry that answers clears it', async () => {
    installInfoImpl = refused
    await mountGamePage()

    expect(errorPage()).toBeNull()
    expect(factValue('Download size')).toBe('Unknown')
    expect(factValue('Install size')).toBe('Unknown')
    const alert = screen.getByRole('alert').textContent
    expect(alert).toContain(CERTIFICATE_FAILURE)
    expect(alert).not.toContain(FAILURE)
    expect(installInfoLines()).toHaveLength(1)
    expect(installInfoLines()[0]).toContain('Kiborg')
    expect(installInfoLines()[0]).toContain('legendary')
    expect(installInfoLines()[0]).toContain('certificate')

    installInfoImpl = sizes
    await retry()

    expect(screen.queryByRole('alert')).toBeNull()
    expect(factValue('Download size')).not.toBe('Unknown')
  })

  it('does not keep the cause when the Retry fails for another reason', async () => {
    installInfoImpl = refused
    await mountGamePage()

    installInfoImpl = () => Promise.resolve(null)
    await retry()

    const alert = screen.getByRole('alert').textContent
    expect(alert).toContain(FAILURE)
    expect(alert).not.toContain('certificate')
    expect(installInfoLines().at(-1)).not.toContain('certificate')
  })
})
