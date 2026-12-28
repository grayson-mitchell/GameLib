/**
 * @jest-environment jsdom
 */
/**
 * Flags in the language list (quick 261229-c3e). Windows has no flag emoji, so a flag shows there as
 * two letters; the list carries names only on that system. The component is the real one.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import LanguageSelector, { FlagPosition } from '../index'
import useUiState from 'frontend/state/uiState'
import { resetAllStores } from 'frontend/state/storeKit'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

beforeEach(() => {
  Object.assign(window, {
    api: { storeNew: jest.fn(), storeGet: jest.fn(), logError: jest.fn() }
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const REGIONAL_INDICATOR = /[\u{1F1E6}-\u{1F1FF}]/u

function openOptions(
  platform: NodeJS.Platform,
  position: FlagPosition = FlagPosition.PREPEND
): string[] {
  useUiState.setState({ platform })
  render(
    <MemoryRouter>
      <LanguageSelector flagPossition={position} hideLabel />
    </MemoryRouter>
  )
  fireEvent.mouseDown(document.querySelector('[aria-haspopup="listbox"]')!)
  return screen.getAllByRole('option').map((node) => node.textContent ?? '')
}

describe('language list flags per system', () => {
  it.each([FlagPosition.PREPEND, FlagPosition.APPEND])(
    'win32 (%s): names only',
    (position) => {
      const options = openOptions('win32', position)

      expect(options).toContain('English')
      expect(options.filter((o) => REGIONAL_INDICATOR.test(o))).toEqual([])
    }
  )

  it('win32: the closed field shows no flag either', () => {
    openOptions('win32')

    expect(
      document.querySelector('[aria-haspopup="listbox"]')!.textContent
    ).toBe('English')
  })

  it.each(['darwin', 'linux'] as const)('%s: flag and name', (platform) => {
    expect(openOptions(platform)).toContain('\u{1F1EC}\u{1F1E7} English')
  })

  it('darwin, appended: name and flag', () => {
    expect(openOptions('darwin', FlagPosition.APPEND)).toContain(
      'English \u{1F1EC}\u{1F1E7}'
    )
  })
})
