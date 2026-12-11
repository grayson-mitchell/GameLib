/**
 * `stopBridgeSession` is the router's one-call adapter over the Rust session's Stop (96.2-18, D-03): one
 * `steambridge_session_stop { appId }`; `{ stopped: true }` ends the cascade with no TS monitor call; `{ stopped: false }`
 * falls back to a live bottled-Steam launch monitor (96.3's) exactly as before; a rejection reads as `stopped: false` with
 * one warn word, and the fallback still runs. With neither, it answers false.
 */
import { RUST_STEAMBRIDGE_SESSION_STOP } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import { stopBridgeSession } from '../bridgeStopProbe'

const APP = '1297900'

function handleAnswering(
  answer: (channel: string) => Promise<unknown>,
  livePhase?: 'launching' | 'running'
) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const stopBottleProcessMonitor = jest.fn()
  const getBottleProcessMonitorPhase = jest.fn(() => livePhase)
  const handle = {
    appId: APP,
    deps: {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return answer(channel)
      },
      steamLaunchRuntime: {
        monitors: { stopBottleProcessMonitor, getBottleProcessMonitorPhase }
      }
    }
  } as unknown as SteamGameHandle
  return {
    handle,
    calls,
    stopBottleProcessMonitor,
    getBottleProcessMonitorPhase
  }
}

let warn: jest.SpyInstance
beforeEach(() => {
  warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('stopBridgeSession (96.2-18)', () => {
  it('sends exactly one steambridge_session_stop for the app; stopped true ends the cascade with no monitor call', async () => {
    const t = handleAnswering(
      () => Promise.resolve({ stopped: true }),
      'running'
    )
    await expect(stopBridgeSession(t.handle)).resolves.toBe(true)
    expect(t.calls).toEqual([
      { channel: RUST_STEAMBRIDGE_SESSION_STOP, args: [{ appId: APP }] }
    ])
    expect(t.getBottleProcessMonitorPhase).not.toHaveBeenCalled()
    expect(t.stopBottleProcessMonitor).not.toHaveBeenCalled()
  })

  it('stopped false with a live bottled-Steam monitor stops that monitor and answers true', async () => {
    const t = handleAnswering(
      () => Promise.resolve({ stopped: false }),
      'launching'
    )
    await expect(stopBridgeSession(t.handle)).resolves.toBe(true)
    expect(t.calls).toHaveLength(1)
    expect(t.stopBottleProcessMonitor).toHaveBeenCalledWith(APP)
  })

  it('edge (empty): stopped false and no monitor answers false and stops nothing', async () => {
    const t = handleAnswering(() => Promise.resolve({ stopped: false }))
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
    expect(t.stopBottleProcessMonitor).not.toHaveBeenCalled()
    expect(warn).not.toHaveBeenCalled()
  })

  it('a rejection reads as stopped false with one category word, and the bottled fallback still runs', async () => {
    const t = handleAnswering(
      () => Promise.reject(new Error('steambridge_session_stop:bad-args')),
      'running'
    )
    await expect(stopBridgeSession(t.handle)).resolves.toBe(true)
    expect(JSON.stringify(warn.mock.calls)).toContain(
      'steambridge_session_stop:bad-args'
    )
    expect(t.stopBottleProcessMonitor).toHaveBeenCalledWith(APP)
  })

  it('a rejection with no monitor answers false', async () => {
    const t = handleAnswering(() =>
      Promise.reject(new Error('steambridge:not-ready'))
    )
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
    expect(t.stopBottleProcessMonitor).not.toHaveBeenCalled()
  })

  it('an unreadable answer is never a session that ended', async () => {
    const t = handleAnswering(() => Promise.resolve({ stopped: 'yes' }))
    await expect(stopBridgeSession(t.handle)).resolves.toBe(false)
  })
})
