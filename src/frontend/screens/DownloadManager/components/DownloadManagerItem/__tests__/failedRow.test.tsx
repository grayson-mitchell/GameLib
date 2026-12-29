/**
 * @jest-environment jsdom
 */
/**
 * A failed download in the finished list, for every store: its label, its Retry
 * and its Remove (quick 261229-c3k). The rig is `unconfirmedRow.test.tsx`'s.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import DownloadManagerItem from '../index'
import useLibraryState from 'frontend/state/libraryState'
import { resetAllStores } from 'frontend/state/storeKit'
import type {
  DMQueueElement,
  DMStatus,
  GameInfo,
  InstallParams
} from 'common/types'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

const LIBRARY = {
  gog: 'gogLibrary',
  legendary: 'epicLibrary',
  nile: 'amazonLibrary',
  steam: 'steamLibrary'
} as const

type Store = keyof typeof LIBRARY

const STORES: Store[] = ['gog', 'legendary', 'nile', 'steam']

const getGameInfo = jest.fn()
const install = jest.fn()
const updateGame = jest.fn()
const removeFromDMQueue = jest.fn()
const logError = jest.fn()

beforeEach(() => {
  getGameInfo.mockResolvedValue(null)
  install.mockResolvedValue(undefined)
  updateGame.mockResolvedValue(undefined)
  Object.assign(window, {
    api: {
      storeNew: () => undefined,
      storeGet: (_name: string, _key: string, dflt?: unknown) => dflt,
      storeSet: () => undefined,
      getGameInfo,
      install,
      updateGame,
      removeFromDMQueue,
      logError
    }
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
  jest.clearAllMocks()
})

const game = (
  runner: Store,
  appName = 'g1',
  over: Partial<GameInfo> = {}
): GameInfo =>
  ({
    app_name: appName,
    runner,
    title: 'Game One',
    install: {},
    is_installed: false,
    ...over
  }) as GameInfo

const putInLibrary = (info: GameInfo) =>
  useLibraryState.setState({ [LIBRARY[info.runner as Store]]: [info] })

const element = (
  runner: Store,
  status: DMStatus | undefined,
  over: Partial<InstallParams> = {},
  type: DMQueueElement['type'] = 'install'
): DMQueueElement => ({
  type,
  addToQueueTime: 1000,
  startTime: 1000,
  endTime: 2000,
  status,
  params: {
    appName: 'g1',
    runner,
    path: '/games',
    platformToInstall: 'Windows',
    gameInfo: game(runner),
    ...over
  }
})

/** A row of the finished list, its game in the store's library. */
const finishedRow = async (queued: DMQueueElement, info?: GameInfo) => {
  const { appName, runner } = queued.params
  const installed = queued.type === 'update'
  putInLibrary(
    info ?? game(runner as Store, appName, { is_installed: installed })
  )
  const clear = jest.fn()
  const view = render(
    <MemoryRouter>
      <DownloadManagerItem
        element={queued}
        current={false}
        handleClearItem={clear}
      />
    </MemoryRouter>
  )
  // The row asks the library for fresh game info once it has mounted.
  await act(async () => Promise.resolve())

  const titles = () =>
    Array.from(view.container.querySelectorAll('.icons button')).map((button) =>
      button.getAttribute('title')
    )
  const press = async (title: string) => {
    fireEvent.click(
      view.container.querySelector(`.icons button[title="${title}"]`)!
    )
    await act(async () => Promise.resolve())
  }
  const text = () =>
    view.container.querySelector('.downloadManagerTitleList')!.textContent

  return { clear, titles, press, text }
}

const REMOVE = 'Remove from Downloads'

