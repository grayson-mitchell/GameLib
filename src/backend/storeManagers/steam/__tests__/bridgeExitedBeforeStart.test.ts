import { reportExitedBeforeStartIfDue } from '../gameBridgeWineLaunch'
import type { SteamGameHandle } from '../router/steamGameHandle'

type Facts = Parameters<typeof reportExitedBeforeStartIfDue>[1]

function fakeHandle() {
  const show = jest.fn()
  const sendFrontendMessage = jest.fn().mockReturnValue(true)
  const handle = {
    appId: '1297900',
    getGameInfo: () => ({ title: 'Gothic 1 Remake' }),
    deps: {
      notifications: { show },
      appState: {
        raiseMainWindow: jest.fn(),
        raiseMainWindowForInAppDialog: jest.fn()
      },
      dialogs: {
        displayAcks: { newId: () => 'ack-1', track: jest.fn() }
      },
      sendFrontendMessage
    }
  } as unknown as SteamGameHandle
  return { handle, show, sendFrontendMessage }
}

const fastExit: Facts = {
  reason: 'launcher-exited-before-match',
  endedOnItsOwn: true,
  deadlineFired: false,
  wrapperCode: 1,
  directEarlyExitReported: false
}

describe('reportExitedBeforeStartIfDue (261206-cqj)', () => {
  it("Gothic shape, wine client exited 1 before any match: shows the didn't-start notice once", () => {
    const { handle, show, sendFrontendMessage } = fakeHandle()
    expect(reportExitedBeforeStartIfDue(handle, fastExit)).toBe(true)
    expect(show).toHaveBeenCalledTimes(1)
    expect(show.mock.calls[0][0]).toEqual({
      title: 'gamelib:steam.engine.didntStart.title',
      body: 'gamelib:steam.engine.exitedBeforeStart'
    })
    expect(sendFrontendMessage).toHaveBeenCalledTimes(1)
    const [channel, , , type] = sendFrontendMessage.mock.calls[0]
    expect(channel).toBe('showDialog')
    expect(type).toBe('MESSAGE')
  })

  it('wine client killed by a signal (no numeric code): still shows the notice', () => {
    const { handle, show, sendFrontendMessage } = fakeHandle()
    expect(
      reportExitedBeforeStartIfDue(handle, {
        ...fastExit,
        wrapperCode: undefined
      })
    ).toBe(true)
    expect(show).toHaveBeenCalledTimes(1)
    expect(sendFrontendMessage).toHaveBeenCalledTimes(1)
  })

  it.each<[string, Partial<Facts>]>([
    [
      'the game ran and then quit (game-gone): no notice',
      { reason: 'game-gone' }
    ],
    [
      'the monitor gave up listing processes (ps-unavailable): no notice',
      { reason: 'ps-unavailable' }
    ],
    [
      'user pressed Stop during Launching, a superseding launch or a wine spawn rejection (record cleared first): no notice',
      { endedOnItsOwn: false }
    ],
    [
      'the launch deadline fired (its own dialog already shows): no notice',
      { deadlineFired: true }
    ],
    [
      'launcher exited 0, a hand-off the monitor cannot see: no notice',
      { wrapperCode: 0 }
    ],
    [
      'launch without Steam already pushed its needs-Steam notice: no second notice',
      { directEarlyExitReported: true }
    ]
  ])('%s', (_name, override) => {
    const { handle, show, sendFrontendMessage } = fakeHandle()
    expect(
      reportExitedBeforeStartIfDue(handle, { ...fastExit, ...override })
    ).toBe(false)
    expect(show).not.toHaveBeenCalled()
    expect(sendFrontendMessage).not.toHaveBeenCalled()
  })
})
