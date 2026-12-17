import type { DialogModalOptions } from 'frontend/types'
import type { InstallProgress, Runner } from 'common/types'
import { defined } from './defined'

jest.mock('../index', () => ({ getGameInfo: jest.fn() }))

const setItem = jest.fn()
const removeItem = jest.fn()
const cancelDownload = jest.fn()

let handleStopInstallation: (typeof import('../library'))['handleStopInstallation']

beforeAll(() => {
  Object.assign(globalThis, {
    window: {
      localStorage: { setItem, removeItem, getItem: jest.fn() },
      api: { cancelDownload, kill: jest.fn() }
    }
  })
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  handleStopInstallation = require('../library').handleStopInstallation
})

beforeEach(() => jest.clearAllMocks())

const t = ((_key: string, def: string, opts?: { title?: string }) =>
  String(def).replace('{{title}}', opts?.title ?? '')) as never

const progress = { percent: '10%' } as unknown as InstallProgress

function button(o: DialogModalOptions, i: number) {
  return defined(o.buttons?.[i], `button ${i}`)
}

function open(runner: Runner, isUpdate = false) {
  const show = jest.fn<void, [DialogModalOptions]>()
  handleStopInstallation(
    'app1',
    '/games',
    t,
    progress,
    runner,
    show,
    'Cool Game',
    isUpdate
  )
  expect(show).toHaveBeenCalledTimes(1)
  return defined(show.mock.calls[0], 'first show call')[0]
}

describe('handleStopInstallation', () => {
  test('non-steam: three verb buttons in order', () => {
    const o = open('gog')
    expect(o.title).toBe('Cancel download?')
    expect(o.message as string).toContain('Cool Game')
    expect(o.buttons?.map((b) => b.text)).toEqual([
      'Delete Files',
      'Keep Downloading',
      'Stop & Keep Files'
    ])
    expect(o.buttons?.map((b) => b.variant)).toEqual([
      'danger',
      undefined,
      'primary'
    ])
    expect(button(o, 1).onClick).toBeUndefined()
  })

  test('Delete Files cancels with removal and clears progress', () => {
    button(open('gog'), 0).onClick?.()
    expect(cancelDownload).toHaveBeenCalledWith(true, 'app1', 'gog')
    expect(removeItem).toHaveBeenCalledWith('app1')
    expect(setItem).not.toHaveBeenCalled()
  })

  test('Stop & Keep Files saves progress and cancels without removal', () => {
    button(open('gog'), 2).onClick?.()
    expect(setItem).toHaveBeenCalledWith(
      'app1',
      JSON.stringify({ ...progress, folder: '/games' })
    )
    expect(cancelDownload).toHaveBeenCalledWith(false, 'app1', 'gog')
    expect(removeItem).not.toHaveBeenCalled()
  })

  test('an update offers no Delete Files', () => {
    const o = open('gog', true)
    expect(o.title).toBe('Cancel update?')
    expect(o.message as string).not.toContain('delete')
    expect(o.buttons?.map((b) => b.text)).toEqual([
      'Keep Downloading',
      'Stop Download'
    ])
    expect(button(o, 0).onClick).toBeUndefined()
    button(o, 1).onClick?.()
    expect(cancelDownload).toHaveBeenCalledTimes(1)
    expect(cancelDownload).toHaveBeenCalledWith(false, 'app1', 'gog')
  })

  test('steam: same three verb buttons as other runners', () => {
    const o = open('steam')
    expect(o.buttons?.map((b) => b.text)).toEqual([
      'Delete Files',
      'Keep Downloading',
      'Stop & Keep Files'
    ])
    expect(o.buttons?.map((b) => b.variant)).toEqual([
      'danger',
      undefined,
      'primary'
    ])
    expect(o.message as string).toContain('delete them')
    button(o, 0).onClick?.()
    expect(cancelDownload).toHaveBeenCalledWith(true, 'app1', 'steam')
    expect(removeItem).toHaveBeenCalledWith('app1')
  })
})
