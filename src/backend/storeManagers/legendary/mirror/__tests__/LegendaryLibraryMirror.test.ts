/**
 * The sidecar's Epic library mirror (Phase 91.1-17, D-23): a frame Rust sends reaches it through the registered listener, validated
 * by the real schema.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { RUST_LEGENDARY_LIBRARY_SNAPSHOT } from 'common/types/sidecarTransport'
import { legendaryGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import * as logger from 'backend/logger'
import { createLegendaryRuntime } from '../../legendaryRuntime'
import {
  hydrateLegendaryLibraryMirror,
  LEGENDARY_LIBRARY_PULL_BOUND_MS,
  LegendaryLibraryMirror,
  registerLegendaryLibraryMirror
} from '../LegendaryLibraryMirror'

let logInfoSpy: jest.SpyInstance

beforeEach(() => {
  logInfoSpy = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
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
    } as unknown as Parameters<typeof registerLegendaryLibraryMirror>[0]
  }
}

const game = (appName: string, title = `Game ${appName}`) =>
  legendaryGameInfoFixture({ app_name: appName, title })

describe('LegendaryLibraryMirror (tracer)', () => {
  test('a schema-valid frame reaches the runtime mirror through the registered listener and reads back', () => {
    const runtime = createLegendaryRuntime()
    const { ipc, listeners } = recordingIpc()
    registerLegendaryLibraryMirror(ipc, () => runtime.mirror)
    expect([...listeners.keys()]).toEqual(['legendaryLibraryChanged'])

    // The wire form `LegendaryMirrorFrame::to_value` writes: `allGames` rides because the account set moved.
    listeners.get('legendaryLibraryChanged')?.(undefined, {
      rev: 1,
      full: false,
      games: [game('Fortnite')],
      installed: [
        { appName: 'Fortnite', info: { app_name: 'Fortnite', version: '1.0' } }
      ],
      removedGames: [],
      removedInstalled: [],
      allGames: ['Fortnite']
    })

    expect(runtime.mirror.getGame('Fortnite')?.title).toBe('Game Fortnite')
    expect(runtime.mirror.getInstalled('Fortnite')?.version).toBe('1.0')
    expect(runtime.mirror.allGames().has('Fortnite')).toBe(true)
    expect(runtime.mirror.rev).toBe(1)
  })

  test('a frame that does not parse is dropped, not applied', () => {
    const mirror = new LegendaryLibraryMirror()
    const { ipc, listeners } = recordingIpc()
    registerLegendaryLibraryMirror(ipc, () => mirror)
    const listener = listeners.get('legendaryLibraryChanged')
    expect(() => listener?.(undefined, { nonsense: true })).not.toThrow()
    expect(() => listener?.(undefined)).not.toThrow()
    expect(mirror.games()).toEqual([])
    expect(mirror.rev).toBe(-1)
  })
})

type Frame = Parameters<LegendaryLibraryMirror['applyFrame']>[0]

const frame = (over: Partial<Frame> = {}): Frame => ({
  rev: 1,
  full: false,
  games: [],
  installed: [],
  removedGames: [],
  removedInstalled: [],
  ...over
})

const names = (mirror: LegendaryLibraryMirror) =>
  mirror.games().map((g) => g.app_name)

describe('LegendaryLibraryMirror rev ordering', () => {
  test('a frame then a reply at the same rev apply once, in either order (adjacency)', () => {
    const frameFirst = new LegendaryLibraryMirror()
    frameFirst.applyFrame(frame({ rev: 5, games: [game('A', 'from frame')] }))
    frameFirst.applyReply(5, { appName: 'A', game: game('A', 'from reply') })
    expect(frameFirst.getGame('A')?.title).toBe('from frame')

    const replyFirst = new LegendaryLibraryMirror()
    replyFirst.applyReply(5, { appName: 'A', game: game('A', 'from reply') })
    replyFirst.applyFrame(frame({ rev: 5, games: [game('A', 'from frame')] }))
    expect(replyFirst.getGame('A')?.title).toBe('from reply')
    expect(replyFirst.rev).toBe(5)
  })

  test('an older-rev frame after a newer one changes nothing', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(
      frame({
        rev: 4,
        games: [game('A', 'new')],
        installed: [{ appName: 'A', info: { version: '2' } }]
      })
    )
    mirror.applyFrame(
      frame({
        rev: 3,
        games: [game('A', 'old')],
        installed: [{ appName: 'A', info: { version: '1' } }]
      })
    )
    expect(mirror.getGame('A')?.title).toBe('new')
    expect(mirror.getInstalled('A')?.version).toBe('2')
    expect(mirror.rev).toBe(4)
  })

  test('an older allGames set does not replace a newer one', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(frame({ rev: 4, allGames: ['A', 'B'] }))
    mirror.applyFrame(frame({ rev: 3, allGames: ['A'] }))
    expect([...mirror.allGames()]).toEqual(['A', 'B'])
  })

  test('a removal tombstones the app: an older upsert does not resurrect it, a newer one does', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(
      frame({
        rev: 1,
        games: [game('A')],
        installed: [{ appName: 'A', info: {} }]
      })
    )
    mirror.applyFrame(
      frame({ rev: 5, removedGames: ['A'], removedInstalled: ['A'] })
    )
    expect(mirror.getGame('A')).toBeUndefined()
    expect(mirror.getInstalled('A')).toBeUndefined()

    mirror.applyFrame(
      frame({
        rev: 3,
        games: [game('A', 'stale')],
        installed: [{ appName: 'A', info: {} }]
      })
    )
    mirror.applyReply(4, { appName: 'A', game: game('A', 'stale reply') })
    expect(mirror.getGame('A')).toBeUndefined()
    expect(mirror.getInstalled('A')).toBeUndefined()

    mirror.applyFrame(frame({ rev: 6, games: [game('A', 'back')] }))
    expect(mirror.getGame('A')?.title).toBe('back')
  })

  test('a tombstone survives a full frame older than the removal', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(frame({ rev: 1, games: [game('A'), game('B')] }))
    mirror.applyFrame(frame({ rev: 5, removedGames: ['A'] }))
    mirror.applyFrame(
      frame({ rev: 3, full: true, games: [game('A'), game('B')] })
    )
    expect(mirror.getGame('A')).toBeUndefined()
    expect(names(mirror)).toEqual(['B'])
  })

  test('a full frame replaces both maps and allGames, in the order Rust lists them', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(
      frame({
        rev: 1,
        games: [game('A'), game('B'), game('C')],
        installed: [
          { appName: 'A', info: {} },
          { appName: 'B', info: {} }
        ],
        allGames: ['A', 'B', 'C']
      })
    )
    mirror.applyFrame(
      frame({
        rev: 2,
        full: true,
        games: [game('C', 'c2'), game('A', 'a2')],
        installed: [{ appName: 'C', info: { version: '9' } }],
        allGames: ['C', 'A']
      })
    )
    expect(names(mirror)).toEqual(['C', 'A'])
    expect(mirror.getGame('B')).toBeUndefined()
    expect(mirror.installed().map(([n]) => n)).toEqual(['C'])
    expect(mirror.getInstalled('C')?.version).toBe('9')
    expect([...mirror.allGames()]).toEqual(['C', 'A'])
  })

  test('a full frame keeps an entry written after its rev', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyReply(7, { appName: 'X', game: game('X', 'newer') })
    mirror.applyFrame(
      frame({ rev: 5, full: true, games: [game('X', 'older'), game('Y')] })
    )
    expect(mirror.getGame('X')?.title).toBe('newer')
    expect(names(mirror)).toEqual(['X', 'Y'])
  })

  test('a full frame that repeats the last rev refills a hole (the resend on READY)', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(frame({ rev: 3, full: true, games: [game('A')] }))
    mirror.applyFrame(
      frame({ rev: 3, full: true, games: [game('A'), game('B')] })
    )
    expect(names(mirror)).toEqual(['A', 'B'])
  })

  test('the snapshot is the whole picture at its rev, and a newer frame that arrived first wins', () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, games: [game('A', 'frame 9')] }))
    mirror.applySnapshot({
      rev: 8,
      games: [game('A', 'snap 8'), game('B')],
      installed: [{ appName: 'B', info: {} }],
      allGames: ['A', 'B']
    })
    expect(mirror.getGame('A')?.title).toBe('frame 9')
    expect(names(mirror)).toEqual(['A', 'B'])
    expect(mirror.installed().map(([n]) => n)).toEqual(['B'])
    expect([...mirror.allGames()].sort()).toEqual(['A', 'B'])
  })
})

describe('LegendaryLibraryMirror is read-only', () => {
  test('its prototype exposes no set, delete or clear, and exactly three apply methods', () => {
    const own = Object.getOwnPropertyNames(
      LegendaryLibraryMirror.prototype
    ).filter((n) => n !== 'constructor')
    for (const forbidden of ['set', 'delete', 'clear', 'add', 'remove']) {
      expect(own).not.toContain(forbidden)
    }
    expect(own.filter((n) => n.startsWith('apply')).sort()).toEqual([
      'applyFrame',
      'applyReply',
      'applySnapshot'
    ])
    // Everything else the class offers reads.
    expect(own.sort()).toEqual(
      [
        'allGames',
        'applyFrame',
        'applyReply',
        'applySnapshot',
        'getGame',
        'getInstalled',
        'games',
        'installed',
        'noteRev',
        'rev',
        'setAllGames'
      ].sort()
    )
  })
})

describe('hydrateLegendaryLibraryMirror (the boot pull, D-23)', () => {
  /** The wire form `LegendarySnapshot::to_value` writes. */
  const snapshot = (over: Record<string, unknown> = {}) => ({
    rev: 4,
    allGames: ['A', 'B'],
    games: [game('A', 'pulled'), game('B')],
    installed: [{ appName: 'A', info: { version: '3' } }],
    ...over
  })

  afterEach(() => {
    jest.useRealTimers()
  })

  // 91.2-32 (the live gate's item 1 on v0.15.4): legendary writes `"manifest_path": null` (no override manifest), and null
  // `save_path` and `prereq_info`. A null there got the whole snapshot refused and the Library showed no Epic titles.
  const legendaryNulls = {
    app_name: 'A',
    install_path: '/G/A',
    manifest_path: null,
    prereq_info: null,
    save_path: null,
    version: '3'
  }

  test('a snapshot whose installed entry carries the nulls legendary writes fills the mirror', async () => {
    const mirror = new LegendaryLibraryMirror()
    const requestRustInvoke = jest
      .fn()
      .mockResolvedValue(
        snapshot({ installed: [{ appName: 'A', info: legendaryNulls }] })
      )
    await hydrateLegendaryLibraryMirror({ requestRustInvoke }, mirror)
    expect(logInfoSpy).not.toHaveBeenCalledWith(
      'legendary library mirror: snapshot malformed',
      expect.anything()
    )
    expect(mirror.getGame('A')?.title).toBe('pulled')
    expect(mirror.getInstalled('A')?.install_path).toBe('/G/A')
    expect(mirror.rev).toBe(4)
  })

  test('a frame whose installed entry carries the nulls legendary writes is applied', () => {
    const mirror = new LegendaryLibraryMirror()
    const { ipc, listeners } = recordingIpc()
    registerLegendaryLibraryMirror(ipc, () => mirror)
    listeners.get('legendaryLibraryChanged')?.(undefined, {
      rev: 2,
      full: true,
      games: [game('A')],
      installed: [{ appName: 'A', info: legendaryNulls }],
      removedGames: [],
      removedInstalled: [],
      allGames: ['A']
    })
    expect(mirror.getInstalled('A')?.install_path).toBe('/G/A')
    expect(mirror.rev).toBe(2)
  })

  test('fills the mirror from the snapshot the host answers, asking for it once on the snapshot channel', async () => {
    const mirror = new LegendaryLibraryMirror()
    const requestRustInvoke = jest.fn().mockResolvedValue(snapshot())
    await hydrateLegendaryLibraryMirror({ requestRustInvoke }, mirror)
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(
      RUST_LEGENDARY_LIBRARY_SNAPSHOT,
      []
    )
    expect(mirror.getGame('A')?.title).toBe('pulled')
    expect(mirror.getInstalled('A')?.version).toBe('3')
    expect([...mirror.allGames()]).toEqual(['A', 'B'])
    expect(mirror.rev).toBe(4)
  })

  test('settles within the 5 s bound against a host that never answers, starts empty, logs once and leaves no timer', async () => {
    jest.useFakeTimers()
    const mirror = new LegendaryLibraryMirror()
    const requestRustInvoke = jest.fn(() => new Promise<never>(() => undefined))
    let settled = false
    const pulled = hydrateLegendaryLibraryMirror(
      { requestRustInvoke },
      mirror
    ).then(() => {
      settled = true
    })
    await jest.advanceTimersByTimeAsync(LEGENDARY_LIBRARY_PULL_BOUND_MS - 1)
    expect(settled).toBe(false)
    await jest.advanceTimersByTimeAsync(1)
    await pulled
    expect(settled).toBe(true)
    expect(LEGENDARY_LIBRARY_PULL_BOUND_MS).toBe(5000)
    expect(mirror.games()).toEqual([])
    expect(mirror.rev).toBe(-1)
    expect(logInfoSpy).toHaveBeenCalledTimes(1)
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'legendary library mirror: snapshot timeout'
    )
    expect(jest.getTimerCount()).toBe(0)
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
      await hydrateLegendaryLibraryMirror(
        { requestRustInvoke: jest.fn().mockResolvedValue(snapshot()) },
        new LegendaryLibraryMirror()
      )
    } finally {
      spy.mockRestore()
    }
    expect(unref).toHaveBeenCalledTimes(1)
  })

  test('clears its timer when the answer comes first', async () => {
    jest.useFakeTimers()
    await hydrateLegendaryLibraryMirror(
      { requestRustInvoke: jest.fn().mockResolvedValue(snapshot()) },
      new LegendaryLibraryMirror()
    )
    expect(jest.getTimerCount()).toBe(0)
  })

  test('starts empty on an error, logging the kind only', async () => {
    const mirror = new LegendaryLibraryMirror()
    await hydrateLegendaryLibraryMirror(
      {
        requestRustInvoke: jest
          .fn()
          .mockRejectedValue(
            new Error('legendary_library_snapshot:not-ready /secret')
          )
      },
      mirror
    )
    expect(mirror.games()).toEqual([])
    expect(logInfoSpy).toHaveBeenCalledTimes(1)
    expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
      'legendary library mirror: snapshot error'
    )
  })

  test('starts empty and logs once when the answer is not a snapshot (strict: a stray key, a missing allGames, nothing)', async () => {
    for (const answer of [
      snapshot({ extra: 1 }),
      snapshot({ allGames: undefined }),
      snapshot({ games: [{ app_name: 'A' }] }),
      undefined
    ]) {
      logInfoSpy.mockClear()
      const mirror = new LegendaryLibraryMirror()
      await hydrateLegendaryLibraryMirror(
        { requestRustInvoke: jest.fn().mockResolvedValue(answer) },
        mirror
      )
      expect(mirror.games()).toEqual([])
      expect(mirror.rev).toBe(-1)
      expect(String(logInfoSpy.mock.calls[0]?.[0])).toBe(
        'legendary library mirror: snapshot malformed'
      )
    }
  })

  test('a frame that arrived before the answer wins over an older snapshot', async () => {
    const mirror = new LegendaryLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, games: [game('A', 'frame')] }))
    await hydrateLegendaryLibraryMirror(
      { requestRustInvoke: jest.fn().mockResolvedValue(snapshot()) },
      mirror
    )
    expect(mirror.getGame('A')?.title).toBe('frame')
  })
})

