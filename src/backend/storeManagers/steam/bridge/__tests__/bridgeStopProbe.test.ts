/**
 * `stopBridgeSession` is the router's one-call adapter over the Rust session's Stop (96.2-18, D-03; 96.3-14): one
 * `steambridge_session_stop { appId }` and nothing else. `{ stopped: true }` ends the cascade; `{ stopped: false }`, an
 * unreadable answer, and a rejection (with one warn word) all answer false. No TS monitor is consulted: Rust's registry
 * holds bottled sessions too and stops them per OD-B (96.3-06).
 */
import { RUST_STEAMBRIDGE_SESSION_STOP } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import { stopBridgeSession } from '../bridgeStopProbe'

const APP = '1297900'

function handleAnswering(answer: (channel: string) => Promise<unknown>) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const handle = {
    appId: APP,
    deps: {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return answer(channel)
      }
    }
  } as unknown as SteamGameHandle
  return { handle, calls }
}

let warn: jest.SpyInstance
beforeEach(() => {
  warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('stopBridgeSession (96.2-18, 96.3-14)', () => {
  it('sends exactly one steambridge_session_stop for the app; stopped true ends the cascade', async () => {
    const t = handleAnswering(() => Promise.resolve({ stopped: true }))
    await expect(stopBridgeSession(t.handle)).resolves.toBe(true)
    expect(t.calls).toEqual([
      { channel: RUST_STEAMBRIDGE_SESSION_STOP, args: [{ appId: APP }] }
    ])
  })

  it('edge (empty): stopped false answers false, silently', async () => {
    const t = handleAnswering(() => Promise.resolve({ stopped: false }))
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
    expect(t.calls).toHaveLength(1)
    expect(warn).not.toHaveBeenCalled()
  })

  it('a rejection reads as stopped false with one category word and never throws', async () => {
    const t = handleAnswering(() =>
      Promise.reject(new Error('steambridge_session_stop:bad-args'))
    )
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
    expect(warn).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls)).toContain(
      'steambridge_session_stop:bad-args'
    )
  })

  it('a not-ready rejection answers false', async () => {
    const t = handleAnswering(() =>
      Promise.reject(new Error('steambridge:not-ready'))
    )
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
  })

  it('an unreadable answer is never a session that ended', async () => {
    const t = handleAnswering(() => Promise.resolve({ stopped: 'yes' }))
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
  })
})
