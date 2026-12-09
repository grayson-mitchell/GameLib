/**
 * 74-07: bridge update follow-ups. The Rust placement (steambridgePlaceShim) is replaced by a fake that
 * backs a non-shim target up to `.gamelib-orig` (the rule the Rust placement owns and its originals golden pins,
 * 95-14) and then writes shim bytes, so the handover (new genuine DLL -> .gamelib-orig, shim restored) runs on a
 * real tmp tree.
 */
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  isSteamApiDllPath,
  runBridgeUpdateFollowUps
} from '../bridgeUpdateFollowUps'
import { isGameLibShimBytes } from '../shimOriginals'
import {
  steambridgePlaceShim,
  steambridgeResolveLaunchExe
} from '../../session/bridgeShims'
import { prefetchBridgeDrmDownloads } from '../drm/drmModeLaunch'
import { resolveInstallEngineSettings } from '../../bridgeInstallDriver'
import { removePerGameBridgeBottle } from '../../bridgeBottleLifecycle'
import type { SteamGameHandle } from '../../router/steamGameHandle'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))
// The redist shim stays real: the follow-up is observed as the one scripted `steambridge_redist_install` call.
jest.mock('../../session/bridgeShims', () => ({
  ...jest.requireActual('../../session/bridgeShims'),
  steambridgeResolveLaunchExe: jest.fn(),
  steambridgePlaceShim: jest.fn()
}))
jest.mock('../bridgeVerdict', () => ({
  writeBridgeScanVerdict: jest.fn(),
  setBridgeSteamApiPrescreen: jest.fn()
}))
jest.mock('../../bridgeInstallState', () => ({
  persistBridgeDrmSignal: jest.fn(),
  reconcileBridgePrescreen: jest.fn(),
  resolveBridgeGameInstallRoot: jest.fn()
}))
jest.mock('../drm/drmModeLaunch', () => ({
  prefetchBridgeDrmDownloads: jest.fn()
}))
jest.mock('../../bridgeInstallDriver', () => ({
  resolveInstallEngineSettings: jest.fn(),
  // The real owner of the logon-permitted redist run: one call to the real adapter.
  // A plain function, not jest.fn: resetMocks would wipe a mock implementation.
  installSharedRedistsWithLogon: (game: SteamGameHandle, settings: unknown) =>
    jest
      .requireActual('../../bridgeBottleLifecycle')
      .installBridgeSharedRedists(game.deps, game.appId, settings, {
        allowLogon: true
      })
}))
jest.mock('../../bridgeBottleLifecycle', () => ({
  ...jest.requireActual('../../bridgeBottleLifecycle'),
  removePerGameBridgeBottle: jest.fn()
}))

const SHIM = Buffer.from('xxGameLibSteamBridgeShim/2xx')
// A follow-up step that failed must not mark the bridge failed: that is a call to the owner's bridge-failed op.
const requestRustInvoke = jest.fn()

function makeGame(): SteamGameHandle {
  return {
    appId: '123',
    deps: {
      paths: { userHome: '/h' },
      requestRustInvoke,
      steamLaunchRuntime: {
        drmRunners: {
          getDrmBridgeRunner: () => undefined,
          drmRunnerBinDir: () => undefined
        }
      }
    }
  } as unknown as SteamGameHandle
}

describe('isSteamApiDllPath', () => {
  it.each([
    ['Game\\Binaries\\Win64\\steam_api64.dll', true],
    ['STEAM_API.DLL', true],
    ['steam_api64.dll.gamelib-orig', false],
    ['steam_api64.dll.bak', false]
  ])('%s -> %s', (p, expected) => {
    expect(isSteamApiDllPath(p)).toBe(expected)
  })
})

