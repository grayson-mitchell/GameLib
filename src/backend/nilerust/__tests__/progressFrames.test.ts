/**
 * The ack-less `nileProgress` frame (Phase 92.3-07, D-12): the Rust Amazon install or update sends each parsed progress
 * block to the sidecar as it sends `progressUpdate` to the renderer, and the listener turns it into the backend bus
 * `progressUpdate-<appName>` event the install stall watchdog and the download manager re-arm on, until Phase 93. The payload is the
 * `GameStatus` the TypeScript nile install passed `sendProgressUpdate`.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import * as logger from 'backend/logger'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { registerNileProgressListener } from '../progressFrames'

const NILE_PROGRESS_FRAME_DROPPED =
  'nileProgress: dropped a frame that failed its schema'

type Listener = (event: unknown, ...args: unknown[]) => void

function install() {
  const listeners = new Map<string, Listener>()
  const emit = jest.fn()
  registerNileProgressListener(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    { emit } as never
  )
  const frame = (...args: unknown[]): void => {
    listeners.get('nileProgress')?.({}, ...args)
  }
  return { listeners, emit, frame }
}

const payload = (over: Record<string, unknown> = {}) => ({
  appName: 'amzn1.adg.product.x',
  runner: 'nile',
  status: 'installing',
  progress: {
    bytes: '12.5MB',
    eta: '00:01:02',
    percent: 12.34,
    diskSpeed: 5.5,
    downSpeed: 10
  },
  ...over
})

let logWarning: jest.SpyInstance

beforeEach(() => {
  logWarning = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('nileProgress listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install()
    expect([...listeners.keys()]).toEqual(['nileProgress'])
  })

  test('a frame for app A emits progressUpdate-A once, with the renderers payload unchanged', () => {
    const { emit, frame } = install()
    frame(payload())
    expect(emit).toHaveBeenCalledTimes(1)
    expect(emit).toHaveBeenCalledWith(
      'progressUpdate-amzn1.adg.product.x',
      payload()
    )
  })

  test('a status of updating is carried', () => {
    const { emit, frame } = install()
    frame(payload({ status: 'updating', appName: 'B' }))
    expect(emit).toHaveBeenCalledWith(
      'progressUpdate-B',
      expect.objectContaining({ appName: 'B', status: 'updating' })
    )
  })

  test('a number the parser could not read (null) leaves the payload as an absent field', () => {
    const { emit, frame } = install()
    frame(
      payload({
        progress: {
          bytes: '1MB',
          eta: '00:00:01',
          percent: null,
          diskSpeed: null,
          downSpeed: 4
        }
      })
    )
    expect(emit).toHaveBeenCalledWith(
      'progressUpdate-amzn1.adg.product.x',
      payload({
        progress: { bytes: '1MB', eta: '00:00:01', downSpeed: 4 }
      })
    )
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    ['another runner', [payload({ runner: 'gog' })]],
    ['an unknown status', [payload({ status: 'playing' })]],
    [
      'a repair status (nile repairs run through the router)',
      [payload({ status: 'repairing' })]
    ],
    ['an empty app name', [payload({ appName: '' })]],
    ['an extra key', [payload({ extra: 1 })]],
    ['a second argument', [payload(), 1]]
  ])('a malformed frame is dropped with one fixed line: %s', (_n, args) => {
    const { emit, frame } = install()
    frame(...args)
    expect(emit).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(NILE_PROGRESS_FRAME_DROPPED)
  })

  test('the listener creates no timer, handle or promise (the sidecar exit contract)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'progressFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
  })
})
