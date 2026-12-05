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
})
