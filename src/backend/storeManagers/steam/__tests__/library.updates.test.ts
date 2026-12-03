/**
 * Phase 74 plan 05: Steam listUpdateableGames / listAutoUpdateableGames read one detection pass. 90.1-25: the pass is
 * Rust's (`steaminstall_detect_updates`); the specs script what it answers and read what the manager sent.
 */
import SteamLibraryManager from '../library'
import { getLastKnownSteamUpdateState } from '../mirror/updateShims'
import { logInfo, logWarning } from 'backend/logger'
import { createTestSteamInstallRuntime } from 'backend/testUtils/testSteamInstallRuntime'
import { noteAutoUpdateAttempt } from '../autoUpdateAttempts'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))
jest.mock('../mirror/updateShims', () => ({
  ...jest.requireActual('../mirror/updateShims'),
  getLastKnownSteamUpdateState: jest.fn()
}))
jest.mock('../games', () => ({ __esModule: true, default: jest.fn() }))
jest.mock('../library/acfState', () => ({ scanDownloadingAppIds: jest.fn() }))
jest.mock('../session/refreshShim', () => ({ refreshThroughRust: jest.fn() }))
jest.mock('../../../dialog/dialog', () => ({ notify: jest.fn() }))

/**
 * The rustInvoke transport: `detect` answers `steaminstall_detect_updates` with the argument the manager sent; any other
 * channel rejects. A plain function, not a `jest.fn(impl)`: `resetMocks` would wipe the implementation.
 */
const detect = jest.fn()
const requestRustInvoke = (channel: string, args: unknown[]) =>
  channel === 'steaminstall_detect_updates'
    ? Promise.resolve().then(() => detect(args[0]) as unknown)
    : Promise.reject(new Error(`unscripted ${channel}`))

function st(appId: string, kind: string, state: string, targetBuild = '9') {
  return {
    appId,
    kind,
    state,
    installedBuild: '1',
    targetBuild,
    branch: 'public',
    checkedAt: 1
  }
}

function makeLib() {
  return new SteamLibraryManager({
    steamInstallRuntime: createTestSteamInstallRuntime(),
    requestRustInvoke
  } as never)
}

describe('Steam update listing', () => {
  beforeEach(() => {
    detect.mockReset()
    jest.mocked(logInfo).mockClear()
    detect.mockResolvedValue([
      st('30', 'registered', 'stale'),
      st('20', 'bridge', 'stale'),
      st('10', 'bridge', 'stale'),
      st('40', 'bridge', 'unknown'),
      st('50', 'registered', 'current')
    ])
  })

  it('lists stale appIds of both kinds, sorted, excluding unknown/current', async () => {
    expect(await makeLib().listUpdateableGames()).toEqual(['10', '20', '30'])
    // One whole-library pass: the shim's default `{}`.
    expect(detect).toHaveBeenCalledWith({})
  })

  it('a malformed reply (one bad state) is no states, as a refused pass was', async () => {
    detect.mockResolvedValue([st('10', 'bridge', 'stale'), { appId: '20' }])
    const lib = makeLib()
    expect(await lib.listUpdateableGames()).toEqual([])
    expect(await lib.listAutoUpdateableGames()).toEqual([])
  })

  it('auto list holds only stale bridge appIds', async () => {
    expect(await makeLib().listAutoUpdateableGames()).toEqual(['10', '20'])
    expect(logInfo).toHaveBeenCalledWith(
      'Steam: auto-update candidates=2',
      expect.anything()
    )
  })

  it('returns [] and warns when detection throws', async () => {
    detect.mockRejectedValue(new Error('boom'))
    const lib = makeLib()
    expect(await lib.listUpdateableGames()).toEqual([])
    expect(await lib.listAutoUpdateableGames()).toEqual([])
    expect(logWarning).toHaveBeenCalled()
    expect(logInfo).not.toHaveBeenCalledWith(
      expect.stringContaining('auto-update candidates='),
      expect.anything()
    )
  })

  it('one refresh (badge list then auto list) detects once', async () => {
    const lib = makeLib()
    await lib.listUpdateableGames()
    await lib.listAutoUpdateableGames()
    expect(detect).toHaveBeenCalledTimes(1)
  })

  it('auto list alone still detects, and the hand-off is one-shot', async () => {
    const lib = makeLib()
    await lib.listAutoUpdateableGames()
    expect(detect).toHaveBeenCalledTimes(1)
    await lib.listAutoUpdateableGames()
    expect(detect).toHaveBeenCalledTimes(2)
  })

  it('auto list drops an app already attempted for its build, not a newer one', async () => {
    const lib = makeLib()
    const deps = (lib as unknown as { deps: never }).deps
    jest
      .mocked(getLastKnownSteamUpdateState)
      .mockReturnValue({ targetBuild: '9' } as never)
    noteAutoUpdateAttempt(deps, '10')
    expect(await lib.listAutoUpdateableGames()).toEqual(['20'])
    detect.mockResolvedValue([st('10', 'bridge', 'stale', '10')])
    expect(await lib.listAutoUpdateableGames()).toEqual(['10'])
  })
})
