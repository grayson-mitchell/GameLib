/**
 * The sidecar's Amazon library mirror (Phase 92.3-07, D-14): a frame Rust sends reaches it through the registered listener, validated
 * by the real schema; the boot pull hydrates it within a bound.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { nileGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import * as logger from 'backend/logger'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createNileRuntime } from '../../nileRuntime'
import {
  NileLibraryMirror,
  hydrateNileLibraryMirror
} from '../NileLibraryMirror'
import { registerNileLibraryChangedListener } from '../oneWayFrames'

const NILE_LIBRARY_PULL_BOUND_MS = 5000
const NILE_LIBRARY_FRAME_DROPPED =
  'nileLibraryChanged: dropped a frame that failed its schema'
const NILE_LIBRARY_FRAME_STALE =
  'nileLibraryChanged: dropped a frame that is not newer than the mirror'

let logInfoSpy: jest.SpyInstance
let logWarningSpy: jest.SpyInstance

beforeEach(() => {
  logInfoSpy = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  logWarningSpy = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
})

afterEach(() => {
  jest.useRealTimers()
  jest.restoreAllMocks()
})

type Listener = (event: unknown, ...args: unknown[]) => void

/** An `ipc` that keeps what was registered. */
function recordingIpc() {
  const listeners = new Map<string, Listener>()
  return {
    listeners,
    ipc: {
      on: (channel: string, listener: Listener) => {
        listeners.set(channel, listener)
      }
    } as unknown as Parameters<typeof registerNileLibraryChangedListener>[0]
  }
}

const game = (appName: string, title = `Game ${appName}`) =>
  nileGameInfoFixture({ app_name: appName, title })

type Frame = Parameters<NileLibraryMirror['applyFrame']>[0]

/** The wire form `NileMirrorFrame::to_value` writes. */
const frame = (over: Partial<Frame> = {}): Frame => ({
  rev: 1,
  kind: 'entries',
  entries: [],
  installed: [],
  removed: [],
  ...over
})

const names = (mirror: NileLibraryMirror) =>
  mirror.games().map((g) => g.app_name)

