/**
 * The ack-less GOG frames Rust sends the sidecar (Phase 92.1-06, D-12, D-22): `gogInstallAwaitingUser` becomes the
 * `installAwaitingUser-<app>` bus event the install stall watchdog pauses on. `gogSignInChanged` has no listener since 92.3-14: the
 * shell's sign-in owner consumes it.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import * as logger from 'backend/logger'
import * as recovery from 'backend/macArch/recovery'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  registerGogInstallAwaitingUserListener,
  registerGogMacArchVerdictListener,
  registerGogRedistQueuedListener
} from '../oneWayFrames'

const GOG_INSTALL_AWAITING_USER_FRAME_DROPPED =
  'gogInstallAwaitingUser: dropped a frame that failed its schema'
const GOG_REDIST_QUEUED_FRAME_DROPPED =
  'gogRedistQueued: dropped a frame that failed its schema'
const GOG_REDIST_QUEUE_FAILED =
  'gogRedistQueued: the download queue refused the redistributables update'
const GOG_MAC_ARCH_VERDICT_FRAME_DROPPED =
  'gogMacArchVerdict: dropped a frame that failed its schema'

type Listener = (event: unknown, ...args: unknown[]) => void

let logWarning: jest.SpyInstance

beforeEach(() => {
  logWarning = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('gogInstallAwaitingUser listener', () => {
  const CHANNEL = 'gogInstallAwaitingUser'

  function install() {
    const listeners = new Map<string, Listener>()
    const emit = jest.fn()
    registerGogInstallAwaitingUserListener(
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

  test('a frame for app A emits installAwaitingUser-A with the flag, true then false', () => {
    const { emit, frame } = install()
    frame({ appName: '1207658930', awaiting: true })
    frame({ appName: '1207658930', awaiting: false })
    expect(emit).toHaveBeenCalledTimes(2)
    expect(emit).toHaveBeenNthCalledWith(
      1,
      'installAwaitingUser-1207658930',
      true
    )
    expect(emit).toHaveBeenNthCalledWith(
      2,
      'installAwaitingUser-1207658930',
      false
    )
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    ['no flag', [{ appName: 'A' }]],
    ['a non-boolean flag', [{ appName: 'A', awaiting: 'yes' }]],
    ['an empty app name', [{ appName: '', awaiting: true }]],
    ['an extra key', [{ appName: 'A', awaiting: true, extra: 1 }]],
    ['a second argument', [{ appName: 'A', awaiting: true }, 1]]
  ])('a malformed frame is dropped with one fixed line: %s', (_n, args) => {
    const { emit, frame } = install()
    frame(...args)
    expect(emit).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(
      GOG_INSTALL_AWAITING_USER_FRAME_DROPPED
    )
  })
})

describe('gogSignInChanged', () => {
  test('has no TypeScript listener: the shell consumes the frame (92.3-14)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(
      /gogSignInChanged|registerGogSignInChangedListener/
    )
    expect(source).not.toMatch(
      /applySignInVerdict|noteSignInSucceeded|noteSignedOut/
    )
  })
})

/** A good redistributables element, as Rust's `redist::queue_element` builds it. */
const redistElement = () => ({
  type: 'update',
  params: {
    appName: 'gog-redist',
    runner: 'gog',
    path: '/tools/redist/gog',
    platformToInstall: 'windows',
    gameInfo: {
      app_name: 'gog-redist',
      title: 'Galaxy Common Redistributables'
    },
    size: '?? MB'
  },
  addToQueueTime: 1765620000000,
  startTime: 0,
  endTime: 0
})

/** Lets what a frame started (a promise chain) run. */
const settle = () => new Promise((resolve) => setImmediate(resolve))

