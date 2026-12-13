/**
 * The sidecar's GOG library mirror (Phase 92.1-06, D-14): a frame Rust sends reaches it through the registered listener, validated
 * by the real schema; the boot pull hydrates it within a bound.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { gogGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import * as logger from 'backend/logger'
import { createGogRuntime } from '../../gogRuntime'
import { GogLibraryMirror, hydrateGogLibraryMirror } from '../GogLibraryMirror'
import { registerGogLibraryChangedListener } from '../oneWayFrames'

const GOG_LIBRARY_PULL_BOUND_MS = 5000
const GOG_LIBRARY_FRAME_DROPPED =
  'gogLibraryChanged: dropped a frame that failed its schema'
const GOG_LIBRARY_FRAME_STALE =
  'gogLibraryChanged: dropped a frame that is not newer than the mirror'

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
    } as unknown as Parameters<typeof registerGogLibraryChangedListener>[0]
  }
}

const game = (appName: string, title = `Game ${appName}`) =>
  gogGameInfoFixture({ app_name: appName, title })

type Frame = Parameters<GogLibraryMirror['applyFrame']>[0]

/** The wire form `GogMirrorFrame::to_value` writes. */
const frame = (over: Partial<Frame> = {}): Frame => ({
  rev: 1,
  full: false,
  games: [],
  installed: [],
  removedGames: [],
  removedInstalled: [],
  ...over
})

const names = (mirror: GogLibraryMirror) =>
  mirror.games().map((g) => g.app_name)

describe('GogLibraryMirror (tracer)', () => {
  test('a schema-valid frame reaches the runtime mirror through the registered listener and reads back', () => {
    const runtime = createGogRuntime({ clock: {} as never })
    const { ipc, listeners } = recordingIpc()
    registerGogLibraryChangedListener(ipc, () => runtime.mirror)
    expect([...listeners.keys()]).toEqual(['gogLibraryChanged'])

    listeners.get('gogLibraryChanged')?.(undefined, {
      rev: 1,
      full: false,
      games: [game('1207658930')],
      installed: [
        { appName: '1207658930', info: { appName: '1207658930', version: '1' } }
      ],
      removedGames: [],
      removedInstalled: [],
      missingInstallFolders: ['1207658930']
    })

    expect(runtime.mirror.getGame('1207658930')?.title).toBe('Game 1207658930')
    expect(runtime.mirror.installed()).toEqual([
      {
        appName: '1207658930',
        info: { appName: '1207658930', version: '1' }
      }
    ])
    expect(runtime.mirror.missingInstallFolders()).toEqual(['1207658930'])
    expect(runtime.mirror.rev()).toBe(1)
  })

  test('a numeric-looking app name stays a string', () => {
    const mirror = new GogLibraryMirror()
    mirror.applyFrame(frame({ games: [game('1207658930')] }))
    expect(typeof mirror.games()[0]?.app_name).toBe('string')
    expect(mirror.getGame('1207658930')).toBeDefined()
  })

  test('a frame that fails its schema is dropped with one fixed line holding nothing from the frame', () => {
    const mirror = new GogLibraryMirror()
    const { ipc, listeners } = recordingIpc()
    registerGogLibraryChangedListener(ipc, () => mirror)
    const listener = listeners.get('gogLibraryChanged')
    const secret = 'sk-very-secret-value'
    expect(() => listener?.(undefined, { nonsense: secret })).not.toThrow()
    expect(() => listener?.(undefined)).not.toThrow()
    // An unknown member is refused, a full frame without the missing set is refused.
    listener?.(undefined, { ...frame(), extra: secret })
    listener?.(undefined, frame({ rev: 2, full: true }))
    expect(mirror.games()).toEqual([])
    expect(mirror.rev()).toBe(-1)
    expect(logWarningSpy).toHaveBeenCalledTimes(4)
    for (const call of logWarningSpy.mock.calls) {
      expect(call[0]).toBe(GOG_LIBRARY_FRAME_DROPPED)
    }
  })

  test('a frame whose rev is not newer is dropped with one fixed line', () => {
    const mirror = new GogLibraryMirror()
    const { ipc, listeners } = recordingIpc()
    registerGogLibraryChangedListener(ipc, () => mirror)
    const listener = listeners.get('gogLibraryChanged')
    listener?.(undefined, frame({ rev: 4, games: [game('A', 'new')] }))
    listener?.(undefined, frame({ rev: 4, games: [game('A', 'same rev')] }))
    listener?.(undefined, frame({ rev: 3, games: [game('A', 'old')] }))
    expect(mirror.getGame('A')?.title).toBe('new')
    expect(mirror.rev()).toBe(4)
    expect(logInfoSpy).toHaveBeenCalledTimes(2)
    for (const call of logInfoSpy.mock.calls) {
      expect(call[0]).toBe(GOG_LIBRARY_FRAME_STALE)
    }
  })

  test('the mirror has no writer other than its frame and snapshot entry points and imports no store (Rust is the one writer)', () => {
    const src = readFileSync(
      join(__dirname, '..', 'GogLibraryMirror.ts'),
      'utf8'
    )
    const listenerSrc = readFileSync(
      join(__dirname, '..', 'oneWayFrames.ts'),
      'utf8'
    )
    for (const text of [src, listenerSrc]) {
      expect(text).not.toMatch(/from '[^']*(stores|TypeCheckedStoreBackend)'/)
      expect(text).not.toMatch(/gogInstalledGamesStore|gogLibraryStore/)
    }
    const methods = Object.getOwnPropertyNames(GogLibraryMirror.prototype)
    for (const writer of ['set', 'delete', 'clear', 'put', 'remove', 'write']) {
      expect(methods).not.toContain(writer)
    }
  })
})

