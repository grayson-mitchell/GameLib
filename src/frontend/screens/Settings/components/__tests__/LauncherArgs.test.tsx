/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, render } from '@testing-library/react'
import type { Runner } from 'common/types'
import type { SteamDirectLaunchView } from 'common/types/steam'
import type { SettingsContextType } from 'frontend/types'
import SettingsContext from 'frontend/screens/Settings/SettingsContext'
import LauncherArgs from '../LauncherArgs'

// Empty resources: t(key, default) returns the English default, and the InfoBox help key returns itself.
void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const UNTERMINATED = 'A quote here is never closed. Add the closing quote.'
const LONE_BACKSLASH =
  'This ends in a lone backslash. Remove it, or put a character after it.'
const COMMAND_ERROR =
  'The %command% syntax from Steam is not valid as game arguments.'
const ENV_ERROR = 'Environment variables must be configured in the table below.'

const verdict = jest.fn()

function ctx(
  isDefault: boolean,
  stored: string,
  runner: Runner,
  withoutSteam: boolean
): SettingsContextType {
  return {
    getSetting: ((key: string, fallback: unknown) =>
      key === 'launcherArgs'
        ? stored
        : key === 'launchWithoutSteam'
          ? withoutSteam
          : fallback) as SettingsContextType['getSetting'],
    setSetting: jest.fn(),
    config: {},
    isDefault,
    appName: 'app',
    runner,
    gameInfo: undefined,
    isMacNative: false,
    isLinuxNative: false
  }
}

async function mount(
  stored: string,
  isDefault = false,
  runner: Runner = 'legendary',
  withoutSteam = false
) {
  let result!: ReturnType<typeof render>
  await act(() => {
    result = render(
      <SettingsContext.Provider
        value={ctx(isDefault, stored, runner, withoutSteam)}
      >
        <LauncherArgs />
      </SettingsContext.Provider>
    )
    return Promise.resolve()
  })
  return result
}

const errorText = (container: HTMLElement) =>
  container.querySelector('.error')?.textContent ?? null

beforeEach(() => {
  verdict.mockReset()
  Object.assign(window, { api: { steamDirectLaunchVerdict: verdict } })
})
afterEach(cleanup)

describe('LauncherArgs inline errors', () => {
  it.each([
    ['an unterminated quote', '-a "b c', UNTERMINATED],
    ['a lone trailing backslash', '-a b\\', LONE_BACKSLASH],
    ['quoting before %command%', '"%command%', UNTERMINATED],
    ['%command%', '%command%', COMMAND_ERROR],
    ['an environment variable', 'FOO=1', ENV_ERROR]
  ])('flags %s', async (_name, stored, message) => {
    const { container } = await mount(stored)

    expect(errorText(container)).toBe(message)
  })

  it.each([['-a "b c"'], ['a\\ b'], ["'a\\b'"], ['']])(
    'shows no error for %j',
    async (stored) => {
      const { container } = await mount(stored)

      expect(container.querySelector('#launcherArgs')).not.toBeNull()
      expect(errorText(container)).toBeNull()
    }
  )

  it('does not repeat the typed text in the message', async () => {
    const { container } = await mount('-a "secret')

    expect(errorText(container)).toBe(UNTERMINATED)
    expect(errorText(container)).not.toContain('secret')
  })

  it.each([
    ['steam', true],
    ['legendary', false]
  ] as const)(
    'the help of a %s game says Steam may ask about the arguments: %s',
    async (runner, says) => {
      const { container } = await mount('', false, runner)
      await act(() => {
        container.querySelector<HTMLButtonElement>('button.helpLink')?.click()
        return Promise.resolve()
      })

      const text = document.body.textContent ?? ''
      expect(text).toContain('Passed to the game executable')
      expect(text.includes('Steam may ask you')).toBe(says)
    }
  )

  it('renders nothing in the default settings', async () => {
    const { container } = await mount('-a "b c', true)

    expect(container.innerHTML).toBe('')
  })
})

describe('the note that Steam may ask about the arguments (270102-idd)', () => {
  const note = (container: HTMLElement) =>
    container.querySelector('.settingsWarning')?.textContent ?? null
  const applies = (
    warning: 'none' | 'steam-api' | 'unknown'
  ): SteamDirectLaunchView => ({ applies: true, kind: 'mac-native', warning })

  it.each(['steam-api', 'unknown'] as const)(
    'shows for a %s verdict, without the typed text',
    async (warning) => {
      verdict.mockResolvedValue(applies(warning))
      const { container } = await mount('-a secret', false, 'steam', true)

      expect(verdict).toHaveBeenCalledWith('app')
      expect(note(container)).toContain('Steam then asks you to allow')
      expect(note(container)).not.toContain('secret')
    }
  )

  it.each([
    ['a game that does not use Steam', applies('none')],
    ['a game with Steam DRM', { applies: false, reason: 'steam-drm' }]
  ])('does not show for %s', async (_name, view) => {
    verdict.mockResolvedValue(view)
    const { container } = await mount('-a', false, 'steam', true)

    expect(verdict).toHaveBeenCalledTimes(1)
    expect(note(container)).toBeNull()
  })

  it('does not show when the verdict cannot be read', async () => {
    verdict.mockRejectedValue(new Error('no'))
    const { container } = await mount('-a', false, 'steam', true)

    expect(note(container)).toBeNull()
  })

  it.each([
    ['no arguments', ' ', 'steam', true],
    ['the setting off', '-a', 'steam', false],
    ['another store', '-a', 'legendary', true]
  ] as const)(
    'does not ask for a verdict with %s',
    async (_name, stored, runner, withoutSteam) => {
      verdict.mockResolvedValue(applies('steam-api'))
      const { container } = await mount(stored, false, runner, withoutSteam)

      expect(verdict).not.toHaveBeenCalled()
      expect(note(container)).toBeNull()
    }
  )
})
