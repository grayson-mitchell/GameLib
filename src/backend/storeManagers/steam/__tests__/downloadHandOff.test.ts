jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: {}
}))
jest.mock('../router/steamRouter', () => ({ SteamRouterGame: class {} }))
jest.mock('../bottleInstallRoute', () => ({
  installBottleOrBridge: jest.fn(),
  removeDemotedNativeOrphan: jest.fn(),
  settleInstallAnswer: jest.fn()
}))

import type { ManagerDeps } from 'backend/services/types'
import type { SteamRouterGame } from '../router/steamRouter'
import {
  registerSteamDownloadHandOff,
  type HandOffCollaborators
} from '../downloadHandOff'

type Listener = (event: unknown, ...args: unknown[]) => void

const element = {
  type: 'install',
  params: {
    appName: '620',
    runner: 'steam',
    path: "/games/it's",
    sdlList: ['', 'maps'],
    platformToInstall: 'windows',
    installLanguage: 'english'
  }
}

/** One listener set over scripted collaborators, with every call recorded in order. */
function rig() {
  const calls: string[] = []
  const settled: unknown[] = []
  const listeners = new Map<string, Listener>()
  const game = {
    appId: '620',
    stop: jest.fn((stopWine?: boolean) => {
      calls.push(`stop(${String(stopWine)})`)
      return Promise.resolve()
    })
  }
  const collab = {
    game: jest.fn(() => game as unknown as SteamRouterGame),
    removeDemotedNativeOrphan: jest.fn(() => {
      calls.push('removeDemotedNativeOrphan')
      return Promise.resolve()
    }),
    installBottleOrBridge: jest.fn(() => {
      calls.push('installBottleOrBridge')
      return Promise.resolve({ status: 'done' as const })
    })
  }
  const requestRustInvoke = jest.fn((channel: string, args: unknown[]) => {
    calls.push(channel)
    settled.push(args[0])
    return Promise.resolve(null)
  })
  registerSteamDownloadHandOff(
    {
      on: (channel: string, listener: Listener) => {
        listeners.set(channel, listener)
      }
    } as never,
    {
      managerDeps: () => ({}) as ManagerDeps,
      requestRustInvoke: requestRustInvoke as never
    },
    collab as unknown as HandOffCollaborators
  )
  const send = (channel: string, frame: unknown) =>
    listeners.get(channel)?.({}, frame)
  return { calls, settled, game, collab, requestRustInvoke, send }
}

/** Lets every settled promise in the listener run. */
async function flush() {
  for (let i = 0; i < 50; i++) await Promise.resolve()
}

const installFrame = (nativeOrphan: boolean) => ({
  runToken: 'dl-1',
  mode: 'install',
  element,
  answer: { route: 'bridge', forceWindowsViaBottle: true, nativeOrphan }
})

describe('downloadsBridgeRun, install mode', () => {
  it('removes a flagged orphan, installs, stops, then answers with the driver result', async () => {
    const r = rig()
    r.send('downloadsBridgeRun', installFrame(true))
    await flush()
    expect(r.calls).toEqual([
      'removeDemotedNativeOrphan',
      'installBottleOrBridge',
      'stop(false)',
      'downloads_run_settled'
    ])
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'done' } }
    ])
  })

  it('removes nothing without the flag', async () => {
    const r = rig()
    r.send('downloadsBridgeRun', installFrame(false))
    await flush()
    expect(r.collab.removeDemotedNativeOrphan).not.toHaveBeenCalled()
  })

  it('hands the driver the install arguments of the element and the route answer', async () => {
    const r = rig()
    r.send('downloadsBridgeRun', installFrame(false))
    await flush()
    expect(r.collab.installBottleOrBridge).toHaveBeenCalledWith(
      r.game,
      expect.objectContaining({
        path: '/games/its',
        sdlList: ['maps'],
        platformToInstall: 'windows',
        installLanguage: 'english'
      }),
      { route: 'bridge', forceWindowsViaBottle: true, nativeOrphan: false }
    )
  })

  it('answers error with the thrown text when the driver throws', async () => {
    const r = rig()
    r.collab.installBottleOrBridge.mockRejectedValueOnce(new Error('no engine'))
    r.send('downloadsBridgeRun', installFrame(false))
    await flush()
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'error', error: 'no engine' } }
    ])
  })

  it('still answers when the stop fails', async () => {
    const r = rig()
    r.game.stop.mockRejectedValueOnce(new Error('stop'))
    r.send('downloadsBridgeRun', installFrame(false))
    await flush()
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'done' } }
    ])
  })

  it('survives a shell that refuses the answer', async () => {
    const r = rig()
    r.requestRustInvoke.mockRejectedValueOnce(
      new Error('downloads_run_settled:unknown-token')
    )
    r.send('downloadsBridgeRun', installFrame(false))
    await flush()
    expect(r.requestRustInvoke).toHaveBeenCalledTimes(1)
  })

  it.each([
    ['no token', { ...installFrame(false), runToken: '' }],
    ['an unknown mode', { ...installFrame(false), mode: 'uninstall' }],
    ['an extra member', { ...installFrame(false), more: 1 }],
    [
      'an app name that is not an app id',
      {
        ...installFrame(false),
        element: { params: { appName: '../620', runner: 'steam' } }
      }
    ]
  ])('drops a frame with %s', async (_name, frame) => {
    const r = rig()
    r.send('downloadsBridgeRun', frame)
    await flush()
    expect(r.calls).toEqual([])
  })
})