describe('gogRedistQueued listener', () => {
  const CHANNEL = 'gogRedistQueued'

  function install(
    queued: string[] = [],
    enqueue = jest.fn(),
    info = () =>
      Promise.resolve({
        elements: queued.map((appName) => ({ params: { appName } }))
      })
  ) {
    enqueue.mockResolvedValue(undefined)
    const listeners = new Map<string, Listener>()
    registerGogRedistQueuedListener(
      {
        on: (channel, listener) => {
          listeners.set(channel, listener)
        }
      },
      () =>
        ({
          getQueueClient: () => ({ info, enqueue })
        }) as never
    )
    const frame = (...args: unknown[]): void => {
      listeners.get(CHANNEL)?.({}, ...args)
    }
    return { listeners, enqueue, frame }
  }

  test('registers exactly one listener, on its channel', () => {
    expect([...install().listeners.keys()]).toEqual([CHANNEL])
  })

  test('the element is added to the download queue once', async () => {
    const { enqueue, frame } = install()
    frame(redistElement())
    await settle()
    expect(enqueue).toHaveBeenCalledTimes(1)
    expect(enqueue).toHaveBeenCalledWith(redistElement())
    expect(logWarning).not.toHaveBeenCalled()
  })

  test('an element with the same app name already queued is not added again (the TS rule)', async () => {
    const { enqueue, frame } = install(['1207658930', 'gog-redist'])
    frame(redistElement())
    await settle()
    expect(enqueue).not.toHaveBeenCalled()
  })

  test('another game queued does not stop the redistributables being added', async () => {
    const { enqueue, frame } = install(['1207658930'])
    frame(redistElement())
    await settle()
    expect(enqueue).toHaveBeenCalledTimes(1)
  })

  test('a queue that refuses the element leaves one fixed line holding nothing from the error', async () => {
    const enqueue = jest.fn()
    const { frame } = install([], enqueue)
    enqueue.mockRejectedValue(new Error('SECRET-queue-failure'))
    frame(redistElement())
    await settle()
    expect(enqueue).toHaveBeenCalledTimes(1)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(GOG_REDIST_QUEUE_FAILED)
  })

  test('a queue that cannot be read adds nothing and leaves the same fixed line', async () => {
    const { enqueue, frame } = install([], jest.fn(), () =>
      Promise.reject(new Error('SECRET-queue-read'))
    )
    frame(redistElement())
    await settle()
    expect(enqueue).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(GOG_REDIST_QUEUE_FAILED)
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    [
      'another app name',
      [
        {
          ...redistElement(),
          params: { ...redistElement().params, appName: 'A' }
        }
      ]
    ],
    ['an extra key', [{ ...redistElement(), extra: 1 }]],
    ['a second argument', [redistElement(), 1]]
  ])(
    'a malformed frame is dropped with one fixed line: %s',
    async (_n, args) => {
      const { enqueue, frame } = install()
      frame(...args)
      await settle()
      expect(enqueue).not.toHaveBeenCalled()
      expect(logWarning).toHaveBeenCalledTimes(1)
      expect(logWarning.mock.calls[0]?.[0]).toBe(
        GOG_REDIST_QUEUED_FRAME_DROPPED
      )
    }
  )
})

describe('gogMacArchVerdict listener', () => {
  const CHANNEL = 'gogMacArchVerdict'
  let offer: jest.SpyInstance

  beforeEach(() => {
    offer = jest
      .spyOn(recovery, 'offerWindowsReinstall')
      .mockResolvedValue(undefined)
  })

  function install(manager: () => ReturnType<typeof createTestManagerDeps>) {
    const listeners = new Map<string, Listener>()
    registerGogMacArchVerdictListener(
      {
        on: (channel, listener) => {
          listeners.set(channel, listener)
        }
      },
      manager
    )
    return {
      listeners,
      frame: (...args: unknown[]): void => {
        listeners.get(CHANNEL)?.({}, ...args)
      }
    }
  }

  test('registers exactly one listener, on its channel', () => {
    expect([
      ...install(() => createTestManagerDeps()).listeners.keys()
    ]).toEqual([CHANNEL])
  })

  test('a frame for app A queues one Windows reinstall offer, for the gog runner', async () => {
    const deps = createTestManagerDeps()
    const { frame } = install(() => deps)
    frame({ appName: '1207658930' })
    await settle()
    expect(offer).toHaveBeenCalledTimes(1)
    expect(offer.mock.calls[0]?.[0]).toBe(deps)
    expect(offer.mock.calls[0]?.[1]).toBe('gog')
    expect(offer.mock.calls[0]?.[2]).toBe('1207658930')
    expect(logWarning).not.toHaveBeenCalled()
  })

  test('the offers run on the shared prompt chain, so two frames never stack their dialogs', async () => {
    const deps = createTestManagerDeps()
    const order: string[] = []
    let release: () => void = () => {}
    offer.mockImplementation(async (_deps, _runner, appName: string) => {
      order.push(`start ${appName}`)
      if (appName === 'A')
        await new Promise<void>((resolve) => {
          release = resolve
        })
      order.push(`end ${appName}`)
    })
    const { frame } = install(() => deps)
    frame({ appName: 'A' })
    frame({ appName: 'B' })
    await settle()
    expect(order).toEqual(['start A'])
    release()
    await settle()
    expect(order).toEqual(['start A', 'end A', 'start B', 'end B'])
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    ['an empty app name', [{ appName: '' }]],
    ['a verdict key', [{ appName: 'A', verdict: '32' }]],
    ['a second argument', [{ appName: 'A' }, 1]]
  ])(
    'a malformed frame is dropped with one fixed line: %s',
    async (_n, args) => {
      const { frame } = install(() => createTestManagerDeps())
      frame(...args)
      await settle()
      expect(offer).not.toHaveBeenCalled()
      expect(logWarning).toHaveBeenCalledTimes(1)
      expect(logWarning.mock.calls[0]?.[0]).toBe(
        GOG_MAC_ARCH_VERDICT_FRAME_DROPPED
      )
    }
  )
})

describe('the listeners', () => {
  test('create no timer, handle or promise and write no store (the sidecar exit contract; Rust is the one writer)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
    expect(source).not.toMatch(/gogInstalledGamesStore|gogLibraryStore/)
  })
})
