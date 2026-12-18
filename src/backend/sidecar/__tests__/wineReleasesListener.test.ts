/**
 * The `releasesInfoReady` listener (Phase 87, D-23): it subscribes once, sends the releases to the Rust check and logs a
 * refusal. It is all that is left of the engine and wine resolvers (98.1-14).
 */
import { RUST_WINE_RELEASES_INFO_READY } from 'common/types/sidecarTransport'

import { EventEmitter } from 'events'
import {
  registerWineReleasesListener,
  type WineReleasesListenerDeps
} from '../wineReleasesListener'

function makeDeps(answer: unknown = true): WineReleasesListenerDeps & {
  calls: Array<[string, unknown[]]>
  events: EventEmitter
} {
  const calls: Array<[string, unknown[]]> = []
  const events = new EventEmitter()
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    calls.push([channel, args])
    return answer instanceof Error
      ? Promise.reject(answer)
      : Promise.resolve(answer)
  }) as unknown as WineReleasesListenerDeps['requestRustInvoke']
  return {
    requestRustInvoke,
    appRuntime: { events } as unknown as WineReleasesListenerDeps['appRuntime'],
    calls,
    events
  }
}

describe('the releasesInfoReady listener', () => {
  it('sends the releases to the Rust check once per event', () => {
    const deps = makeDeps(null)
    registerWineReleasesListener(deps)
    const info = { wine: [{ version: 'wine-9' }] }
    deps.events.emit('releasesInfoReady', info)
    expect(deps.calls).toEqual([[RUST_WINE_RELEASES_INFO_READY, [info]]])
    expect(deps.events.listenerCount('releasesInfoReady')).toBe(1)
  })

  it('logs a rejected check and never raises an unhandled rejection', async () => {
    const deps = makeDeps(new Error('wine_releases_info_ready:not-ready'))
    registerWineReleasesListener(deps)
    expect(() => deps.events.emit('releasesInfoReady', {})).not.toThrow()
    await new Promise((resolve) => setImmediate(resolve))
  })
})