describe('runBridgeUpdateFollowUps', () => {
  let root: string
  let dll: string
  let exe: string

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'bridge-followups-'))
    mkdirSync(join(root, 'game'), { recursive: true })
    dll = join(root, 'game', 'steam_api64.dll')
    exe = join(root, 'game', 'game.exe')
    writeFileSync(exe, 'exe')
    ;(steambridgeResolveLaunchExe as jest.Mock).mockResolvedValue({ exe })
    ;(steambridgePlaceShim as jest.Mock).mockImplementation(() => {
      if (!isGameLibShimBytes(readFileSync(dll))) {
        copyFileSync(dll, dll + '.gamelib-orig')
      }
      writeFileSync(dll, SHIM)
      return Promise.resolve({ status: 'placed', shimPath: dll })
    })
    ;(resolveInstallEngineSettings as jest.Mock).mockResolvedValue({
      settings: {}
    })
    requestRustInvoke.mockResolvedValue({
      status: 'settled',
      installed: [],
      failed: []
    })
    ;(prefetchBridgeDrmDownloads as jest.Mock).mockResolvedValue(undefined)
  })

  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('hands the new genuine DLL to .gamelib-orig and restores the shim', async () => {
    writeFileSync(dll, 'new genuine')
    writeFileSync(dll + '.gamelib-orig', 'old genuine')
    const report = await runBridgeUpdateFollowUps(makeGame(), {
      changedPaths: ['game/steam_api64.dll'],
      fullReconcile: false,
      bridgeBottleName: 'B'
    })
    expect(readFileSync(dll + '.gamelib-orig', 'utf8')).toBe('new genuine')
    expect(readFileSync(dll)).toEqual(SHIM)
    expect(report.shimTouched).toBe(true)
  })

  it('leaves the shim and backup byte-identical when the DLL was untouched', async () => {
    writeFileSync(dll, SHIM)
    writeFileSync(dll + '.gamelib-orig', 'old genuine')
    const report = await runBridgeUpdateFollowUps(makeGame(), {
      changedPaths: ['game/game.exe'],
      fullReconcile: false,
      bridgeBottleName: 'B'
    })
    expect(readFileSync(dll)).toEqual(SHIM)
    expect(readFileSync(dll + '.gamelib-orig', 'utf8')).toBe('old genuine')
    expect(report.shimTouched).toBe(false)
  })

  it('treats a full reconcile as shim-touched and hands over', async () => {
    writeFileSync(dll, 'new genuine')
    writeFileSync(dll + '.gamelib-orig', 'old genuine')
    const report = await runBridgeUpdateFollowUps(makeGame(), {
      changedPaths: [],
      fullReconcile: true,
      bridgeBottleName: 'B'
    })
    expect(readFileSync(dll + '.gamelib-orig', 'utf8')).toBe('new genuine')
    expect(report.shimTouched).toBe(true)
  })

  it('attempts every step when one throws and never removes the bottle', async () => {
    writeFileSync(dll, SHIM)
    ;(resolveInstallEngineSettings as jest.Mock).mockRejectedValue(
      new Error('redist boom')
    )
    const report = await runBridgeUpdateFollowUps(makeGame(), {
      changedPaths: [],
      fullReconcile: false,
      bridgeBottleName: 'B'
    })
    expect(report.errors).toHaveLength(1)
    expect(prefetchBridgeDrmDownloads).toHaveBeenCalled()
    expect(report.drmPrefetched).toBe(true)
    expect(removePerGameBridgeBottle).not.toHaveBeenCalled()
    expect(requestRustInvoke).not.toHaveBeenCalledWith(
      'steamlib_bridge_failed',
      expect.anything()
    )
  })

  it('runs the shared redists as one logon-permitted Rust call, and a refusal is no follow-up error', async () => {
    writeFileSync(dll, SHIM)
    const settings = { wineCrossoverBottle: 'B' }
    ;(resolveInstallEngineSettings as jest.Mock).mockResolvedValue({ settings })
    requestRustInvoke.mockRejectedValue(new Error('steambridge:bad-args'))
    const report = await runBridgeUpdateFollowUps(makeGame(), {
      changedPaths: [],
      fullReconcile: false,
      bridgeBottleName: 'B'
    })
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(
      'steambridge_redist_install',
      [{ appId: '123', bottleSettings: settings, allowLogon: true }]
    )
    expect(report.redistRan).toBe(true)
    expect(report.errors).toHaveLength(0)
  })

  it('records an error and skips the shim when no launch exe resolves', async () => {
    ;(steambridgeResolveLaunchExe as jest.Mock).mockResolvedValue({ exe: null })
    const report = await runBridgeUpdateFollowUps(makeGame(), {
      changedPaths: [],
      fullReconcile: false,
      bridgeBottleName: 'B'
    })
    expect(report.exePath).toBeNull()
    expect(steambridgePlaceShim).not.toHaveBeenCalled()
    expect(report.errors.length).toBeGreaterThan(0)
  })
})
