/**
 * @jest-environment jsdom
 */
/**
 * The Downloads page's "Managed by Steam" section (quick 261231-gjo): the real
 * page, its statuses pushed through the real store.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import useLibraryState from 'frontend/state/libraryState'
import { resetAllStores } from 'frontend/state/storeKit'
import type { GameInfo, GameStatus } from 'common/types'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

const kill = jest.fn()

const fakes: Record<string, unknown> = {
  storeGet: (_name: string, _key: string, dflt?: unknown) => dflt,
  getGameInfo: async () => Promise.resolve(null),
  getDMQueueInformation: async () =>
    Promise.resolve({ elements: [], state: 'idle' }),
  requestGameProgress: async () => Promise.resolve(null),
  kill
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

const steamGame = {
  app_name: '552620',
  runner: 'steam',
  title: 'Far Game',
  install: {},
  is_installed: true
} as GameInfo

beforeEach(() => {
  useLibraryState.setState({ steamLibrary: [steamGame] })
})

afterEach(() => {
  cleanup()
  resetAllStores()
  jest.clearAllMocks()
})

const page = async () => {
  const view = render(
    <MemoryRouter>
      <DownloadManager />
    </MemoryRouter>
  )
  await act(async () => Promise.resolve())

  const section = () =>
    view.container.querySelector('.steamManagedItem')?.closest('section')
  const status = async (next: GameStatus) => {
    await act(async () => {
      useLibraryState.getState().handleGameStatus(next)
      await Promise.resolve()
    })
  }
  const cancel = () =>
    Array.from(section()!.querySelectorAll('button')).find((button) =>
      button.textContent?.includes('Cancel')
    )

  return { section, status, cancel }
}

describe('an update handed to the Steam client', () => {
  it('is listed with its title and a Cancel until its status goes', async () => {
    const view = await page()
    expect(view.section()).toBeUndefined()

    await view.status({
      appName: '552620',
      runner: 'steam',
      status: 'updating',
      managedBySteam: true
    })

    expect(view.section()!.textContent).toContain('Managed by Steam')
    expect(view.section()!.textContent).toContain('Far Game')
    expect(
      view.section()!.querySelector('.dmSection__count')!.textContent
    ).toBe('(1)')
    expect(view.cancel()!.disabled).toBe(false)
    fireEvent.click(view.cancel()!)
    expect(kill).toHaveBeenCalledWith('552620', 'steam')

    await view.status({ appName: '552620', runner: 'steam', status: 'done' })

    expect(view.section()).toBeUndefined()
  })
})