describe('NileLibraryMirror (tracer)', () => {
  test('a full frame dispatched on the nileLibraryChanged channel lands in the runtime mirror and reads back by app name', () => {
    const runtime = createNileRuntime()
    const { ipc, listeners } = recordingIpc()
    registerNileLibraryChangedListener(ipc, () => runtime.mirror)
    expect([...listeners.keys()]).toEqual(['nileLibraryChanged'])

    listeners.get('nileLibraryChanged')?.(undefined, {
      rev: 1,
      kind: 'full',
      entries: [game('A')],
      installed: [
        { appName: 'A', info: { id: 'A', version: '1', path: '/g' } }
      ],
      removed: []
    })

    expect(runtime.mirror.game('A')?.title).toBe('Game A')
    expect(runtime.mirror.installed('A')).toEqual({
      id: 'A',
      version: '1',
      path: '/g'
    })
    expect(runtime.mirror.installedList()).toEqual([
      { appName: 'A', info: { id: 'A', version: '1', path: '/g' } }
    ])
    expect(runtime.mirror.rev()).toBe(1)
  })

  test('app names are kept as strings (Amazon product ids)', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(
      frame({ kind: 'full', entries: [game('amzn1.adg.product.x')] })
    )
    expect(typeof mirror.games()[0]?.app_name).toBe('string')
    expect(mirror.game('amzn1.adg.product.x')).toBeDefined()
  })

  test('a frame that fails its schema is dropped with one fixed line holding nothing from the frame', () => {
    const mirror = new NileLibraryMirror()
    const { ipc, listeners } = recordingIpc()
    registerNileLibraryChangedListener(ipc, () => mirror)
    const listener = listeners.get('nileLibraryChanged')
    const secret = 'sk-very-secret-value'
    expect(() => listener?.(undefined, { nonsense: secret })).not.toThrow()
    expect(() => listener?.(undefined)).not.toThrow()
    // An unknown member is refused, a full frame that removes is refused, a removed frame that carries entries is refused.
    listener?.(undefined, { ...frame(), extra: secret })
    listener?.(undefined, frame({ kind: 'full', removed: ['A'] }))
    listener?.(undefined, frame({ kind: 'removed', entries: [game('A')] }))
    expect(mirror.games()).toEqual([])
    expect(mirror.rev()).toBe(-1)
    expect(logWarningSpy).toHaveBeenCalledTimes(5)
    for (const call of logWarningSpy.mock.calls) {
      expect(call[0]).toBe(NILE_LIBRARY_FRAME_DROPPED)
    }
  })

  test('a frame whose rev is not newer is dropped as stale with one fixed line', () => {
    const mirror = new NileLibraryMirror()
    const { ipc, listeners } = recordingIpc()
    registerNileLibraryChangedListener(ipc, () => mirror)
    const listener = listeners.get('nileLibraryChanged')
    listener?.(undefined, frame({ rev: 4, entries: [game('A', 'new')] }))
    listener?.(undefined, frame({ rev: 4, entries: [game('A', 'same rev')] }))
    listener?.(undefined, frame({ rev: 3, entries: [game('A', 'old')] }))
    expect(mirror.game('A')?.title).toBe('new')
    expect(mirror.rev()).toBe(4)
    expect(logInfoSpy).toHaveBeenCalledTimes(2)
    for (const call of logInfoSpy.mock.calls) {
      expect(call[0]).toBe(NILE_LIBRARY_FRAME_STALE)
    }
  })

  test('the mirror has no writer other than its frame and snapshot entry points and imports no store (Rust is the one writer)', () => {
    const src = stripSourceComments(
      readFileSync(join(__dirname, '..', 'NileLibraryMirror.ts'), 'utf8')
    )
    const listenerSrc = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    for (const text of [src, listenerSrc]) {
      expect(text).not.toMatch(/from '[^']*(stores|TypeCheckedStoreBackend)'/)
      expect(text).not.toMatch(/nileConfigStore|nile_library|nileLibraryStore/)
    }
    const methods = Object.getOwnPropertyNames(NileLibraryMirror.prototype)
    for (const writer of ['set', 'delete', 'clear', 'put', 'remove', 'write']) {
      expect(methods).not.toContain(writer)
    }
  })
})

