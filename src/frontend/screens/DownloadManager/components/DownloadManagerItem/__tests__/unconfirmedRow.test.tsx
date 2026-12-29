/**
 * @jest-environment jsdom
 */
/**
 * What a finished row says when GameLib could not confirm that every file
 * arrived (`unconfirmed`, quick 261228-8i2). The rig is `waitingRow.test.tsx`'s.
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
import type { DMQueueElement, DMStatus, GameInfo } from 'common/types'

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

const getGameInfo = jest.fn()
const removeFromDMQueue = jest.fn()

beforeEach(() => {
  getGameInfo.mockResolvedValue(null)
  Object.assign(window, {
    api: {
      storeNew: () => undefined,
      storeGet: (_name: string, _key: string, dflt?: unknown) => dflt,
      storeSet: () => undefined,
      getGameInfo,
      removeFromDMQueue
    }
  })
  useLibraryState.setState({ gogLibrary: [gameInfo] })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const element = (
  status: DMStatus,
  over: Partial<DMQueueElement> = {}
): DMQueueElement => ({
  type: 'install',
  addToQueueTime: 1000,
  startTime: 1000,
  endTime: 2000,
  status,
  params: {
    appName: 'g1',
    runner: 'gog',
    path: '/games',
    platformToInstall: 'Windows',
    gameInfo
  },
  ...over
})

/**
 * The colour React was given for `node`. jsdom drops a `var()` value from
 * `node.style`, so it is read from the props React keeps on the element.
 */
const styledColor = (node: Element): string | undefined => {
  const key = Object.keys(node).find((k) => k.startsWith('__reactProps$'))
  const props = (node as unknown as Record<string, unknown>)[key ?? '']
  return (props as { style?: { color?: string } } | undefined)?.style?.color
}

/** The title of a row of the finished list, as its text and its colour. */
const finishedRow = async (queued: DMQueueElement) => {
  const view = render(
    <MemoryRouter>
      <DownloadManagerItem
        element={queued}
        current={false}
        handleClearItem={jest.fn()}
      />
    </MemoryRouter>
  )
  // The row asks the library for fresh game info once it has mounted.
  await act(async () => Promise.resolve())
  const title = view.container.querySelector('.downloadManagerTitleList')!
  return { text: title.textContent, color: styledColor(title) }
}

const PLAIN = 'Game One | Windows'
const UNCONFIRMED = `${PLAIN} (Not confirmed, use Verify to check)`
const FAILED_COLOUR = 'var(--cancel-button, var(--danger))'

describe('a finished row GameLib could not confirm', () => {
  it('says so, and is in the warning colour', async () => {
    const row = await finishedRow(element('done', { unconfirmed: true }))

    expect(row).toEqual({ text: UNCONFIRMED, color: 'var(--status-warning)' })
  })

  it('leaves a confirmed finished row with no label, in the success colour', async () => {
    const row = await finishedRow(element('done'))

    expect(row).toEqual({ text: PLAIN, color: 'var(--success)' })
  })

  it.each<[DMStatus, string]>([
    ['error', 'Failed'],
    ['abort', 'Canceled']
  ])(
    'changes nothing on a row with status %s that carries the mark',
    async (status, label) => {
      const row = await finishedRow(element(status, { unconfirmed: true }))

      expect(row).toEqual({
        text: `${PLAIN} (${label})`,
        color: FAILED_COLOUR
      })
    }
  )
})

describe('the button of a canceled row in the finished list', () => {
  it.each<DMStatus>(['abort'])(
    'with status %s clears the row and leaves a new download of the game alone',
    async (status) => {
      const clear = jest.fn()
      const view = render(
        <MemoryRouter>
          <DownloadManagerItem
            element={element(status)}
            current={false}
            handleClearItem={clear}
          />
        </MemoryRouter>
      )
      await act(async () => Promise.resolve())
      fireEvent.click(view.container.querySelector('.installIcon')!)

      expect(clear.mock.calls).toEqual([['g1', 'gog']])
      expect(removeFromDMQueue).not.toHaveBeenCalled()
    }
  )
})
