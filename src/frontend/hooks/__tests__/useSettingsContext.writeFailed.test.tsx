/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, renderHook } from '@testing-library/react'
import { resetAllStores } from 'frontend/state/storeKit'
import useSettingsContext from '../useSettingsContext'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

type Listener = (e: unknown, payload: unknown) => void

const listeners = new Set<Listener>()
const stored: Record<string, unknown> = {}
const requestAppSettings = jest.fn()
const requestGameSettings = jest.fn()
const setSetting = jest.fn()

beforeEach(() => {
  listeners.clear()
  for (const key of Object.keys(stored)) delete stored[key]
  stored.maxWorkers = 1
  requestAppSettings
    .mockReset()
    .mockImplementation(() => Promise.resolve({ ...stored }))
  requestGameSettings
    .mockReset()
    .mockImplementation(() => Promise.resolve({ ...stored }))
  Object.assign(window, {
    api: {
      requestAppSettings,
      requestGameSettings,
      setSetting,
      handleSettingWriteFailed: (listener: Listener) => {
        listeners.add(listener)
        return () => listeners.delete(listener)
      }
    }
  })
})
afterEach(() => {
  cleanup()
  resetAllStores()
})

const push = (payload: unknown) =>
  act(() => {
    listeners.forEach((listener) => listener({}, payload))
    return Promise.resolve()
  })

async function mount(appName: string, onSettingWriteFailed?: () => void) {
  let hook!: ReturnType<
    typeof renderHook<ReturnType<typeof useSettingsContext>, unknown>
  >
  await act(() => {
    hook = renderHook(() =>
      useSettingsContext({ appName, onSettingWriteFailed })
    )
    return Promise.resolve()
  })
  return hook
}

describe.each([
  ['the global settings', 'default', requestAppSettings, 'other'],
  ['a game', '264160', requestGameSettings, 'default']
])('a failed write of %s', (_name, appName, read, otherAppName) => {
  const shown = (hook: Awaited<ReturnType<typeof mount>>) =>
    hook.result.current?.getSetting('maxWorkers', 0)

  it('shows the stored value again', async () => {
    const failed = jest.fn()
    const hook = await mount(appName, failed)
    expect(shown(hook)).toBe(1)

    await act(() => {
      hook.result.current?.setSetting('maxWorkers', 4)
      return Promise.resolve()
    })
    expect(shown(hook)).toBe(4)

    await push({ appName, key: 'maxWorkers' })
    expect(shown(hook)).toBe(1)
    expect(failed).toHaveBeenCalledTimes(1)
  })

  it("does not read again for another app's push", async () => {
    const failed = jest.fn()
    await mount(appName, failed)
    const reads = read.mock.calls.length

    await push({ appName: otherAppName, key: 'maxWorkers' })
    expect(read.mock.calls.length).toBe(reads)
    expect(failed).not.toHaveBeenCalled()
  })
})