describe('NileLibraryMirror frames', () => {
  test('a full frame replaces entries and installed, in Rust order', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(
      frame({
        rev: 1,
        entries: [game('A'), game('B')],
        installed: [{ appName: 'A', info: { id: 'A' } }]
      })
    )
    expect(
      mirror.applyFrame(
        frame({
          rev: 2,
          kind: 'full',
          entries: [game('C'), game('A')],
          installed: [{ appName: 'C', info: { id: 'C' } }]
        })
      )
    ).toBe('applied')
    expect(names(mirror)).toEqual(['C', 'A'])
    expect(mirror.installedList().map((i) => i.appName)).toEqual(['C'])
    expect(mirror.installed('A')).toBeUndefined()
    expect(mirror.rev()).toBe(2)
  })

  test('an entries frame adds and replaces entries and installed records and leaves the rest', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(
      frame({
        kind: 'full',
        entries: [game('A', 'old'), game('B')],
        installed: [{ appName: 'A', info: { id: 'A', version: '1' } }]
      })
    )
    mirror.applyFrame(
      frame({
        rev: 2,
        entries: [game('A', 'new'), game('C')],
        installed: [{ appName: 'C', info: { id: 'C' } }]
      })
    )
    expect(names(mirror)).toEqual(['A', 'B', 'C'])
    expect(mirror.game('A')?.title).toBe('new')
    expect(mirror.installed('A')?.version).toBe('1')
    expect(mirror.installed('C')).toEqual({ id: 'C' })
  })

  test('a removed frame drops installed records only, the library entries stay', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(
      frame({
        kind: 'full',
        entries: [game('A'), game('B')],
        installed: [
          { appName: 'A', info: { id: 'A' } },
          { appName: 'B', info: { id: 'B' } }
        ]
      })
    )
    expect(
      mirror.applyFrame(frame({ rev: 2, kind: 'removed', removed: ['A'] }))
    ).toBe('applied')
    expect(mirror.installed('A')).toBeUndefined()
    expect(mirror.installed('B')).toBeDefined()
    expect(names(mirror)).toEqual(['A', 'B'])
  })

  test('removed applies before entries and installed, so a record dropped and re-added in one frame ends installed', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(
      frame({
        kind: 'full',
        entries: [game('A')],
        installed: [{ appName: 'A', info: { id: 'A', version: '1' } }]
      })
    )
    mirror.applyFrame(
      frame({
        rev: 2,
        removed: ['A'],
        installed: [{ appName: 'A', info: { id: 'A', version: '2' } }]
      })
    )
    expect(mirror.installed('A')?.version).toBe('2')
  })

  test('a delta whose rev is at or below the mirrors is stale and changes nothing', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(frame({ rev: 5, entries: [game('A', 'kept')] }))
    for (const rev of [5, 4, 0]) {
      expect(
        mirror.applyFrame(frame({ rev, entries: [game('A', 'stale')] }))
      ).toBe('stale')
      expect(
        mirror.applyFrame(frame({ rev, kind: 'removed', removed: ['A'] }))
      ).toBe('stale')
    }
    expect(mirror.game('A')?.title).toBe('kept')
    expect(mirror.rev()).toBe(5)
  })

  test('a full frame always wins, even at or below the mirrors rev (the stream is ordered; a resend repeats the last rev)', () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(frame({ rev: 5, entries: [game('A')] }))
    expect(
      mirror.applyFrame(frame({ rev: 5, kind: 'full', entries: [game('B')] }))
    ).toBe('applied')
    expect(names(mirror)).toEqual(['B'])
  })

  test('a mirror nothing has written to reads empty at rev -1, and a rev 0 frame is applied to it', () => {
    const mirror = new NileLibraryMirror()
    expect(mirror.rev()).toBe(-1)
    expect(mirror.games()).toEqual([])
    expect(mirror.installedList()).toEqual([])
    expect(mirror.game('A')).toBeUndefined()
    mirror.applyFrame(frame({ rev: 0, entries: [game('A')] }))
    expect(names(mirror)).toEqual(['A'])
    expect(mirror.rev()).toBe(0)
  })
})

