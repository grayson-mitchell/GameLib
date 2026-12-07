/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, render } from '@testing-library/react'
import type { SettingsContextType } from 'frontend/types'
import SettingsContext from 'frontend/screens/Settings/SettingsContext'
import AlternativeExe, { offersAlternativeExe } from '../AlternativeExe'

// Empty resources: t(key, default) returns the English default.
void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

/**
 * quick 261128-r52, DECISION r52-D1: nile 1.2.0's launch takes no executable option, so an Amazon game's
 * settings offer no Alternative executable.
 */

function ctx(
  isDefault: boolean,
  runner: SettingsContextType['runner']
): SettingsContextType {
  return {
    getSetting: ((_key: string, fallback: unknown) =>
      fallback) as SettingsContextType['getSetting'],
    setSetting: jest.fn(),
    config: {},
    isDefault,
    appName: 'game',
    runner,
    gameInfo: { install: { install_path: '/games/x' } } as never,
    isMacNative: false,
    isLinuxNative: false
  }
}

async function mount(value: SettingsContextType) {
  let result!: ReturnType<typeof render>
  await act(() => {
    result = render(
      <SettingsContext.Provider value={value}>
        <AlternativeExe />
      </SettingsContext.Provider>
    )
    return Promise.resolve()
  })
  return result
}

afterEach(cleanup)

describe('offersAlternativeExe', () => {
  test.each([
    [false, 'legendary', true],
    [false, 'gog', true],
    [false, 'steam', true],
    [false, 'nile', false],
    [false, 'sideload', false],
    [true, 'legendary', false],
    [false, undefined, true]
  ] as const)('isDefault=%s runner=%s gives %s', (isDefault, runner, want) => {
    expect(offersAlternativeExe(isDefault, runner)).toBe(want)
  })
})

describe('AlternativeExe', () => {
  test('an Amazon game shows no Alternative executable control', async () => {
    const { container, queryByText } = await mount(ctx(false, 'nile'))
    expect(queryByText('Alternative executable')).toBeNull()
    expect(container.firstChild).toBeNull()
  })

  test.each(['gog', 'legendary'] as const)(
    'a %s game still shows the control',
    async (runner) => {
      const { queryByText } = await mount(ctx(false, runner))
      expect(queryByText('Alternative executable')).not.toBeNull()
    }
  )
})
