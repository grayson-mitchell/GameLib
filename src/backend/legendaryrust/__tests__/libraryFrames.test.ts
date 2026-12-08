import { registerLegendaryLibraryFrameSink } from 'backend/legendaryrust/libraryFrames'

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
    } as unknown as Parameters<typeof registerLegendaryLibraryFrameSink>[0]
  }
}

describe('registerLegendaryLibraryFrameSink', () => {
  it('registers the one channel and drops a frame, valid or not, without throwing', () => {
    const { ipc, listeners } = recordingIpc()
    registerLegendaryLibraryFrameSink(ipc)
    expect([...listeners.keys()]).toEqual(['legendaryLibraryChanged'])
    const sink = listeners.get('legendaryLibraryChanged')
    expect(() =>
      sink?.(undefined, {
        rev: 1,
        full: false,
        games: [],
        installed: [],
        removedGames: [],
        removedInstalled: []
      })
    ).not.toThrow()
    expect(() => sink?.(undefined, { nonsense: true })).not.toThrow()
    expect(() => sink?.(undefined)).not.toThrow()
  })
})
