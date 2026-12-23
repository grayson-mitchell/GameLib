/**
 * quick 261223-ujg: the one-shot resume of the install that Setup deferred. The payload fed to the
 * store is the literal one the Rust test `install_route_setup_frame_carries_the_install_to_resume`
 * asserts, so the two halves are proven against one shape.
 */
import 'frontend/testUtils/tauriWindow'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import type { GameInfo } from 'common/types'
import {
  handleSteamBottleSetupRequiredSignal,
  useSteamBottleSetup
} from '../SteamBottleSetup'
import { handleSteamBottleProvisioned } from '../steamBottleResume'

// The real `installSteamGame` and failure handler run; only the `window.api` boundary is faked.
const install = jest.fn<Promise<unknown>, unknown[]>()

const FRAME = {
  appName: '200510',
  resumeInstall: { forceWindowsViaBottle: true, optInDlc: ['71', '72'] }
}
const INFO = { app_name: '200510' } as unknown as GameInfo

const getGameInfo = jest.fn<Promise<GameInfo | null>, unknown[]>()
const logInfo = jest.fn()
const logError = jest.fn()

const flush = () => new Promise((resolve) => setImmediate(resolve))

const openProvisioning = (
  frame: Parameters<typeof handleSteamBottleSetupRequiredSignal>[1]
) => {
  handleSteamBottleSetupRequiredSignal({} as IpcRendererEvent, frame)
  useSteamBottleSetup.getState().setPhase('provisioning')
}

beforeEach(() => {
  jest.clearAllMocks()
  getGameInfo.mockResolvedValue(INFO)
  install.mockResolvedValue(undefined)
  ;(window as unknown as { api: unknown }).api = {
    getGameInfo,
    install,
    logInfo,
    logError
  }
})

afterEach(() => {
  useSteamBottleSetup.getState().close()
})

describe('handleSteamBottleProvisioned', () => {
  it('re-dispatches the deferred install with its override and DLC list, exactly once', async () => {
    openProvisioning(FRAME)

    handleSteamBottleProvisioned()
    await flush()

    expect(useSteamBottleSetup.getState().phase).toBe('ready')
    expect(getGameInfo).toHaveBeenCalledWith('200510', 'steam')
    expect(install).toHaveBeenCalledTimes(1)
    expect(install).toHaveBeenCalledWith(
      expect.objectContaining({
        appName: '200510',
        runner: 'steam',
        gameInfo: INFO,
        path: '',
        steamForceWindowsViaBottle: true,
        steamOptInDlc: ['71', '72']
      })
    )

    handleSteamBottleProvisioned()
    await flush()
    expect(install).toHaveBeenCalledTimes(1)
    expect(getGameInfo).toHaveBeenCalledTimes(1)
  })

  it('with no resumeInstall it marks ready and installs nothing', async () => {
    openProvisioning({ appName: '200510' })

    handleSteamBottleProvisioned()
    await flush()

    expect(useSteamBottleSetup.getState().phase).toBe('ready')
    expect(install).not.toHaveBeenCalled()
    expect(getGameInfo).not.toHaveBeenCalled()
  })

  it('a store closed before the call dispatches nothing and changes nothing', async () => {
    openProvisioning(FRAME)
    useSteamBottleSetup.getState().close()

    handleSteamBottleProvisioned()
    await flush()

    expect(useSteamBottleSetup.getState().phase).toBe('consent')
    expect(install).not.toHaveBeenCalled()
  })

  it('logs only the appId when it resumes', async () => {
    openProvisioning(FRAME)

    handleSteamBottleProvisioned()
    await flush()

    expect(logInfo).toHaveBeenCalledTimes(1)
    const line = String(logInfo.mock.calls[0]?.[0])
    expect(line).toContain('200510')
    expect(line).not.toContain('71')
  })

  it('missing game info reaches the dispatch-failure handler, not an unhandled rejection', async () => {
    getGameInfo.mockResolvedValue(null)
    openProvisioning(FRAME)

    handleSteamBottleProvisioned()
    await flush()

    expect(install).not.toHaveBeenCalled()
    expect(logError).toHaveBeenCalledTimes(1)
    expect(String(logError.mock.calls[0]?.[0])).toContain(
      'the install dispatch REJECTED for appName "200510"'
    )
  })

  it('a rejected install dispatch reaches the dispatch-failure handler', async () => {
    install.mockRejectedValue(new Error('refused'))
    openProvisioning(FRAME)

    handleSteamBottleProvisioned()
    await flush()

    expect(logError).toHaveBeenCalledTimes(1)
    expect(String(logError.mock.calls[0]?.[0])).toContain(
      'the install dispatch REJECTED for appName "200510"'
    )
  })
})