describe('hydrateNileLibraryMirror (the boot pull, D-14)', () => {
  /** The wire form `NileSnapshot::to_value` writes. */
  const snapshot = (over: Record<string, unknown> = {}) => ({
    rev: 4,
    entries: [game('A', 'pulled'), game('B')],
    installed: [{ appName: 'A', info: { id: 'A', version: '3' } }],
    ...over
  })

  test('fills the mirror from the snapshot the pull answers, asking once', async () => {
    const mirror = new NileLibraryMirror()
    const pull = jest.fn().mockResolvedValue(snapshot())
    await hydrateNileLibraryMirror(pull, mirror)
    expect(pull).toHaveBeenCalledTimes(1)
    expect(mirror.game('A')?.title).toBe('pulled')
    expect(mirror.installed('A')?.version).toBe('3')
    expect(mirror.rev()).toBe(4)
  })

  test('settles within the 5 s bound against a pull that never answers, starts empty, logs once and leaves no timer', async () => {
    jest.useFakeTimers()
    const mirror = new NileLibraryMirror()
    const pull = jest.fn(() => new Promise<never>(() => undefined))
    let settled = false
    const pulled = hydrateNileLibraryMirror(pull, mirror).then(() => {
      settled = true
    })
    await jest.advanceTimersByTimeAsync(NILE_LIBRARY_PULL_BOUND_MS - 1)
    expect(settled).toBe(false)
    await jest.advanceTimersByTimeAsync(1)
    await pulled
    expect(settled).toBe(true)
    expect(mirror.games()).toEqual([])
    expect(mirror.rev()).toBe(-1)
    expect(logInfoSpy).toHaveBeenCalledTimes(1)
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'nile library mirror: snapshot timeout'
    )
    expect(jest.getTimerCount()).toBe(0)
  })

  test('the bound is the caller-chosen one when given', async () => {
    jest.useFakeTimers()
    const mirror = new NileLibraryMirror()
    const pulled = hydrateNileLibraryMirror(
      () => new Promise<never>(() => undefined),
      mirror,
      50
    )
    await jest.advanceTimersByTimeAsync(50)
    await pulled
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'nile library mirror: snapshot timeout'
    )
  })

  test('the bound timer is unref d, so a pending pull cannot hold the sidecar open (exit contract)', async () => {
    const unref = jest.fn()
    const realSetTimeout = global.setTimeout
    const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
      fn: () => void,
      ms?: number
    ) => {
      const handle = realSetTimeout(fn, ms)
      return Object.assign(handle, { unref })
    }) as unknown as typeof setTimeout)
    try {
      await hydrateNileLibraryMirror(
        jest.fn().mockResolvedValue(snapshot()),
        new NileLibraryMirror()
      )
    } finally {
      spy.mockRestore()
    }
    expect(unref).toHaveBeenCalledTimes(1)
  })

  test('clears its timer when the answer comes first', async () => {
    jest.useFakeTimers()
    await hydrateNileLibraryMirror(
      jest.fn().mockResolvedValue(snapshot()),
      new NileLibraryMirror()
    )
    expect(jest.getTimerCount()).toBe(0)
  })

  test('starts empty on an error, logging the kind only', async () => {
    const mirror = new NileLibraryMirror()
    await hydrateNileLibraryMirror(
      jest
        .fn()
        .mockRejectedValue(
          new Error('nile_library_snapshot:not-ready /secret')
        ),
      mirror
    )
    expect(mirror.games()).toEqual([])
    expect(logInfoSpy).toHaveBeenCalledTimes(1)
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'nile library mirror: snapshot error'
    )
  })

  test('starts empty and logs once when the answer is not a snapshot (strict: a stray key, a kind, a bad entry, nothing)', async () => {
    for (const answer of [
      snapshot({ extra: 1 }),
      snapshot({ kind: 'full' }),
      snapshot({ entries: [{ app_name: 'A' }] }),
      undefined
    ]) {
      logInfoSpy.mockClear()
      const mirror = new NileLibraryMirror()
      await hydrateNileLibraryMirror(
        jest.fn().mockResolvedValue(answer),
        mirror
      )
      expect(mirror.games()).toEqual([])
      expect(mirror.rev()).toBe(-1)
      expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
        'nile library mirror: snapshot malformed'
      )
    }
  })

  test('a frame that arrived before the answer wins over an older snapshot', async () => {
    const mirror = new NileLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, entries: [game('A', 'frame')] }))
    await hydrateNileLibraryMirror(
      jest.fn().mockResolvedValue(snapshot()),
      mirror
    )
    expect(mirror.game('A')?.title).toBe('frame')
    expect(mirror.rev()).toBe(9)
  })
})

describe('the nile library pull in the boot', () => {
  const bootstrap = readFileSync(
    join(__dirname, '..', '..', '..', '..', 'sidecar', 'bootstrap.ts'),
    'utf8'
  )

  test('runs in the gog-library-mirror step, which is after rpc-server, register-handlers and nile-runtime and before the ready sentinel, and is not awaited', () => {
    const match = /export const BOOT_STEP_NAMES = \[([\s\S]*?)\] as const/.exec(
      bootstrap
    )
    const stepNames = [...(match?.[1] ?? '').matchAll(/'([a-z0-9-]+)'/g)].map(
      (m) => m[1]
    )
    const at = (n: string) => stepNames.indexOf(n)
    const step = 'gog-library-mirror'
    expect(at(step)).toBeGreaterThan(at('nile-runtime'))
    expect(at(step)).toBeGreaterThan(at('register-handlers'))
    expect(at(step)).toBeGreaterThan(at('rpc-server'))
    expect(at(step)).toBeLessThan(at('ready-sentinel'))
    expect(bootstrap).toMatch(
      /state\.nileLibraryPulled = hydrateNileLibraryMirror\(/
    )
    expect(bootstrap).not.toMatch(/await hydrateNileLibraryMirror/)
  })
})