describe.each(STORES)('a failed %s row', (runner) => {
  it('says (Failed), and offers Retry and Remove', async () => {
    const row = await finishedRow(element(runner, 'error'))

    expect(row.text()).toBe('Game One | Windows (Failed)')
    expect(row.titles()).toEqual(['Retry', REMOVE])
  })

  it('retries a failed install with every stored choice', async () => {
    const params: InstallParams = {
      appName: 'g1',
      runner,
      gameInfo: game(runner),
      path: "/games/Bob's",
      platformToInstall: 'Windows',
      installLanguage: 'de-DE',
      installDlcs: ['dlc1', 'dlc2'],
      build: '12345',
      branch: 'beta',
      sdlList: ['', 'hd'],
      size: '12 GB'
    }
    const row = await finishedRow(element(runner, 'error', params))

    await row.press('Retry')

    expect(install.mock.calls).toEqual([[params]])
    expect(updateGame).not.toHaveBeenCalled()
    expect(removeFromDMQueue).not.toHaveBeenCalled()
    expect(row.clear).not.toHaveBeenCalled()
  })

  it('retries a failed update as an update', async () => {
    const choices = {
      installLanguage: 'de-DE',
      installDlcs: ['dlc1'],
      build: '12345',
      branch: 'beta'
    }
    const queued = element(runner, 'error', choices, 'update')
    const row = await finishedRow(queued)

    await row.press('Retry')

    expect(updateGame.mock.calls).toEqual([[queued.params]])
    expect(install).not.toHaveBeenCalled()
    expect(removeFromDMQueue).not.toHaveBeenCalled()
  })

  it('retries a failed automatic update as the user’s own', async () => {
    const queued = element(runner, 'error', { unattended: true }, 'update')
    const attended = element(runner, 'error', {}, 'update').params
    const row = await finishedRow(queued)

    await row.press('Retry')

    expect(updateGame.mock.calls).toStrictEqual([[attended]])
    expect(queued.params.unattended).toBe(true)
  })

  it('clears the row with Remove, and calls nothing', async () => {
    const row = await finishedRow(element(runner, 'error'))

    await row.press(REMOVE)

    expect(row.clear.mock.calls).toEqual([['g1', runner]])
    expect(install).not.toHaveBeenCalled()
    expect(updateGame).not.toHaveBeenCalled()
    expect(removeFromDMQueue).not.toHaveBeenCalled()
  })

  it('leaves a canceled row with one button, which only clears it', async () => {
    const row = await finishedRow(element(runner, 'abort'))

    expect(row.text()).toBe('Game One | Windows (Canceled)')
    expect(row.titles()).toEqual([REMOVE])

    await row.press(REMOVE)

    expect(row.clear.mock.calls).toEqual([['g1', runner]])
    expect(install).not.toHaveBeenCalled()
    expect(removeFromDMQueue).not.toHaveBeenCalled()
  })
})

describe('the other rows of the finished list', () => {
  it('retries the redistributables with their dependencies', async () => {
    const info = game('gog', 'gog-redist', { is_installed: true })
    const queued = element(
      'gog',
      'error',
      { appName: 'gog-redist', gameInfo: info, dependencies: ['MSVC2019'] },
      'update'
    )
    const row = await finishedRow(queued, info)

    await row.press('Retry')

    expect(updateGame.mock.calls).toEqual([[queued.params]])
    expect(queued.params.dependencies).toEqual(['MSVC2019'])
  })

  it('keeps the row and writes one line when the call is refused', async () => {
    install.mockRejectedValue(new Error("install:bad-args '/games'"))
    const row = await finishedRow(element('gog', 'error'))

    await row.press('Retry')

    expect(row.titles()).toEqual(['Retry', REMOVE])
    expect(row.clear).not.toHaveBeenCalled()
    expect(logError).toHaveBeenCalledTimes(1)
    const line = String(logError.mock.calls[0])
    expect(line).toContain('g1')
    expect(line).not.toContain('/games')
  })

  it.each(['gog', 'legendary', 'nile'] as const)(
    'offers no Retry of a failed %s install of a game that is installed by now',
    async (runner) => {
      const row = await finishedRow(
        element(runner, 'error'),
        game(runner, 'g1', { is_installed: true })
      )

      expect(row.text()).toBe('Game One | Windows (Failed)')
      expect(row.titles()).toEqual([REMOVE])

      await row.press(REMOVE)

      expect(row.clear.mock.calls).toEqual([['g1', runner]])
      expect(install).not.toHaveBeenCalled()
      expect(removeFromDMQueue).not.toHaveBeenCalled()
    }
  )

  it('shows a row whose stored game info is empty, with Remove only', async () => {
    const info = game('gog', 'gog-redist', { is_installed: true })
    const queued = element(
      'gog',
      'error',
      { appName: 'gog-redist', gameInfo: {} as GameInfo },
      'update'
    )
    const row = await finishedRow(queued, info)

    expect(row.titles()).toEqual([REMOVE])
  })

  it('only clears a row that has no status', async () => {
    const row = await finishedRow(element('gog', undefined))

    await row.press(REMOVE)

    expect(row.clear.mock.calls).toEqual([['g1', 'gog']])
    expect(removeFromDMQueue).not.toHaveBeenCalled()
  })
})
