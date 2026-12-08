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
