/**
 * The ack-less Amazon frames Rust sends the sidecar (Phase 92.3-07, D-12, D-14). `nileLibraryChanged` is applied to the read-only
 * mirror. There is no `nileSignInChanged` listener (Decision B): the shell's sign-in owner consumes that frame.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import * as logger from 'backend/logger'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  registerNileInstallAwaitingUserListener,
  registerNileLibraryChangedListener
} from '../oneWayFrames'

const NILE_LIBRARY_FRAME_DROPPED =
  'nileLibraryChanged: dropped a frame that failed its schema'
const NILE_INSTALL_AWAITING_USER_FRAME_DROPPED =
  'nileInstallAwaitingUser: dropped a frame that failed its schema'
const NILE_LIBRARY_FRAME_STALE =
  'nileLibraryChanged: dropped a frame that is not newer than the mirror'

type Listener = (event: unknown, ...args: unknown[]) => void

let logWarning: jest.SpyInstance
let logInfo: jest.SpyInstance

beforeEach(() => {
  logWarning = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
  logInfo = jest.spyOn(logger, 'logInfo').mockImplementation(() => {})
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('nileLibraryChanged listener', () => {
  const CHANNEL = 'nileLibraryChanged'

  function install(result: 'applied' | 'stale' = 'applied') {
    const listeners = new Map<string, Listener>()
    const applyFrame = jest.fn().mockReturnValue(result)
    registerNileLibraryChangedListener(
      {
        on: (channel, listener) => {
          listeners.set(channel, listener)
        }
      },
      () => ({ applyFrame })
    )
    const frame = (...args: unknown[]): void => {
      listeners.get(CHANNEL)?.({}, ...args)
    }
    return { listeners, applyFrame, frame }
  }

  const valid = (over: Record<string, unknown> = {}) => ({
    rev: 1,
    kind: 'entries',
    entries: [],
    installed: [],
    removed: [],
    ...over
  })

  test('registers exactly one listener, on its channel', () => {
    expect([...install().listeners.keys()]).toEqual([CHANNEL])
  })

  test('a valid frame is handed to the mirror once, unchanged', () => {
    const { applyFrame, frame } = install()
    frame(valid({ removed: ['A'], kind: 'removed' }))
    expect(applyFrame).toHaveBeenCalledTimes(1)
    expect(applyFrame).toHaveBeenCalledWith(
      valid({ removed: ['A'], kind: 'removed' })
    )
    expect(logWarning).not.toHaveBeenCalled()
    expect(logInfo).not.toHaveBeenCalled()
  })

  test('a stale answer leaves one fixed info line', () => {
    const { frame } = install('stale')
    frame(valid())
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(logInfo.mock.calls[0]?.[0]).toBe(NILE_LIBRARY_FRAME_STALE)
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    ['an extra key', [valid({ extra: 1 })]],
    ['an unknown kind', [valid({ kind: 'delta' })]],
    ['a negative rev', [valid({ rev: -1 })]],
    ['a full frame that removes', [valid({ kind: 'full', removed: ['A'] })]],
    ['a second argument', [valid(), 1]]
  ])('a malformed frame is dropped with one fixed line: %s', (_n, args) => {
    const { applyFrame, frame } = install()
    frame(...args)
    expect(applyFrame).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(NILE_LIBRARY_FRAME_DROPPED)
  })

  test('a dropped frame leaves nothing from the frame in the log', () => {
    const { frame } = install()
    frame({ nonsense: 'sk-very-secret-value' })
    expect(JSON.stringify(logWarning.mock.calls)).not.toContain('sk-very')
  })

  test('the listener file creates no timer, handle or promise, imports no store and has no sign-in listener (Decision B)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
    expect(source).not.toMatch(/from '[^']*(stores|TypeCheckedStoreBackend)'/)
    expect(source).not.toMatch(/nileSignInChanged|applySignInVerdict/)
  })
})

describe('nileInstallAwaitingUser listener', () => {
  const CHANNEL = 'nileInstallAwaitingUser'

  function install() {
    const listeners = new Map<string, Listener>()
    const emit = jest.fn()
    registerNileInstallAwaitingUserListener(
      {
        on: (channel, listener) => {
          listeners.set(channel, listener)
        }
      },
      { emit } as never
    )
    const frame = (...args: unknown[]): void => {
      listeners.get(CHANNEL)?.({}, ...args)
    }
    return { listeners, emit, frame }
  }

  test('registers exactly one listener, on its channel', () => {
    expect([...install().listeners.keys()]).toEqual([CHANNEL])
  })

  test('a frame for app A emits installAwaitingUser-A with the flag, true then false, the event the GOG frame emits', () => {
    const { emit, frame } = install()
    frame({ appName: 'amzn1.adg.product.x', awaiting: true })
    frame({ appName: 'amzn1.adg.product.x', awaiting: false })
    expect(emit).toHaveBeenCalledTimes(2)
    expect(emit).toHaveBeenNthCalledWith(
      1,
      'installAwaitingUser-amzn1.adg.product.x',
      true
    )
    expect(emit).toHaveBeenNthCalledWith(
      2,
      'installAwaitingUser-amzn1.adg.product.x',
      false
    )
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    ['an empty app name', [{ appName: '', awaiting: true }]],
    ['a missing flag', [{ appName: 'A' }]],
    ['a non-boolean flag', [{ appName: 'A', awaiting: 'yes' }]],
    ['an extra key', [{ appName: 'A', awaiting: true, extra: 1 }]],
    ['a second argument', [{ appName: 'A', awaiting: true }, 1]]
  ])('a malformed frame is dropped with one fixed line: %s', (_n, args) => {
    const { emit, frame } = install()
    frame(...args)
    expect(emit).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(
      NILE_INSTALL_AWAITING_USER_FRAME_DROPPED
    )
  })
})
