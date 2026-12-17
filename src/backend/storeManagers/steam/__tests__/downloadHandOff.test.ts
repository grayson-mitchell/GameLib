jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: {}
}))
jest.mock('../router/steamRouter', () => ({ SteamRouterGame: class {} }))
jest.mock('../bridgeMaintenanceDriver', () => ({
  driveBridgeUpdate: jest.fn()
}))
jest.mock('../autoUpdateAttempts', () => ({
  clearAutoUpdateAttempt: jest.fn()
}))
jest.mock('../bottleInstallRoute', () => ({
  installBottleOrBridge: jest.fn(),
  removeDemotedNativeOrphan: jest.fn(),
  settleInstallAnswer: jest.fn()
}))

import type { InstallResult } from 'common/types/game_manager'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamRouterGame } from '../router/steamRouter'
import {
  registerSteamDownloadHandOff,
  reportDownloadRunSettled,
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
  const controllers = new Map<string, AbortController>()
  const aborts = {
    call: jest.fn((id: string) => {
      calls.push(`abort ${id}`)
      controllers.get(id)?.abort()
    }),
    getSignal: jest.fn((id: string) => controllers.get(id)?.signal)
  }
  const game = {
    appId: '620',
    deps: {},
    install: jest.fn((): Promise<InstallResult> => {
      calls.push('game.install')
      return Promise.resolve({ status: 'done' })
    }),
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
    installBottleOrBridge: jest.fn((): Promise<InstallResult> => {
      calls.push('installBottleOrBridge')
      return Promise.resolve({ status: 'done' })
    }),
    settleInstallAnswer: jest.fn(
      (
        _game: unknown,
        answer: { result: InstallResult; nativeOrphan: boolean }
      ): Promise<InstallResult> => {
        calls.push('settleInstallAnswer')
        return Promise.resolve(answer.result)
      }
    ),
    driveBridgeUpdate: jest.fn((): Promise<InstallResult> => {
      calls.push('driveBridgeUpdate')
      return Promise.resolve({ status: 'done' })
    }),
    clearAutoUpdateAttempt: jest.fn(() => {
      calls.push('clearAutoUpdateAttempt')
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
      managerDeps: () => ({ aborts }) as unknown as ManagerDeps,
      requestRustInvoke: requestRustInvoke as never
    },
    collab as unknown as HandOffCollaborators
  )
  const send = (channel: string, frame: unknown) =>
    listeners.get(channel)?.({}, frame)
  return {
    calls,
    settled,
    game,
    collab,
    aborts,
    controllers,
    requestRustInvoke,
    send
  }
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

const runFrame = (mode: string, answer: unknown) => ({
  runToken: 'dl-1',
  mode,
  element,
  answer
})

describe('downloadsBridgeRun, router mode', () => {
  it('runs the whole router install and stops nothing after one that finished', async () => {
    const r = rig()
    r.send('downloadsBridgeRun', runFrame('router', null))
    await flush()
    expect(r.calls).toEqual(['game.install', 'downloads_run_settled'])
    expect(r.game.install).toHaveBeenCalledWith(
      expect.objectContaining({ path: '/games/its' })
    )
  })

  it('stops after one that failed', async () => {
    const r = rig()
    r.game.install.mockResolvedValueOnce({ status: 'error', error: 'no' })
    r.send('downloadsBridgeRun', runFrame('router', null))
    await flush()
    expect(r.calls).toEqual(['stop(false)', 'downloads_run_settled'])
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'error', error: 'no' } }
    ])
  })
})

describe('downloadsBridgeRun, update mode', () => {
  it('clears the auto-update marker before an attended update', async () => {
    const r = rig()
    r.send(
      'downloadsBridgeRun',
      runFrame('update', { unattended: false, optInDlc: ['730'] })
    )
    await flush()
    expect(r.calls).toEqual([
      'clearAutoUpdateAttempt',
      'driveBridgeUpdate',
      'downloads_run_settled'
    ])
    expect(r.collab.driveBridgeUpdate).toHaveBeenCalledWith(r.game, {
      unattended: false,
      optInDlc: ['730']
    })
  })

  it('leaves the marker alone for an unattended update', async () => {
    const r = rig()
    r.send(
      'downloadsBridgeRun',
      runFrame('update', { unattended: true, optInDlc: null })
    )
    await flush()
    expect(r.collab.clearAutoUpdateAttempt).not.toHaveBeenCalled()
  })

  it('does not stop a game after an update that failed uncancelled', async () => {
    const r = rig()
    r.collab.driveBridgeUpdate.mockResolvedValueOnce({
      status: 'error',
      error: 'game running'
    })
    r.send(
      'downloadsBridgeRun',
      runFrame('update', { unattended: true, optInDlc: null })
    )
    await flush()
    expect(r.game.stop).not.toHaveBeenCalled()
  })
})

