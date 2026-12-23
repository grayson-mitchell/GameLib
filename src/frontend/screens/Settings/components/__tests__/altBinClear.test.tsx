/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, render } from '@testing-library/react'
import type { ComponentType } from 'react'
import type { SettingsContextType } from 'frontend/types'
import SettingsContext from 'frontend/screens/Settings/SettingsContext'
import AltGOGdlBin from '../AltGOGdlBin'
import AltLegendaryBin from '../AltLegendaryBin'
import AltNileBin from '../AltNileBin'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const setSetting = jest.fn()

function ctx(key: string, path: string): SettingsContextType {
  return {
    getSetting: ((wanted: string, fallback: unknown) =>
      wanted === key ? path : fallback) as SettingsContextType['getSetting'],
    setSetting,
    config: {},
    isDefault: true,
    appName: 'default',
    runner: 'legendary',
    gameInfo: undefined,
    isMacNative: false,
    isLinuxNative: false
  }
}

beforeEach(() => {
  jest.useFakeTimers()
  setSetting.mockReset()
  const invalid = () => Promise.resolve('invalid')
  Object.assign(window, {
    api: {
      getLegendaryVersion: invalid,
      getGogdlVersion: invalid,
      getNileVersion: invalid
    }
  })
})
afterEach(() => {
  cleanup()
  jest.useRealTimers()
})

const advance = (ms: number) => act(() => jest.advanceTimersByTimeAsync(ms))

describe.each<[string, ComponentType]>([
  ['altLegendaryBin', AltLegendaryBin],
  ['altGogdlBin', AltGOGdlBin],
  ['altNileBin', AltNileBin]
])('the invalid path clear of %s', (key, Control) => {
  const tree = (path: string) => (
    <SettingsContext.Provider value={ctx(key, path)}>
      <Control />
    </SettingsContext.Provider>
  )

  async function mount(path: string) {
    let result!: ReturnType<typeof render>
    await act(() => {
      result = render(tree(path))
      return Promise.resolve()
    })
    return result
  }

  const show = async (result: ReturnType<typeof render>, path: string) => {
    await act(() => {
      result.rerender(tree(path))
      return Promise.resolve()
    })
  }

  it('clears a path once, also when a failed write brings it back', async () => {
    const result = await mount('/bad')
    expect(result.container.textContent).toContain('Version: invalid')
    await advance(2999)
    expect(setSetting).not.toHaveBeenCalled()
    await advance(1)
    expect(setSetting.mock.calls).toEqual([[key, '']])

    // The control shows the unsaved clear, then the re-read brings the path back.
    await show(result, '')
    await show(result, '/bad')
    await advance(10000)
    expect(setSetting.mock.calls).toEqual([[key, '']])
  })

  it('still clears a different invalid path', async () => {
    const result = await mount('/bad')
    await advance(3000)
    await show(result, '/worse')
    await advance(3000)
    expect(setSetting.mock.calls).toEqual([
      [key, ''],
      [key, '']
    ])
  })

  it('never writes for an empty path', async () => {
    await mount('')
    await advance(10000)
    expect(setSetting).not.toHaveBeenCalled()
  })
})
