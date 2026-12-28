/**
 * @jest-environment jsdom
 */
/**
 * A failed row beside a queued or running download of the same game (quick
 * 261229-c3k): the real page, its queue pushed by hand.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import useLibraryState from 'frontend/state/libraryState'
import useDownloadsState from 'frontend/state/downloadsState'
import { resetAllStores } from 'frontend/state/storeKit'
import type {
  DMQueueElement,
  DMStatus,
  DownloadManagerState,
  GameInfo,
  Runner
} from 'common/types'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

type Push = (
  e: unknown,
  elements: DMQueueElement[],
  state: DownloadManagerState
) => void

const getDMQueueInformation = jest.fn()
const removeFromDMQueue = jest.fn()
const cancelDownload = jest.fn()
const install = jest.fn()
const updateGame = jest.fn()
let push: Push

const fakes: Record<string, unknown> = {
  storeGet: (_name: string, _key: string, dflt?: unknown) => dflt,
  getGameInfo: async () => Promise.resolve(null),
  getDMQueueInformation,
  handleDMQueueInformation: (listener: Push) => {
    push = listener
    return () => undefined
  },
  removeFromDMQueue,
  cancelDownload,
  install,
  updateGame
}
// The page subscribes to other pushes too; they answer an unsubscribe.
const api = new Proxy(fakes, {
  get: (target, key: string) => target[key] ?? (() => () => undefined)
})

let DownloadManager: typeof import('../index').default

// The hero's speed chart needs it, and jsdom has none.
class ResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

beforeAll(async () => {
  Object.assign(globalThis, { ResizeObserver })
  // A store of the page subscribes through `window.api` when it is imported.
  Object.assign(window, { api })
  DownloadManager = (await import('../index')).default
})

const game = (runner: Runner, appName: string) =>
  ({
    app_name: appName,
    runner,
    title: `${runner} ${appName}`,
    install: {},
    is_installed: false
  }) as GameInfo

beforeEach(() => {
  useLibraryState.setState({
    gogLibrary: [game('gog', 'g1'), game('gog', 'other')],
    epicLibrary: [game('legendary', 'g1')]
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
  jest.clearAllMocks()
})

const element = (
  runner: Runner,
  appName: string,
  status?: DMStatus
): DMQueueElement => ({
  type: 'install',
  addToQueueTime: 1000,
  startTime: status ? 1000 : 0,
  endTime: status ? 2000 : 0,
  status,
  params: {
    appName,
    runner,
    path: '/games',
    platformToInstall: 'Windows',
    gameInfo: game(runner, appName)
  }
})

/** The page with a failed GOG install of `g1` in its history. */
const page = async (queue: DMQueueElement[]) => {
  getDMQueueInformation.mockResolvedValue({
    elements: queue,
    state: 'running'
  })
  useDownloadsState.setState({ finished: [element('gog', 'g1', 'error')] })
  const view = render(
    <MemoryRouter>
      <DownloadManager />
    </MemoryRouter>
  )
  await act(async () => Promise.resolve())

  const failedRow = () =>
    Array.from(
      view.container.querySelectorAll('.downloadManagerListItem')
    ).find((row) => row.textContent?.includes('(Failed)'))
  const titles = () =>
    Array.from(failedRow()!.querySelectorAll('.icons button')).map((button) =>
      button.getAttribute('title')
    )
  const pressFirst = async () => {
    fireEvent.click(failedRow()!.querySelector('.icons button')!)
    await act(async () => Promise.resolve())
  }

  return { failedRow, titles, pressFirst }
}

const REMOVE = 'Remove from Downloads'

describe('a failed row beside a download of the same game', () => {
  it.each([
    ['the current download', [element('gog', 'g1')]],
    ['waiting', [element('gog', 'other'), element('gog', 'g1')]]
  ])('offers no Retry while it is %s', async (_where, queue) => {
    const view = await page(queue)

    expect(view.titles()).toEqual([REMOVE])

    await view.pressFirst()

    expect(view.failedRow()).toBeUndefined()
    expect(useDownloadsState.getState().finished).toEqual([])
    expect(removeFromDMQueue).not.toHaveBeenCalled()
    expect(cancelDownload).not.toHaveBeenCalled()
    expect(install).not.toHaveBeenCalled()
    expect(updateGame).not.toHaveBeenCalled()
  })

  it('offers Retry again once the queue no longer holds it', async () => {
    const view = await page([element('gog', 'g1')])

    await act(async () => {
      push({}, [], 'idle')
      await Promise.resolve()
    })

    expect(view.titles()).toEqual(['Retry', REMOVE])
  })

  it('keeps Retry while another store downloads the same app name', async () => {
    const view = await page([element('legendary', 'g1')])

    expect(view.titles()).toEqual(['Retry', REMOVE])
  })
})