describe('GogLibraryMirror frames', () => {
  test('a full frame replaces games, installed and missingInstallFolders, in Rust order', () => {
    const mirror = new GogLibraryMirror()
    mirror.applyFrame(
      frame({
        rev: 1,
        games: [game('A'), game('B')],
        installed: [{ appName: 'A', info: { version: '1' } }],
        missingInstallFolders: ['A']
      })
    )
    mirror.applyFrame(
      frame({
        rev: 2,
        full: true,
        games: [game('C'), game('A', 'moved')],
        installed: [{ appName: 'C', info: { version: '9' } }],
        missingInstallFolders: []
      })
    )
    expect(names(mirror)).toEqual(['C', 'A'])
    expect(mirror.getGame('A')?.title).toBe('moved')
    expect(mirror.getGame('B')).toBeUndefined()
    expect(mirror.installed().map((i) => i.appName)).toEqual(['C'])
    expect(mirror.getInstalled('A')).toBeUndefined()
    expect(mirror.missingInstallFolders()).toEqual([])
    expect(mirror.rev()).toBe(2)
  })

  test('a delta frame applies its changes and removals and leaves the rest', () => {
    const mirror = new GogLibraryMirror()
    mirror.applyFrame(
      frame({
        rev: 1,
        games: [game('A'), game('B'), game('C')],
        installed: [
          { appName: 'A', info: { version: '1' } },
          { appName: 'B', info: { version: '1' } }
        ],
        missingInstallFolders: ['B']
      })
    )
    mirror.applyFrame(
      frame({
        rev: 2,
        games: [game('B', 'changed')],
        installed: [{ appName: 'A', info: { version: '2' } }],
        removedGames: ['C'],
        removedInstalled: ['B']
      })
    )
    expect(names(mirror)).toEqual(['A', 'B'])
    expect(mirror.getGame('B')?.title).toBe('changed')
    expect(mirror.getInstalled('A')?.version).toBe('2')
    expect(mirror.getInstalled('B')).toBeUndefined()
    // The set did not move in this delta, so it keeps what it held.
    expect(mirror.missingInstallFolders()).toEqual(['B'])
    expect(mirror.rev()).toBe(2)
  })

  test('a delta that carries the missing set replaces it whole', () => {
    const mirror = new GogLibraryMirror()
    mirror.applyFrame(frame({ rev: 1, missingInstallFolders: ['A', 'B'] }))
    mirror.applyFrame(frame({ rev: 2, missingInstallFolders: ['B'] }))
    expect(mirror.missingInstallFolders()).toEqual(['B'])
    mirror.applyFrame(frame({ rev: 3, missingInstallFolders: [] }))
    expect(mirror.missingInstallFolders()).toEqual([])
  })

  test('a frame whose rev is at or below the mirrors is dropped, and says so', () => {
    const mirror = new GogLibraryMirror()
    expect(
      mirror.applyFrame(frame({ rev: 4, games: [game('A', 'new')] }))
    ).toBe('applied')
    expect(mirror.applyFrame(frame({ rev: 4, games: [game('A', 'x')] }))).toBe(
      'stale'
    )
    expect(
      mirror.applyFrame(
        frame({ rev: 3, games: [game('A', 'old')], removedGames: ['A'] })
      )
    ).toBe('stale')
    expect(mirror.getGame('A')?.title).toBe('new')
    expect(mirror.rev()).toBe(4)
  })

  test('a full frame always wins, even at or below the mirrors rev (the stream is ordered; a resend repeats the last rev)', () => {
    const mirror = new GogLibraryMirror()
    mirror.applyFrame(frame({ rev: 5, games: [game('A'), game('B')] }))
    expect(
      mirror.applyFrame(
        frame({
          rev: 5,
          full: true,
          games: [game('A', 'resent')],
          missingInstallFolders: []
        })
      )
    ).toBe('applied')
    expect(names(mirror)).toEqual(['A'])
    expect(mirror.getGame('A')?.title).toBe('resent')
    // A delta after it is judged against the full frame's rev.
    expect(mirror.applyFrame(frame({ rev: 5, games: [game('Z')] }))).toBe(
      'stale'
    )
    expect(mirror.applyFrame(frame({ rev: 6, games: [game('Z')] }))).toBe(
      'applied'
    )
  })

  test('a mirror nothing has written to reads empty at rev -1', () => {
    const mirror = new GogLibraryMirror()
    expect(mirror.games()).toEqual([])
    expect(mirror.installed()).toEqual([])
    expect(mirror.missingInstallFolders()).toEqual([])
    expect(mirror.rev()).toBe(-1)
  })

  test('a rev 0 frame is applied to an unwritten mirror', () => {
    const mirror = new GogLibraryMirror()
    expect(mirror.applyFrame(frame({ rev: 0, games: [game('A')] }))).toBe(
      'applied'
    )
    expect(names(mirror)).toEqual(['A'])
  })
})

