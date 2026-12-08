/**
 * The sidecar's Epic library mirror (Phase 91.1-17, D-23): a frame Rust sends reaches it through the registered listener, validated
 * by the real schema.
 */
import { legendaryGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { createLegendaryRuntime } from '../../legendaryRuntime'
import {
  LegendaryLibraryMirror,
  registerLegendaryLibraryMirror
} from '../LegendaryLibraryMirror'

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
