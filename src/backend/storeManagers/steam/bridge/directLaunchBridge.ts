/**
 * The bridge arm of the "Launch without Steam" verdict and launch (ruling 6, 90.2-16, 90.2-24, 90.2-25): the probes only
 * the bridge reads (the bridge launch exe, its SteamStub/CEG DRM, its steam_api imports and its runtime-loaded steam_api
 * DLLs), the shared known-fix and PICS launch-entry reads, and the launch itself. The probes and the PICS read moved
 * unchanged out of `directLaunch/directLaunchProbes.ts`, which 90.2-25 deleted (D-08); the verdict core and its cache
 * record are `directLaunchVerdictCore.ts`. 90.2 ports only the Mac-native arm to Rust (90.2-12), which answers a bridge
 * install with a hand-off; this file stays the bridge's answer until Phase 97 ports the bridge DRM slice. Everything here
 * only READS (DRM boundary).
 */
import { dirname } from 'node:path'
import { getBottleDir } from 'backend/enginewine/twin'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { getBridgeBottleSettings } from '../bridgeBottle'
import { resolveBridgeGameInstallRoot } from '../bridgeInstallState'
import { knownFixSaysCeg } from '../drmKnownFix'
import { isPublicOnlyEntry } from '../session/anonPics'
import {
  STEAM_INSTALLDIR_CONNECT_TIMEOUT_MS,
  STEAM_PICS_TIMEOUT_MS,
  withTimeout
} from '../withTimeout'
import { steambridgeResolveLaunchExe } from '../session/bridgeShims'
import { parseResolveLaunchExeReply } from '../session/bridgeReplies'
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
  getBridgeDirectLaunchVerdict,
  type BridgeDirectLaunchInput,
  type DirectLaunchBridgeProbes,
  type DirectLaunchVerdict,
  type LaunchEntry
} from './directLaunchVerdictCore'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import { steamlaunchPlay } from '../session/launchShims'
import type { PlayHandoff } from './bridgeLaunchRoute'

function isSteamGameOffline(steamGame: SteamGameHandle): boolean {
  try {
    return steamGame.deps.onlineMonitor.getConnectivityStatus() === 'offline'
  } catch {
    return false
  }
}

interface PicsLaunchEntry {
  executable?: unknown
  arguments?: unknown
  workingdir?: unknown
  config?: { oslist?: unknown }
}

function pickLaunchEntry(
  appinfo: unknown,
  os: 'macos' | 'windows'
): LaunchEntry | undefined {
  const launch = (
    appinfo as { config?: { launch?: Record<string, PicsLaunchEntry> } }
  )?.config?.launch
  const entries = Object.values(launch ?? {}).filter(
    (e): e is PicsLaunchEntry & { executable: string } =>
      typeof e?.executable === 'string' && e.executable.length > 0
  )
  const tags = (e: PicsLaunchEntry): string[] =>
    typeof e.config?.oslist === 'string' && e.config.oslist.length > 0
      ? e.config.oslist.split(',').map((t) => t.trim())
      : []
  const picked =
    entries.find((e) => tags(e).includes(os)) ??
    entries.find(
      (e) =>
        tags(e).length === 0 &&
        (os === 'windows' || e.executable.endsWith('.app'))
    )
  if (!picked) return undefined
  return {
    executable: picked.executable,
    arguments: typeof picked.arguments === 'string' ? picked.arguments : '',
    ...(typeof picked.workingdir === 'string' && picked.workingdir.length > 0
      ? { workingdir: picked.workingdir }
      : {})
  }
}

async function readPicsLaunchEntry(
  steamGame: SteamGameHandle,
  os: 'macos' | 'windows'
): Promise<LaunchEntry | undefined> {
  if (isSteamGameOffline(steamGame)) return undefined
  try {
    const client = await withTimeout(
      steamGame.deps.anonymousClient.get('launch-target'),
      STEAM_INSTALLDIR_CONNECT_TIMEOUT_MS,
      'directLaunch anonymous connect'
    )
    if (!client) return undefined
    const n = Number(steamGame.appId)
    const { apps } = await withTimeout(
      client.getProductInfo([n], [], true),
      STEAM_PICS_TIMEOUT_MS,
      'directLaunch getProductInfo'
    )
    const entry = apps?.[n] as { appinfo?: unknown } | undefined
    if (!entry || isPublicOnlyEntry(entry)) return undefined
    return pickLaunchEntry(entry.appinfo, os)
  } catch (err) {
    logWarning(
      `direct-launch: PICS launch read failed for appId ${steamGame.appId}: ${String(err)}`,
      LogPrefix.Steam
    )
    return undefined
  }
}

/** The bridge probes over this game's bridge bottle, with the shared known-fix and PICS launch-entry reads. */
function buildDirectLaunchBridgeProbes(
  steamGame: SteamGameHandle
): DirectLaunchBridgeProbes {
  const { appId, deps } = steamGame
  const bottleName = () =>
    getBridgeBottleSettings(deps, appId).wineCrossoverBottle
  let bridgeExe: Promise<string | undefined> | undefined
  const resolveExe = () =>
    (bridgeExe ??= steambridgeResolveLaunchExe(deps, {
      appId,
      offline: isSteamGameOffline(steamGame)
    }).then(parseResolveLaunchExeReply, parseResolveLaunchExeReply))
  return {
    knownFixCeg: () => knownFixSaysCeg(deps, appId),
    readLaunchEntry: (os) => readPicsLaunchEntry(steamGame, os),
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
 * `DirectLaunchOutcome::Bridge`, `steamlaunch_direct_launch_verdict`'s `bridge` answer): the bridge arm with the real
 * probes and the `steam_direct_launch_verdict` cache record, until Phase 97 ports the bridge DRM slice.
 */
export function bridgeDirectLaunchVerdict(
  steamGame: SteamGameHandle,
  input: BridgeDirectLaunchInput
): Promise<DirectLaunchVerdict> {
  return getBridgeDirectLaunchVerdict(
    {
      store: steamGame.deps.stores.steam
        .steamDirectLaunchVerdictStore as unknown as {
        get(k: string): unknown
        set(k: string, v: unknown): void
      },
      probes: buildDirectLaunchBridgeProbes(steamGame),
      now: () => Date.now(),
      warn: (m) => logWarning(m, LogPrefix.Steam),
      info: (m) => logInfo(m, LogPrefix.Steam)
    },
    input
  )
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