describe('the legendary-library-mirror boot step', () => {
  test('runs after rpc-server, register-handlers and legendary-runtime, before the ready sentinel, and is not awaited', () => {
    const src = readFileSync(
      join(__dirname, '..', '..', '..', '..', 'sidecar', 'bootstrap.ts'),
      'utf8'
    )
    const match = /export const BOOT_STEP_NAMES = \[([\s\S]*?)\] as const/.exec(
      src
    )
    const names = [...(match?.[1] ?? '').matchAll(/'([a-z0-9-]+)'/g)].map(
      (m) => m[1]
    )
    const at = (n: string) => names.indexOf(n)
    const step = 'legendary-library-mirror'
    expect(at(step)).toBeGreaterThan(-1)
    expect(at(step)).toBeGreaterThan(at('legendary-runtime'))
    expect(at(step)).toBeGreaterThan(at('register-handlers'))
    expect(at(step)).toBeGreaterThan(at('rpc-server'))
    expect(at(step)).toBeLessThan(at('ready-sentinel'))
    // Started, never awaited on the boot critical path (the Steam pull is the same).
    expect(src).toMatch(
      /state\.legendaryLibraryPulled = hydrateLegendaryLibraryMirror\(/
    )
    expect(src).not.toMatch(/await hydrateLegendaryLibraryMirror/)
  })
})
