/**
 * `installBottleOrBridge` since 96.3-13: the bridge arm alone. The bottled depot install, the notice, the setup request
 * and the CrossOver probe are Rust's (`install_route.rs`); this half runs `installBridgeGame` and, for a forced install
 * that finished, the forced mark.
 */
import * as logger from 'backend/logger'
import * as bridgeInstallDriver from '../bridgeInstallDriver'
import * as gameSessionState from '../gameSessionState'
import { installBottleOrBridge } from '../bottleInstallRoute'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP = '70'
const GAME = { appId: APP, deps: { tag: 'deps' } } as unknown as SteamGameHandle

let installBridgeGame: jest.SpyInstance
let markForcedWindowsViaBottle: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  installBridgeGame = jest.spyOn(bridgeInstallDriver, 'installBridgeGame')
  markForcedWindowsViaBottle = jest
    .spyOn(gameSessionState, 'markForcedWindowsViaBottle')
    .mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('installBottleOrBridge', () => {
  it('runs the bridge install with the renderer args and answers its result', async () => {
    const result = { status: 'done' as const }
    installBridgeGame.mockResolvedValue(result)
    const args = { path: '/x' } as never
    await expect(
      installBottleOrBridge(GAME, args, {
        route: 'bridge',
        forceWindowsViaBottle: false
      })
    ).resolves.toBe(result)
    expect(installBridgeGame).toHaveBeenCalledWith(GAME, args)
    expect(markForcedWindowsViaBottle).not.toHaveBeenCalled()
  })

  it('marks a forced install that finished', async () => {
    installBridgeGame.mockResolvedValue({ status: 'done' })
    await installBottleOrBridge(GAME, {} as never, {
      route: 'bridge',
      forceWindowsViaBottle: true
    })
    expect(markForcedWindowsViaBottle).toHaveBeenCalledWith(GAME.deps, APP)
  })

  it.each([
    { status: 'error', error: 'x' },
    { status: 'abort' },
    { status: 'done', deferredToSetup: true }
  ])('does not mark a forced install that ended as %j', async (result) => {
    installBridgeGame.mockResolvedValue(result)
    await installBottleOrBridge(GAME, {} as never, {
      route: 'bridge',
      forceWindowsViaBottle: true
    })
    expect(markForcedWindowsViaBottle).not.toHaveBeenCalled()
  })
})
