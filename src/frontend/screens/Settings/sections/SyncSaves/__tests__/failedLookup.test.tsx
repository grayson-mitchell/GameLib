/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import { useState } from 'react'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import type { SettingsContextType } from 'frontend/types'
import SettingsContext from 'frontend/screens/Settings/SettingsContext'
import GOGSyncSaves from '../gog'

// Empty resources: t(key, default) returns the English default.
void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

/**
 * WR-14: `getDefaultSavePath` rejects when GameLib could not find out where a
 * game keeps its saves. Both stores' sections stop searching, leave the field to
 * pick a folder by hand, and write nothing over a folder that is already set.
 */

// The key the searching line shows with empty resources.
const SEARCHING = 'Trying to detect the correct save folder (click to cancel)'
const RETRY = /\(click to retry\)$/

const getDefaultSavePath = jest.fn()
const logError = jest.fn()

beforeEach(() => {
  getDefaultSavePath.mockReset()
  logError.mockReset()
  Object.assign(window, {
    api: { getDefaultSavePath, logError, logInfo: jest.fn() }
  })
  jest.spyOn(console, 'error').mockImplementation(() => undefined)
})

afterEach(() => {
  cleanup()
  jest.restoreAllMocks()
})

const settings: SettingsContextType = {
  getSetting: ((_key: string, fallback: unknown) =>
    fallback) as SettingsContextType['getSetting'],
  setSetting: jest.fn(),
  config: {},
  isDefault: false,
  appName: 'game',
  runner: 'gog',
  gameInfo: { install: { install_path: '/games/x' } } as never,
  isMacNative: false,
  isLinuxNative: false
}

async function mount(section: React.ReactNode) {
  let result!: ReturnType<typeof render>
  await act(async () => {
    result = render(
      <SettingsContext.Provider value={settings}>
        {section}
      </SettingsContext.Provider>
    )
  })
  return result
}

async function clickRetry(result: ReturnType<typeof render>) {
  await act(async () => {
    fireEvent.click(result.getByText(RETRY))
  })
}

function folderField(result: ReturnType<typeof render>): string | undefined {
  return result.container.querySelector<HTMLInputElement>('#inputSavePath')
    ?.value
}

/** Keeps `gogSaves` the way the settings screen does, and records each write. */
function GogSection({
  initial,
  onWrite
}: {
  initial: GOGCloudSavesLocation[]
  onWrite: (saves: GOGCloudSavesLocation[]) => void
}) {
  const [saves, setSaves] = useState(initial)
  return (
    <GOGSyncSaves
      gogSaves={saves}
      setGogSaves={(next) => {
        onWrite(next)
        setSaves(next)
      }}
      autoSyncSaves={false}
      setAutoSyncSaves={jest.fn()}
      syncCommands={[{ name: 'Download', value: '--skip-upload' }]}
      featureSupported
      isLinuxNative={false}
    />
  )
}

const SET = [{ name: 'saves', location: '/k' }]

describe('GOGSyncSaves and a lookup that fails', () => {
  test('stops searching, shows the folder field and keeps the set folder', async () => {
    getDefaultSavePath.mockRejectedValue('gog_default_save_paths:failed')
    const onWrite = jest.fn()

    const result = await mount(<GogSection initial={SET} onWrite={onWrite} />)

    expect(result.queryByText(SEARCHING)).toBeNull()
    expect(folderField(result)).toBe('/k')
    expect(onWrite).not.toHaveBeenCalled()
    expect(logError).toHaveBeenCalledWith(
      expect.stringContaining('getDefaultSavePath failed for game')
    )
  })

  test('with nothing set, still offers a field to pick a folder by hand', async () => {
    getDefaultSavePath.mockRejectedValue('gog_default_save_paths:failed')
    const onWrite = jest.fn()

    const result = await mount(<GogSection initial={[]} onWrite={onWrite} />)

    expect(result.queryByText(SEARCHING)).toBeNull()
    expect(onWrite).toHaveBeenCalledWith([{ name: '', location: '' }])
    expect(folderField(result)).toBe('')
  })

  test('a Retry that fails writes nothing and keeps the set folder', async () => {
    getDefaultSavePath
      .mockResolvedValueOnce(SET)
      .mockRejectedValue('gog_default_save_paths:failed')
    const onWrite = jest.fn()
    const result = await mount(<GogSection initial={SET} onWrite={onWrite} />)
    onWrite.mockClear()

    await clickRetry(result)

    expect(getDefaultSavePath).toHaveBeenCalledTimes(2)
    expect(onWrite).not.toHaveBeenCalled()
    expect(folderField(result)).toBe('/k')
    expect(result.queryByText(SEARCHING)).toBeNull()
  })

  test('a Retry looks again from an empty list and writes the answer', async () => {
    getDefaultSavePath
      .mockResolvedValueOnce(SET)
      .mockResolvedValue([{ name: 'saves', location: '/n' }])
    const result = await mount(<GogSection initial={SET} onWrite={jest.fn()} />)

    await clickRetry(result)

    expect(getDefaultSavePath).toHaveBeenLastCalledWith('game', 'gog', [])
    expect(folderField(result)).toBe('/n')
  })
})
