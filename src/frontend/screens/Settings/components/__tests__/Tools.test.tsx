/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import type { SettingsContextType } from 'frontend/types'
import SettingsContext from 'frontend/screens/Settings/SettingsContext'
import { resetAllStores } from 'frontend/state/storeKit'
import useUiState from 'frontend/state/uiState'
import Tools from '../Tools'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const context: SettingsContextType = {
  getSetting: ((_key: string, fallback: unknown) =>
    fallback) as SettingsContextType['getSetting'],
  setSetting: jest.fn(),
  config: {},
  isDefault: false,
  appName: '264160',
  runner: 'legendary',
  gameInfo: undefined,
  isMacNative: false,
  isLinuxNative: false
}

const callTool = jest.fn()
const logError = jest.fn()
let settle: { resolve: () => void; reject: (error: Error) => void }

beforeEach(() => {
  callTool.mockReset().mockImplementation(
    () =>
      new Promise<void>((resolve, reject) => {
        settle = { resolve, reject }
      })
  )
  logError.mockReset()
  Object.assign(window, {
    api: {
      callTool,
      logError,
      getGameInfo: () =>
        Promise.resolve({
          runner: 'legendary',
          install: { install_path: '/games/x' }
        }),
      openDialog: () => Promise.resolve('/picked/setup.exe')
    }
  })
  useUiState.setState({ platform: 'darwin' })
})
afterEach(() => {
  cleanup()
  resetAllStores()
})

async function click(element: Element) {
  await act(() => {
    fireEvent.click(element)
    return new Promise<void>((resolve) => setTimeout(resolve, 0))
  })
}

async function finish(end: () => void) {
  await act(() => {
    end()
    return new Promise<void>((resolve) => setTimeout(resolve, 0))
  })
}

async function mount() {
  let result!: ReturnType<typeof render>
  await act(() => {
    result = render(
      <SettingsContext.Provider value={context}>
        <Tools />
      </SettingsContext.Provider>
    )
    return Promise.resolve()
  })
  return {
    winecfg: result.getByTestId('wineCFG'),
    runExe: result.container.querySelector('a') as HTMLAnchorElement
  }
}

const running = (element: Element) => element.classList.contains('active')

describe('the Tools buttons', () => {
  it('shows Winecfg running until the call resolves', async () => {
    const { winecfg } = await mount()
    await click(winecfg)
    expect(running(winecfg)).toBe(true)

    await finish(() => settle.resolve())
    expect(running(winecfg)).toBe(false)
    expect(logError).not.toHaveBeenCalled()
  })

  it('ignores another Winecfg press until the first one is closed', async () => {
    const { winecfg } = await mount()
    await click(winecfg)
    await click(winecfg)
    expect(callTool).toHaveBeenCalledTimes(1)
    expect(running(winecfg)).toBe(true)

    await finish(() => settle.resolve())
    await click(winecfg)
    expect(callTool).toHaveBeenCalledTimes(2)
  })

  it.each([
    ['winecfg', 'winecfg'],
    ['runExe', 'runExe']
  ] as const)(
    'stops showing %s running and logs one line when the call fails',
    async (button, tool) => {
      const buttons = await mount()
      await click(buttons[button])
      expect(callTool).toHaveBeenCalledWith(
        expect.objectContaining({ tool, appName: '264160' })
      )
      expect(running(buttons[button])).toBe(true)

      await finish(() => settle.reject(new Error('boom')))
      expect(running(buttons[button])).toBe(false)
      expect(logError).toHaveBeenCalledTimes(1)
      expect(logError).toHaveBeenCalledWith(`callTool ${tool} failed: boom`)
    }
  )
})
