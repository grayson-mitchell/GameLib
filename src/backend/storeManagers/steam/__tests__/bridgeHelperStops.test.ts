/**
 * The bridge's helper stop is Rust's (96-17): the fired launch deadline sends one `steambridge_helper_stop` `[{ appId }]`,
 * and a rejection logs one word and lets the path go on (the user's Stop is the session's since 96.2-18, tested in
 * `bridge/__tests__/bridgeStopProbe.test.ts`). The DRM-mode launch's
 * other-session check is one `steambridge_other_session`: only a `playing` reading blocks, and it sends its own dialog.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  RUST_STEAMBRIDGE_HELPER_STOP,
  RUST_STEAMBRIDGE_OTHER_SESSION
} from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import type { SteamGameHandle } from '../router/steamGameHandle'

jest.mock('../bridgeBottleLifecycle', () => ({
  killBridgeBottleWineServer: () => Promise.resolve()
}))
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

import { onBridgeLaunchDeadline } from '../bridge/bridgeLaunchNotices'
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

const stops = (calls: Array<{ channel: string; args: unknown[] }>) =>
  calls.filter((c) => c.channel === RUST_STEAMBRIDGE_HELPER_STOP)

let warn: jest.SpyInstance
beforeEach(() => {
  warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('onBridgeLaunchDeadline (96-17)', () => {
  it('sends one steambridge_helper_stop for the app, then clears the launch record', async () => {
    const { handle, calls } = handleAnswering(() =>
      Promise.resolve({ stopped: true })
    )
    const clear = jest.fn()
    await onBridgeLaunchDeadline(handle, clear, undefined)
    expect(stops(calls)).toEqual([
      { channel: RUST_STEAMBRIDGE_HELPER_STOP, args: [{ appId: APP }] }
    ])
    expect(clear).toHaveBeenCalledTimes(1)
  })

  it('a rejected stop logs one word and the deadline path still clears the record', async () => {
    const { handle } = handleAnswering(() =>
      Promise.reject(new Error('steambridge:shutting-down'))
    )
    const clear = jest.fn()
    await expect(
      onBridgeLaunchDeadline(handle, clear, undefined)
    ).resolves.toBeUndefined()
    expect(clear).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls)).toContain(
      'steambridge:shutting-down'
    )
  })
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

describe('the stop site (96-17, Pitfall 6; 96.2-16 and 96.2-18 moved the game-exit and the user Stop into the Rust session)', () => {
  const sites = ['../bridge/bridgeLaunchNotices.ts']

  it.each(sites)(
    '%s stops through Rust and never names the TS registry',
    (rel) => {
      const source = readFileSync(join(__dirname, rel), 'utf8')
      expect(source).toContain('steambridgeHelperStop')
      expect(source).not.toContain('bridgeHelpers')
    }
  )
})
