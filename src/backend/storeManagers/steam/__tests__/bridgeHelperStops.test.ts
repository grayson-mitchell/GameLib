/**
 * The DRM-mode launch's other-session check is one `steambridge_other_session`: only a `playing` reading blocks, and it
 * sends its own dialog. The bridge's helper stop is the Rust session's (the game-exit stop since 96.2-16, the user's Stop
 * since 96.2-18, tested in `bridge/__tests__/bridgeStopProbe.test.ts`) and the TS has no stop call left (96.2-20).
 */
import { RUST_STEAMBRIDGE_OTHER_SESSION } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import type { SteamGameHandle } from '../router/steamGameHandle'

jest.mock('../gameEngineDialogs', () => ({
  showEngineDialog: jest.fn()
}))
jest.mock('../engine/engineSync', () => ({
  dropEngineSelection: () => Promise.resolve()
}))
jest.mock('backend/dialog/dialog', () => ({
  notify: jest.fn(),
  showDialogBoxModalAuto: jest.fn()
}))
jest.mock('backend/utils', () => ({ sendGameStatusUpdate: jest.fn() }))

import { otherSessionBlocksDrmLaunch } from '../gameBridgeLaunch'

const APP = '1297900'

function handleAnswering(answer: (channel: string) => Promise<unknown>) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const frames: Array<{ channel: string; payload: unknown }> = []
  const handle = {
    appId: APP,
    getGameInfo: () => ({ title: 'Gothic 1 Remake' }),
    deps: {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return answer(channel)
      },
      sendFrontendMessage: (channel: string, payload: unknown) => {
        frames.push({ channel, payload })
      },
      steamLaunchRuntime: {
        monitors: {
          stopBottleProcessMonitor: jest.fn(),
          getBottleProcessMonitorPhase: jest.fn()
        }
      }
    }
  } as unknown as SteamGameHandle
  return { handle, calls, frames }
}

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('otherSessionBlocksDrmLaunch (96-17)', () => {
  it('sends one steambridge_other_session and, for playing, sends the dialog and blocks', async () => {
    const { handle, calls, frames } = handleAnswering(() =>
      Promise.resolve({ kind: 'playing', otherAppId: 570 })
    )
    await expect(otherSessionBlocksDrmLaunch(handle)).resolves.toBe(true)
    expect(calls).toEqual([
      { channel: RUST_STEAMBRIDGE_OTHER_SESSION, args: [{ appId: APP }] }
    ])
    expect(frames).toEqual([
      {
        channel: 'steamBridgeSetupRequired',
        payload: {
          appName: APP,
          reason: 'other-session-playing',
          fallbackAvailable: false
        }
      }
    ])
  })

  it.each([
    ['clear', { kind: 'clear' }],
    ['unknown', { kind: 'unknown', reason: 'signed-out' }],
    ['an unreadable reply', { nope: true }],
    ['null', null]
  ])(
    'a %s reading does not block and sends no dialog',
    async (_label, reply) => {
      const { handle, frames } = handleAnswering(() => Promise.resolve(reply))
      await expect(otherSessionBlocksDrmLaunch(handle)).resolves.toBe(false)
      expect(frames).toEqual([])
    }
  )

  it('a rejected call does not block and sends no dialog (fail open, as the guard did)', async () => {
    const { handle, frames } = handleAnswering(() =>
      Promise.reject(new Error('steambridge:not-ready'))
    )
    await expect(otherSessionBlocksDrmLaunch(handle)).resolves.toBe(false)
    expect(frames).toEqual([])
  })
})
