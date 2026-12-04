/**
 * The bridge arm of the "Launch without Steam" verdict (ruling 6, 90.2-16): `computeBridge` and the probes only it reads
 * (the bridge launch exe, its SteamStub/CEG DRM, its steam_api imports and its runtime-loaded steam_api DLLs), moved
 * unchanged out of `directLaunch/directLaunchVerdict.ts` and `directLaunch/directLaunchProbes.ts`. 90.2 ports only the
 * Mac-native arm to Rust (90.2-12), which answers a bridge install with a hand-off; this file stays the bridge's answer
 * until Phase 97 ports the bridge DRM slice. Everything here only READS (DRM boundary).
 */
import { dirname } from 'node:path'
import { getBottleDir } from 'backend/enginewine/twin'
import type { SteamDirectLaunchWarning } from 'common/types/steam'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { getBridgeBottleSettings } from '../bridgeBottle'
import { resolveBridgeGameInstallRoot } from '../bridgeInstallState'
import { resolveBridgeLaunchExe } from './launchTarget'
import { scanSteamApiImports } from './importScan'
import { detectLaunchDrmWrapper } from './drm/drmScanExe'
import { detectExeSteamDrm } from './shimDrmWrapper'
import {
  findRuntimeLoadedSteamApiDlls,
  findUnrealLayout,
  resolveWalkRoot
} from './bridgeScan'
import { isGameLibShimBytes } from './shimOriginals'
import {
  splitLaunchArguments,
  type DirectLaunchVerdict,
  type LaunchEntry
} from '../directLaunch/directLaunchVerdict'

/** The probes the bridge arm reads: the shared known-fix and launch-entry reads, and the bridge-only PE probes. */
export interface DirectLaunchBridgeProbes {
  knownFixCeg(): boolean
  readLaunchEntry(os: 'macos' | 'windows'): Promise<LaunchEntry | undefined>
  // bridge
  resolveBridgeExe(): Promise<string | undefined>
  peDrm(exePath: string): Promise<'steamstub' | 'ceg' | 'none' | undefined>
  peImports(exePath: string): Promise<'none' | 'steam-api' | 'error'>
  peSteamApiDlls(exePath: string): Promise<number>
}

// The one unavailable reason the bridge arm answers (directLaunchVerdict.ts's `no`, narrowed).
const no = (reason: 'steam-drm'): DirectLaunchVerdict => ({
  applies: false,
  reason
})

export async function computeBridge(
  probes: DirectLaunchBridgeProbes
): Promise<DirectLaunchVerdict> {
  if (probes.knownFixCeg()) return no('steam-drm')
  const entry = await probes.readLaunchEntry('windows')
  const launch = { args: splitLaunchArguments(entry?.arguments ?? '') }
  const yes = (warning: SteamDirectLaunchWarning): DirectLaunchVerdict => ({
    applies: true,
    kind: 'bridge',
    warning,
    launch
  })
  const exe = await probes.resolveBridgeExe()
  if (!exe) return yes('unknown')
  const drm = await probes.peDrm(exe)
  if (drm === undefined) return yes('unknown')
  if (drm !== 'none') return no('steam-drm')
  const imports = await probes.peImports(exe)
  if (imports === 'error') return yes('unknown')
  if (imports === 'steam-api') return yes('steam-api')
  if ((await probes.peSteamApiDlls(exe)) > 0) return yes('steam-api')
  return yes('none')
}

export function isSteamGameOffline(steamGame: SteamGameHandle): boolean {
  try {
    return steamGame.deps.onlineMonitor.getConnectivityStatus() === 'offline'
  } catch {
    return false
  }
}

/** The bridge-only probes over this game's bridge bottle; the verdict's probe set spreads them in. */
export function buildDirectLaunchBridgeProbes(
  steamGame: SteamGameHandle
): Pick<
  DirectLaunchBridgeProbes,
  'resolveBridgeExe' | 'peDrm' | 'peImports' | 'peSteamApiDlls'
> {
  const { appId, deps } = steamGame
  const bottleName = () =>
    getBridgeBottleSettings(deps, appId).wineCrossoverBottle
  let bridgeExe: Promise<string | undefined> | undefined
  const resolveExe = () =>
    (bridgeExe ??= resolveBridgeLaunchExe(deps, appId, {
      offline: isSteamGameOffline(steamGame)
    }))
  return {
    resolveBridgeExe: resolveExe,
    peDrm: async (exePath) => {
      const { drmWrapper, drmExe } = await detectLaunchDrmWrapper(
        deps,
        getBottleDir(deps.paths, bottleName()),
        exePath
      )
      if (drmWrapper === undefined) return undefined
      const markers = await detectExeSteamDrm(deps, appId, drmExe)
      if (markers === undefined) return undefined
      if (markers?.kind === 'ceg') return 'ceg'
      return drmWrapper === 'steamstub' ? 'steamstub' : 'none'
    },
    peImports: async (exePath) => {
      const result = await scanSteamApiImports(
        deps,
        appId,
        exePath,
        'directLaunchVerdict'
      )
      if ('status' in result && result.status === 'error') return 'error'
      return 'arch' in result && result.arch !== 'none' ? 'steam-api' : 'none'
    },
    peSteamApiDlls: async (exePath) => {
      const name = bottleName()
      const bottleDir = getBottleDir(deps.paths, name)
      const root = resolveWalkRoot(
        bottleDir,
        exePath,
        resolveBridgeGameInstallRoot(steamGame, exePath, name)
      )
      const unreal = await findUnrealLayout(bottleDir, dirname(exePath))
      const dlls = await findRuntimeLoadedSteamApiDlls(
        root,
        unreal?.steamworksDir ? [unreal.steamworksDir] : [],
        { isShimBytes: isGameLibShimBytes }
      )
      return dlls.length
    }
  }
}
