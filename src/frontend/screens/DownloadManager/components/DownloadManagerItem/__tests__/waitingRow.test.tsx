/**
 * @jest-environment jsdom
 */
/**
 * What an Up Next row renders and what its buttons send. `status.test.ts` holds
 * the classification; this holds the wiring of it in the row.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import DownloadManagerItem from '../index'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import { resetAllStores } from 'frontend/state/storeKit'
import type { DMQueueElement, GameInfo } from 'common/types'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

const gameInfo = {
  app_name: 'g1',
  runner: 'gog',
  title: 'Game One',
  install: {}
} as GameInfo

const api = {
  getGameInfo: jest.fn(),
  resumeCurrentDownload: jest.fn(),
  removeFromDMQueue: jest.fn(),
  cancelDownload: jest.fn()
}

beforeEach(() => {
  api.getGameInfo.mockResolvedValue(null)
  Object.assign(window, {
    api: {
      storeNew: () => undefined,
      storeGet: (_name: string, _key: string, dflt?: unknown) => dflt,
      storeSet: () => undefined,
      ...api
    }
  })
  useLibraryState.setState({ gogLibrary: [gameInfo] })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const element = (over: Partial<DMQueueElement> = {}): DMQueueElement => ({
  type: 'install',
  addToQueueTime: 1000,
  startTime: 0,
  endTime: 0,
  params: {
    appName: 'g1',
    runner: 'gog',
    path: '/games',
    platformToInstall: 'Windows',
    gameInfo
  },
  ...over
})

/** A row as Up Next renders it: not current, and with nothing to clear it. */
const row = async (
  queued: DMQueueElement,
  props: { current?: boolean; handleClearItem?: () => void } = {}
) => {
  const view = render(
    <MemoryRouter>
      <DownloadManagerItem element={queued} current={false} {...props} />
    </MemoryRouter>
  )
  // The row asks the library for fresh game info once it has mounted.
  await act(async () => Promise.resolve())
  return view
}

const RESUME = 'Resume download'
const REMOVE = 'Remove from Downloads'
const openDialog = () => useUiState.getState().dialogModalOptions

describe('the Resume button of an Up Next row', () => {
  it('resumes a paused waiting download by app name and runner', async () => {
    const view = await row(element({ userPaused: true }))

    fireEvent.click(view.getByTitle(RESUME))

    expect(api.resumeCurrentDownload.mock.calls).toEqual([['g1', 'gog']])
  })

  it('is not shown for a waiting download that is not paused', async () => {
    const view = await row(element({ startTime: 5 }))

    expect(view.getByTitle(REMOVE)).toBeTruthy()
    expect(view.queryByTitle(RESUME)).toBeNull()
  })

  it('is not shown on a finished row', async () => {
    const view = await row(element({ userPaused: true, status: 'done' }), {
      handleClearItem: jest.fn()
    })

    expect(view.queryByTitle(RESUME)).toBeNull()
  })
})

describe('removing an Up Next row', () => {
  it('asks first when the download has started', async () => {
    const view = await row(element({ startTime: 5, userPaused: true }))

    fireEvent.click(view.getByTitle(REMOVE))

    expect(openDialog()).toMatchObject({
      showDialog: true,
      title: 'Cancel download?'
    })
    expect(api.removeFromDMQueue).not.toHaveBeenCalled()
    expect(api.cancelDownload).not.toHaveBeenCalled()

    const deleteFiles = openDialog().buttons?.find(
      (button) => button.text === 'Delete Files'
    )
    act(() => deleteFiles?.onClick?.())

    expect(api.cancelDownload.mock.calls).toEqual([[true, 'g1', 'gog']])
  })

  it('removes a download that has not started without asking', async () => {
    const view = await row(element())

    fireEvent.click(view.getByTitle(REMOVE))

    expect(api.removeFromDMQueue.mock.calls).toEqual([['g1']])
    expect(openDialog().showDialog).toBe(false)
  })
})
