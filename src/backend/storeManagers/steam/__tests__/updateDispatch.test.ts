/** Phase 74 plan 10: SteamGame.update() dispatch by install kind. */
import SteamGame from '../games'
import { updateBridgeGame } from '../updateBridge'
import { findBridgeInstallBottle } from '../bridgeBottle'
import { readAcfUpdateState } from '../library/acfUpdateState'
import { createTestSteamInstallRuntime } from 'backend/testUtils/testSteamInstallRuntime'
import { createSteamLibraryState } from '../state'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))
jest.mock('i18next', () => ({
  __esModule: true,
  default: { t: (_k: string, d: string) => d }
}))
jest.mock('../updateBridge', () => ({ updateBridgeGame: jest.fn() }))
jest.mock('../library/acfUpdateState', () => ({
  readAcfUpdateState: jest.fn()
}))
jest.mock('../bridgeBottle', () => ({
  ...jest.requireActual('../bridgeBottle'),
  findBridgeInstallBottle: jest.fn()
}))

const note = jest.fn()
// 90.1-22: a Steam-registered update is Rust's (steaminstall_update_native); this records each call and answers done.
const nativeUpdates: unknown[] = []
const self = {
  appId: '12345',
  deps: {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      if (channel === 'steaminstall_update_native') nativeUpdates.push(args[0])
      return Promise.resolve({ status: 'done' })
    },
    config: { getSettings: () => ({}) },
    paths: {},
    steamInstallRuntime: createTestSteamInstallRuntime(),
    steamSession: {
      authTrigger: { noteSteamAuthTrigger: note },
      libraryState: createSteamLibraryState()
    }
  }
}
const run = (o?: { unattended?: boolean; steamOptInDlc?: string[] }) =>
  SteamGame.prototype.update.call(self as never, o)

describe('SteamGame.update dispatch', () => {
  beforeEach(() => {
    jest.mocked(updateBridgeGame).mockResolvedValue({ status: 'done' })
    nativeUpdates.length = 0
    jest.mocked(findBridgeInstallBottle).mockReturnValue(null)
    jest.mocked(readAcfUpdateState).mockResolvedValue(null)
  })

  beforeEach(() => note.mockClear())

  it('bridge install goes to updateBridgeGame', async () => {
    jest.mocked(findBridgeInstallBottle).mockReturnValue('b')
    await run()
    expect(note).toHaveBeenCalledWith('user-install')
    expect(updateBridgeGame).toHaveBeenCalledWith(self)
    expect(nativeUpdates).toEqual([])
  })

  it('registered install goes to Steam and never runs the delta', async () => {
    jest.mocked(readAcfUpdateState).mockResolvedValue({ buildid: '1' } as never)
    await run()
    expect(nativeUpdates).toEqual([
      { appId: '12345', experimentalInstallApp: false }
    ])
    expect(updateBridgeGame).not.toHaveBeenCalled()
  })

  it('neither kind is a clear error', async () => {
    expect(await run()).toMatchObject({ status: 'error' })
    expect(note).toHaveBeenCalledWith('user-install')
    expect(updateBridgeGame).not.toHaveBeenCalled()
    expect(nativeUpdates).toEqual([])
  })

  it('261122-rgi: steamOptInDlc on a bridge install calls updateBridgeGame with the digit-only ids', async () => {
    jest.mocked(findBridgeInstallBottle).mockReturnValue('b')
    await run({ steamOptInDlc: ['313250', 'x1', '../2'] })
    expect(note).toHaveBeenCalledWith('user-install')
    expect(updateBridgeGame).toHaveBeenCalledWith(self, {
      optInDlc: new Set(['313250'])
    })
  })

  it('261122-rgi: an empty steamOptInDlc is still an opt-in change (switch the last DLC off)', async () => {
    jest.mocked(findBridgeInstallBottle).mockReturnValue('b')
    await run({ steamOptInDlc: [] })
    expect(updateBridgeGame).toHaveBeenCalledWith(self, { optInDlc: new Set() })
  })

  it('261122-rgi: steamOptInDlc on a non-bridge install is an error and starts nothing', async () => {
    jest.mocked(readAcfUpdateState).mockResolvedValue({ buildid: '1' } as never)
    expect(await run({ steamOptInDlc: ['313250'] })).toMatchObject({
      status: 'error'
    })
    expect(updateBridgeGame).not.toHaveBeenCalled()
    expect(nativeUpdates).toEqual([])
  })

  it('unattended bridge update skips the auth trigger and passes the flag', async () => {
    jest.mocked(findBridgeInstallBottle).mockReturnValue('b')
    await run({ unattended: true })
    expect(note).not.toHaveBeenCalled()
    expect(updateBridgeGame).toHaveBeenCalledWith(self, { unattended: true })
  })

  it('unattended bridge update records the attempt marker; an attended one clears it', async () => {
    jest.mocked(findBridgeInstallBottle).mockReturnValue('b')
    const attempts = self.deps.steamInstallRuntime.autoUpdateAttempts
    await run({ unattended: true })
    expect(attempts.has('12345')).toBe(true)
    await run()
    expect(attempts.has('12345')).toBe(false)
  })

  it('unattended registered update aborts and never calls Steam (D-02)', async () => {
    jest.mocked(readAcfUpdateState).mockResolvedValue({ buildid: '1' } as never)
    expect(await run({ unattended: true })).toEqual({ status: 'abort' })
    expect(note).not.toHaveBeenCalled()
    expect(nativeUpdates).toEqual([])
  })
})
