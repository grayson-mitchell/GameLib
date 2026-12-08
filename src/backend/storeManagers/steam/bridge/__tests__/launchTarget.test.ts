/**
 * Unit tests for resolveBridgeLaunchWorkingDir, what is left of launchTarget.ts after Phase 95 (95-13): the launch-exe
 * resolver moved to Rust (`steambridge_resolve_launch_exe`, replayed by `golden_launch_exe`), so only the working-dir
 * read the bridge Wine launch (`gameBridgeWineLaunch.ts`, Phase 96) still imports is exercised here.
 *
 * Mock strategy follows installLocation.test.ts's established precedent:
 *  - backend/logger factory mock (prevents transitive fs-extra native crash)
 *  - ../../bottle factory-mocked -- getBridgeBottleSettings/getBottleSteamappsDir only, avoiding bottle.ts's heavy
 *    backend/config transitive chain
 */
import { join } from 'node:path'
import { logWarning } from 'backend/logger'
import { resolveBridgeLaunchWorkingDir } from '../launchTarget'
import { readBridgeVerdict } from '../bridgeVerdict'
import { getBottleSteamappsDir } from '../../bottle'
import { getBridgeBottleSettings } from '../../bridgeBottle'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: {
    Steam: 'Steam',
    Backend: 'Backend'
  }
}))

// bridgeVerdict is mocked, so the store slice is never read.
const DEPS = {
  paths: { userHome: '/test-home' },
  stores: {}
} as never

jest.mock('../bridgeVerdict', () => ({
  readBridgeVerdict: jest.fn()
}))

jest.mock('../../bottle', () => ({
  getBottleSteamappsDir: jest.fn()
}))
jest.mock('../../bridgeBottle', () => ({
  getBridgeBottleSettings: jest.fn()
}))

const BRIDGE_STEAMAPPS_DIR = '/mock/bridge/bottle/steamapps'

describe('resolveBridgeLaunchWorkingDir (Grim Dawn x64/ cwd regression)', () => {
  const GD_ID = '219990'
  const GD_ROOT = join(BRIDGE_STEAMAPPS_DIR, 'common', 'Grim Dawn')

  beforeEach(() => {
    jest.mocked(readBridgeVerdict).mockReset()
    jest.mocked(logWarning).mockClear()
    jest.mocked(getBridgeBottleSettings).mockReturnValue({
      wineCrossoverBottle: 'GameLibSteamBridge'
    } as never)
    jest.mocked(getBottleSteamappsDir).mockReturnValue(BRIDGE_STEAMAPPS_DIR)
  })

  it('defaults to the install root, not the exe dir, when the launch entry has no workingdir', () => {
    jest.mocked(readBridgeVerdict).mockReturnValue({
      launchTarget: { executable: 'x64/Grim Dawn.exe', installdir: 'Grim Dawn' }
    })

    expect(resolveBridgeLaunchWorkingDir(DEPS, GD_ID)).toBe(GD_ROOT)
  })

  it('honours a workingdir relative to the install root', () => {
    jest.mocked(readBridgeVerdict).mockReturnValue({
      launchTarget: {
        executable: 'x64/Grim Dawn.exe',
        installdir: 'Grim Dawn',
        workingdir: 'x64'
      }
    })

    expect(resolveBridgeLaunchWorkingDir(DEPS, GD_ID)).toBe(
      join(GD_ROOT, 'x64')
    )
  })

  it('falls back to the install root for an escaping workingdir', () => {
    jest.mocked(readBridgeVerdict).mockReturnValue({
      launchTarget: {
        executable: 'x64/Grim Dawn.exe',
        installdir: 'Grim Dawn',
        workingdir: '..\\..\\elsewhere'
      }
    })

    expect(resolveBridgeLaunchWorkingDir(DEPS, GD_ID)).toBe(GD_ROOT)
    expect(logWarning).toHaveBeenCalled()
  })

  it('returns undefined with no stored target, or for a non-numeric appId', () => {
    jest.mocked(readBridgeVerdict).mockReturnValue(undefined)

    expect(resolveBridgeLaunchWorkingDir(DEPS, GD_ID)).toBeUndefined()
    expect(resolveBridgeLaunchWorkingDir(DEPS, '../x')).toBeUndefined()
  })

  // containWorkingDir is module-private now (95-13); its cases run through the working-dir read, where an unsafe value
  // falls back to the install root and a safe one resolves under it.
  it.each([
    ['/etc', GD_ROOT],
    ['C:\\Windows', GD_ROOT],
    ['a/../../b', GD_ROOT],
    ['a\0b', GD_ROOT],
    ['', GD_ROOT],
    ['bin\\win64', join(GD_ROOT, 'bin', 'win64')],
    ['bin/win64', join(GD_ROOT, 'bin', 'win64')]
  ])('contains the launch entry workingdir %j', (workingdir, expected) => {
    jest.mocked(readBridgeVerdict).mockReturnValue({
      launchTarget: {
        executable: 'x64/Grim Dawn.exe',
        installdir: 'Grim Dawn',
        workingdir
      }
    })

    expect(resolveBridgeLaunchWorkingDir(DEPS, GD_ID)).toBe(expected)
  })
})
