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
  type DirectLaunchInput,
  type DirectLaunchVerdict,
  type LaunchEntry
} from '../directLaunch/directLaunchVerdict'
import { directLaunchVerdictOver } from '../directLaunch/directLaunchProbes'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import { steamlaunchPlay } from '../session/launchShims'
import type { PlayHandoff } from './bridgeLaunchRoute'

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

/**
 * The "Launch without Steam" verdict for a bridge install, over the input Rust handed the router (90.2-12's
 * `DirectLaunchOutcome::Bridge`, `steamlaunch_direct_launch_verdict`'s `bridge` answer): the TS bridge arm
 * (`computeBridge`) with the shared probes and verdict cache, until Phase 97 ports the bridge DRM slice.
 */
export function bridgeDirectLaunchVerdict(
  steamGame: SteamGameHandle,
  input: DirectLaunchInput
): Promise<DirectLaunchVerdict> {
  return directLaunchVerdictOver(steamGame, input)
}

/**
 * The bridge arm of "Launch without Steam" (quick 261117-p38 / q1t), moved out of `directLaunch/launchWithoutSteam.ts`
 * (90.2-24): the bridge verdict over Rust's input, then the bridge launch with no shim, helper, overlay or DRM mode
 * (`launchBridgeGame({ withoutSteam })`). It runs inside the flight Rust adopted (`flightId`); the caller,
 * `launchBridgeRouteInFlight`, ends it.
 *
 * A Play with the per-game setting on (`once: false`) never fails for the setting: a verdict that does not apply, or a
 * Steam DRM the launch itself detects late, falls back to the normal Steam launch, which is `steamlaunchPlay` with the
 * adopted `flightId` (D-16: it runs inside this flight without entering it). A route that Steam launch hands back runs
 * through `runRoute`. The refused-restart one-shot (`once: true`, Phase 81 D-05, T-81-24) launches nothing when the
 * verdict does not apply; a late Steam DRM still falls back, as the TS one-shot did through `launchWithoutSteam`.
 */
export async function launchBridgeWithoutSteam(
  steamGame: SteamGameHandle,
  route: Extract<PlayHandoff['route'], { kind: 'bridge-without-steam' }>,
  flightId: string,
  runRoute: (answer: PlayHandoff) => Promise<boolean>
): Promise<boolean> {
  const { appId } = steamGame
  const viaSteam = async (
    reason: string,
    level: 'info' | 'warn'
  ): Promise<boolean> => {
    const message = `launch without Steam skipped for appId ${appId} (${reason}); using the normal Steam launch`
    if (level === 'info') logInfo(message, LogPrefix.Steam)
    else logWarning(message, LogPrefix.Steam)
    const answer = await steamlaunchPlay(steamGame.deps, appId, flightId)
    return typeof answer === 'boolean' ? answer : runRoute(answer)
  }
  const verdict = await bridgeDirectLaunchVerdict(steamGame, route.input)
  if (!verdict.applies) {
    if (route.once) {
      logInfo(
        `dispatchSteamLaunchWithoutSteamOnce: appId ${appId} does not qualify for a direct launch; nothing launched`,
        LogPrefix.Steam
      )
      return false
    }
    return viaSteam(
      verdict.reason,
      verdict.reason === 'steam-drm' ? 'warn' : 'info'
    )
  }
  if (verdict.warning !== 'none') {
    logInfo(
      `launch without Steam for appId ${appId} carries warning ${verdict.warning}`,
      LogPrefix.Steam
    )
  }
  logInfo(
    `direct launch of bridge appId ${appId} (no shim, no helper, no overlay)`,
    LogPrefix.Steam
  )
  let needsSteam = false
  const launched = await launchBridgeGame(steamGame, {
    withoutSteam: {
      args: verdict.launch.args,
      onNeedsSteam: () => {
        needsSteam = true
      }
    }
  })
  // The bridge in-flight entry is released by now; the Steam launch cannot join itself.
  if (!launched && needsSteam) return viaSteam('late Steam DRM', 'warn')
  return launched
}