describe('hydrateGogLibraryMirror (the boot pull, D-14)', () => {
  /** The wire form `GogSnapshot::to_value` writes. */
  const snapshot = (over: Record<string, unknown> = {}) => ({
    rev: 4,
    games: [game('A', 'pulled'), game('B')],
    installed: [{ appName: 'A', info: { version: '3' } }],
    missingInstallFolders: ['A'],
    ...over
  })

  test('fills the mirror from the snapshot the pull answers, asking once', async () => {
    const mirror = new GogLibraryMirror()
    const pull = jest.fn().mockResolvedValue(snapshot())
    await hydrateGogLibraryMirror(pull, mirror)
    expect(pull).toHaveBeenCalledTimes(1)
    expect(mirror.getGame('A')?.title).toBe('pulled')
    expect(mirror.getInstalled('A')?.version).toBe('3')
    expect(mirror.missingInstallFolders()).toEqual(['A'])
    expect(mirror.rev()).toBe(4)
  })

  test('settles within the 5 s bound against a pull that never answers, starts empty, logs once and leaves no timer', async () => {
    jest.useFakeTimers()
    const mirror = new GogLibraryMirror()
    const pull = jest.fn(() => new Promise<never>(() => undefined))
    let settled = false
    const pulled = hydrateGogLibraryMirror(pull, mirror).then(() => {
      settled = true
    })
    await jest.advanceTimersByTimeAsync(GOG_LIBRARY_PULL_BOUND_MS - 1)
    expect(settled).toBe(false)
    await jest.advanceTimersByTimeAsync(1)
    await pulled
    expect(settled).toBe(true)
    expect(mirror.games()).toEqual([])
    expect(mirror.rev()).toBe(-1)
    expect(logInfoSpy).toHaveBeenCalledTimes(1)
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'gog library mirror: snapshot timeout'
    )
    expect(jest.getTimerCount()).toBe(0)
  })

  test('the bound is the caller-chosen one when given', async () => {
    jest.useFakeTimers()
    const mirror = new GogLibraryMirror()
    const pulled = hydrateGogLibraryMirror(
      () => new Promise<never>(() => undefined),
      mirror,
      50
    )
    await jest.advanceTimersByTimeAsync(50)
    await pulled
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'gog library mirror: snapshot timeout'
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
      await hydrateGogLibraryMirror(
        jest.fn().mockResolvedValue(snapshot()),
        new GogLibraryMirror()
      )
    } finally {
      spy.mockRestore()
    }
    expect(unref).toHaveBeenCalledTimes(1)
  })

  test('clears its timer when the answer comes first', async () => {
    jest.useFakeTimers()
    await hydrateGogLibraryMirror(
      jest.fn().mockResolvedValue(snapshot()),
      new GogLibraryMirror()
    )
    expect(jest.getTimerCount()).toBe(0)
  })

  test('starts empty on an error, logging the kind only', async () => {
    const mirror = new GogLibraryMirror()
    await hydrateGogLibraryMirror(
      jest
        .fn()
        .mockRejectedValue(new Error('gog_library_snapshot:not-ready /secret')),
      mirror
    )
    expect(mirror.games()).toEqual([])
    expect(logInfoSpy).toHaveBeenCalledTimes(1)
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'gog library mirror: snapshot error'
    )
  })

  test('starts empty and logs once when the answer is not a snapshot (strict: a stray key, no missing set, a bad game, nothing)', async () => {
    for (const answer of [
      snapshot({ extra: 1 }),
      snapshot({ missingInstallFolders: undefined }),
      snapshot({ games: [{ app_name: 'A' }] }),
      undefined
    ]) {
      logInfoSpy.mockClear()
      const mirror = new GogLibraryMirror()
      await hydrateGogLibraryMirror(jest.fn().mockResolvedValue(answer), mirror)
      expect(mirror.games()).toEqual([])
      expect(mirror.rev()).toBe(-1)
      expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
        'gog library mirror: snapshot malformed'
      )
    }
  })

  test('a frame that arrived before the answer wins over an older snapshot', async () => {
    const mirror = new GogLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, games: [game('A', 'frame')] }))
    await hydrateGogLibraryMirror(
      jest.fn().mockResolvedValue(snapshot()),
      mirror
    )
    expect(mirror.getGame('A')?.title).toBe('frame')
    expect(mirror.rev()).toBe(9)
  })
})

describe('the gog-library-mirror boot step', () => {
  test('runs after rpc-server, register-handlers and gog-runtime, before the ready sentinel, and is not awaited', () => {
    const src = readFileSync(
      join(__dirname, '..', '..', '..', '..', 'sidecar', 'bootstrap.ts'),
      'utf8'
    )
    const match = /export const BOOT_STEP_NAMES = \[([\s\S]*?)\] as const/.exec(
      src
    )
    const stepNames = [...(match?.[1] ?? '').matchAll(/'([a-z0-9-]+)'/g)].map(
      (m) => m[1]
    )
    const at = (n: string) => stepNames.indexOf(n)
    const step = 'gog-library-mirror'
    expect(at(step)).toBeGreaterThan(-1)
    expect(at(step)).toBeGreaterThan(at('gog-runtime'))
    expect(at(step)).toBeGreaterThan(at('register-handlers'))
    expect(at(step)).toBeGreaterThan(at('rpc-server'))
    expect(at(step)).toBeLessThan(at('ready-sentinel'))
    expect(src).toMatch(/state\.gogLibraryPulled = hydrateGogLibraryMirror\(/)
    expect(src).not.toMatch(/await hydrateGogLibraryMirror/)
  })
})