describe('downloadsBridgeRun, settle mode', () => {
  it('settles the finished install and answers its own result', async () => {
    const r = rig()
    r.send(
      'downloadsBridgeRun',
      runFrame('settle', {
        result: { status: 'done', handedOffToSteam: true }
      })
    )
    await flush()
    expect(r.calls).toEqual(['settleInstallAnswer', 'downloads_run_settled'])
    expect(r.collab.settleInstallAnswer).toHaveBeenCalledWith(r.game, {
      result: { status: 'done', handedOffToSteam: true },
      nativeOrphan: true
    })
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'done', handedOffToSteam: true } }
    ])
  })

  it('keeps the timedOut member of a failed install and stops', async () => {
    const r = rig()
    r.send(
      'downloadsBridgeRun',
      runFrame('settle', { result: { status: 'error', timedOut: true } })
    )
    await flush()
    expect(r.calls).toEqual([
      'settleInstallAnswer',
      'stop(false)',
      'downloads_run_settled'
    ])
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'error', timedOut: true } }
    ])
  })
})

describe('downloadsBridgeCancel', () => {
  /** An update run whose driver does not end until the test ends it. */
  function running() {
    const r = rig()
    let end: (result: InstallResult) => void = () => undefined
    r.collab.driveBridgeUpdate.mockImplementationOnce(
      () =>
        new Promise<InstallResult>((resolve) => {
          end = resolve
        })
    )
    r.controllers.set('620', new AbortController())
    r.send(
      'downloadsBridgeRun',
      runFrame('update', { unattended: true, optInDlc: null })
    )
    return { ...r, end: (result: InstallResult) => end(result) }
  }

  afterEach(() => {
    jest.useRealTimers()
  })

  it('aborts the registered controller, stops, and answers abort', async () => {
    const r = running()
    await flush()
    r.send('downloadsBridgeCancel', { runToken: 'dl-1' })
    expect(r.controllers.get('620')?.signal.aborted).toBe(true)
    r.end({ status: 'error', error: 'interrupted' })
    await flush()
    expect(r.calls).toEqual([
      'abort 620',
      'stop(false)',
      'downloads_run_settled'
    ])
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'abort' } }
    ])
  })

  it('keeps a done that beat the cancel', async () => {
    const r = running()
    await flush()
    r.send('downloadsBridgeCancel', { runToken: 'dl-1' })
    r.end({ status: 'done' })
    await flush()
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'done' } }
    ])
  })

  it('aborts a controller the driver registers after the cancel, until the run ends', async () => {
    jest.useFakeTimers()
    const r = running()
    await flush()
    r.controllers.clear()
    r.send('downloadsBridgeCancel', { runToken: 'dl-1' })
    const late = new AbortController()
    r.controllers.set('620', late)
    jest.advanceTimersByTime(250)
    expect(late.signal.aborted).toBe(true)

    r.end({ status: 'abort' })
    await flush()
    expect(jest.getTimerCount()).toBe(0)
  })

  it('does not call the installer of a run cancelled during its orphan removal', async () => {
    const r = rig()
    let removed: () => void = () => undefined
    r.collab.removeDemotedNativeOrphan.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          removed = resolve
        })
    )
    r.send('downloadsBridgeRun', installFrame(true))
    await flush()
    r.send('downloadsBridgeCancel', { runToken: 'dl-1' })
    removed()
    await flush()
    expect(r.collab.installBottleOrBridge).not.toHaveBeenCalled()
    expect(r.settled).toEqual([
      { runToken: 'dl-1', result: { status: 'abort' } }
    ])
  })

  it.each([
    ['another run', { runToken: 'dl-9' }],
    ['a frame that fails its schema', { runToken: 'dl-1', more: 1 }]
  ])('aborts nothing for %s', async (_name, frame) => {
    const r = running()
    await flush()
    r.send('downloadsBridgeCancel', frame)
    expect(r.aborts.call).not.toHaveBeenCalled()
    r.end({ status: 'done' })
    await flush()
  })
})

describe('reportDownloadRunSettled', () => {
  it('sends the token and the result in one call, and survives a refusal', async () => {
    const requestRustInvoke = jest.fn(() =>
      Promise.reject(new Error('downloads_run_settled:unknown-token'))
    )
    await reportDownloadRunSettled({ requestRustInvoke } as never, 'dl-7', {
      status: 'abort'
    })
    expect(requestRustInvoke.mock.calls).toEqual([
      [
        'downloads_run_settled',
        [{ runToken: 'dl-7', result: { status: 'abort' } }]
      ]
    ])
  })
})
