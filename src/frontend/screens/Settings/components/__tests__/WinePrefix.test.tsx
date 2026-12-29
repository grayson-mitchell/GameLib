/**
 * @jest-environment jsdom
 */
/**
 * quick 261229-c3f: the FAQ line of the Wine prefix help box is a link, with
 * the address the shell opens.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { readFileSync } from 'fs'
import { join } from 'path'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import {
  act,
  cleanup,
  createEvent,
  fireEvent,
  render,
  screen
} from '@testing-library/react'
import type { SettingsContextType } from 'frontend/types'

// jsdom has no structuredClone, and the Settings screen's index (where the
// default Wine version lives) calls it when it loads.
Object.assign(globalThis, {
  structuredClone: (value: unknown) =>
    JSON.parse(JSON.stringify(value)) as unknown
})

const SettingsContext = jest.requireActual<
  typeof import('frontend/screens/Settings/SettingsContext')
>('frontend/screens/Settings/SettingsContext').default
const WinePrefix =
  jest.requireActual<typeof import('../WinePrefix')>('../WinePrefix').default
const useUiState = jest.requireActual<typeof import('frontend/state/uiState')>(
  'frontend/state/uiState'
).default

const openWinePrefixFAQ = jest.fn()
// Importing the screen attaches the real API, so the fake goes in afterwards.
Object.assign(window, {
  api: {
    openWinePrefixFAQ,
    gamepadAction: () => Promise.resolve(undefined),
    logError: () => undefined
  }
})

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const FAQ_URL = 'https://wiki.winehq.org/FAQ#Wineprefixes'

const context: SettingsContextType = {
  getSetting: (_key, fallback) => fallback,
  setSetting: () => null,
  config: {},
  isDefault: false,
  appName: '1207658930',
  runner: 'gog',
  gameInfo: undefined,
  isMacNative: false,
  isLinuxNative: false
}

async function openHelp() {
  useUiState.setState({ platform: 'linux' })
  await act(() => {
    render(
      <SettingsContext.Provider value={context}>
        <WinePrefix />
      </SettingsContext.Provider>
    )
    return Promise.resolve()
  })
  await act(() => {
    fireEvent.click(screen.getByRole('button', { name: 'Wine Prefix' }))
    return Promise.resolve()
  })
}

afterEach(cleanup)

describe('the WinePrefix FAQ line', () => {
  it('is a link with the FAQ address, reachable by keyboard', async () => {
    await openHelp()
    const link = screen.getByRole('link', { name: 'WinePrefix FAQ' })

    expect(link.getAttribute('href')).toBe(FAQ_URL)
    expect(link.classList.contains('underlined')).toBe(true)
    link.focus()
    expect(document.activeElement).toBe(link)
  })

  it('opens the page through the shell and leaves the window where it is', async () => {
    await openHelp()
    const link = screen.getByRole('link', { name: 'WinePrefix FAQ' })
    const click = createEvent.click(link)

    fireEvent(link, click)

    expect(openWinePrefixFAQ).toHaveBeenCalledTimes(1)
    expect(click.defaultPrevented).toBe(true)
  })

  it('names the page the shell opens', () => {
    const shell = readFileSync(
      join(__dirname, '../../../../../../src-tauri/src/app_shell_native.rs'),
      'utf-8'
    )

    expect(shell).toContain(`const WINEPREFIX_FAQ_URL: &str = "${FAQ_URL}";`)
  })
})
