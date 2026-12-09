/**
 * The steamclient-layer DRM mode launch and the DRM prefetch at install and update (H6, 90.2-16), moved unchanged out of
 * `gameLaunch.ts`, which 90.2 deletes (D-08). `gameLaunch.ts` lifted them out of SteamGame in 62-07 (D-06 mechanical
 * lift: this -> steamGame). Phase 97 deletes this file when the bridge DRM mode ports.
 */
import { createRustRunTool } from '../../engine/rustRunTool'
import { existsSync } from 'graceful-fs'
import { join } from 'node:path'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { getBottleDir } from 'backend/enginewine/twin'
// Phase 60: Steam overlay in bridged games (macOS).
import { prepareOverlayTokens } from '../overlay/overlayLaunch'
import { detectLaunchDrmWrapper } from './drmScanExe'
import { detectSteamDrmInPe } from '../peScan'
import { type DrmLaunchReady } from './drmLaunchSetup'
import {
  resolveBridgeMode,
  formatBridgeDrmAnchor,
  drmStepError
} from './steamclientLayerMode'
import { writeBridgeModeVerdict } from '../bridgeVerdict'
import {
  MAC_STEAM_CLIENT_SUBPATH,
  drmBottleWinPath,
  prepareDrmTraceFile
} from '../../gameDrmLaunch'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import { fireBridgeWineLaunch } from '../../gameBridgeWineLaunch'
import { maybeNotifyDrmModeFailed } from '../bridgeLaunchNotices'
import {
  notifyOverlaySetupFailed,
  overlayInputArg,
  overlayProbeArg,
  resolveLaunchOverlay
} from '../overlay/launchOverlay'

export async function prefetchBridgeDrmDownloads(
  steamGame: SteamGameHandle,
  exePath: string,
  bridgeBottleName: string
): Promise<void> {
  const { drmWrapper, drmExe } = await detectLaunchDrmWrapper(
    steamGame.deps,
    getBottleDir(steamGame.deps.paths, bridgeBottleName),
    exePath
  )
  // CEG markers are read once, and only for a steamstub exe.
  const cegMarkers =
    drmWrapper === 'steamstub'
      ? await readLaunchExeCegMarkers(
          steamGame,
          drmExe,
          'prefetchBridgeDrmDownloads'
        )
      : []
  // 59-REVIEW WR-04 / 59-15: persist the mode this install resolves so a
  // fresh DRM-mode title is excluded from the override before first launch.
  writeBridgeModeVerdict(
    steamGame.deps,
    steamGame.appId,
    resolveBridgeMode(drmWrapper, cegMarkers) === 'steamclient-layer'
      ? 'steamclient-layer'
      : 'tcp'
  )
  if (drmWrapper !== 'steamstub') return
  await runBridgeDrmPrefetch(steamGame, { drmWrapper, cegMarkers })
}

/**
 * The DRM tail of a bridge install on its own (95.2-13, D-03): the one `prefetchDrmDownloads` call. Rust's install
 * answers `drmPrefetch` (the wrapper and the CEG markers it read) and the bridge install driver (95.2-15) calls this
 * with it, so TS runs only the download. `prefetchBridgeDrmDownloads` above keeps its detect and mode write and calls
 * it, so the update follow-ups (95.3) are unchanged. Deleted with this file in 97.
 */
export async function runBridgeDrmPrefetch(
  steamGame: SteamGameHandle,
  prefetch: { drmWrapper: 'steamstub'; cegMarkers: string[] }
): Promise<void> {
  await steamGame.deps.steamProcesses.drm.prefetchDrmDownloads(
    {
      appId: steamGame.appId,
      appFolder: steamGame.deps.paths.appFolder,
      drmWrapper: prefetch.drmWrapper,
      cegMarkers: prefetch.cegMarkers
    },
    {
      runTool: createRustRunTool(steamGame.deps),
      runner: steamGame.deps.runner,
      sendFrontendMessage: steamGame.deps.sendFrontendMessage,
      appRuntime: steamGame.deps.appRuntime,
      requestRustInvoke: steamGame.deps.requestRustInvoke,
      paths: steamGame.deps.paths,
      bridgeRuntime: steamGame.deps.bridgeRuntime
    }
  )
}

/**
 * Reads the launch exe's CEG markers through the path-based scanner (Rust
 * ranged reads; never the whole exe). 56-04's resolveBridgeMode sends a
 * CEG-marked exe to 'tcp', so the existing CEG refusal keeps handling it;
 * the markers are therefore read BEFORE drmLaunchSetup. Never throws.
 */
export async function readLaunchExeCegMarkers(
  steamGame: SteamGameHandle,
  exePath: string,
  caller: string
): Promise<string[]> {
  const result = await detectSteamDrmInPe(steamGame.deps, exePath, caller)
  if (result.readError !== null) {
    logWarning(
      `SteamGame: CEG detection could not read the exe for appId ${steamGame.appId}: ${result.readError}`,
      LogPrefix.Steam
    )
    return []
  }
  if (result.parsed) return result.cegMarkers
  logWarning(
    `SteamGame: CEG detection could not parse the exe as a PE for appId ${steamGame.appId} -- treating as not CEG`,
    LogPrefix.Steam
  )
  return []
}

export async function launchDrmModeGame(
  steamGame: SteamGameHandle,
  exePath: string,
  installRoot: string,
  ready: DrmLaunchReady
): Promise<boolean> {
  const { appFolder, userHome, builtOverlayShimPath } = steamGame.deps.paths
  const macSteamClientDir = join(userHome, ...MAC_STEAM_CLIENT_SUBPATH)
  if (!existsSync(join(macSteamClientDir, 'steamclient.dylib'))) {
    maybeNotifyDrmModeFailed(
      steamGame,
      'steam-not-running',
      drmStepError(
        'steam-not-running',
        `Mac Steam's steamclient.dylib was not found in ${macSteamClientDir}`
      ).cause
    )
    return false
  }
  const trace = prepareDrmTraceFile(appFolder, steamGame.appId)
  if (trace.status === 'error') {
    maybeNotifyDrmModeFailed(
      steamGame,
      'bottle-stage',
      drmStepError('bottle-stage', trace.cause).cause
    )
    return false
  }
  const anchorLine = formatBridgeDrmAnchor({
    appId: steamGame.appId,
    crossover: ready.anchor.crossover,
    client: ready.anchor.client,
    trace: trace.traceFile
  })
  if (!anchorLine) {
    maybeNotifyDrmModeFailed(
      steamGame,
      'bottle-stage',
      drmStepError('bottle-stage', 'invalid [bridge-drm] anchor fields').cause
    )
    return false
  }
  const { paths } = steamGame.deps
  const gameWinPath = drmBottleWinPath(
    getBottleDir(paths, ready.bottleSettings.wineCrossoverBottle),
    exePath
  )
  if (!gameWinPath) {
    maybeNotifyDrmModeFailed(
      steamGame,
      'bottle-stage',
      drmStepError('bottle-stage', "game exe is not under the bottle's drive_c")
        .cause
    )
    return false
  }
  logInfo(
    `SteamGame: DRM launch for appId ${steamGame.appId} install root ${installRoot}`,
    LogPrefix.Steam
  )
  // Not ready.bottleSettings-from-before: the settings computed before
  // drmLaunchSetup predate the runner swap (56-11 contract).
  // Phase 60 (D-05/D-08): the overlay rides the DRM clone only when its
  // wineloader is re-signed; any failure launches the clone without tokens.
  let overlayTokens: string[] | undefined
  if (resolveLaunchOverlay(steamGame).enabled) {
    if (ready.runner.wineloaderResigned !== true) {
      await notifyOverlaySetupFailed(
        steamGame,
        'resign',
        'DRM runner wineloader not re-signed'
      )
    } else {
      const r = await prepareOverlayTokens({
        appId: steamGame.appId,
        shimPath: builtOverlayShimPath,
        steamBinDir: macSteamClientDir,
        ...overlayInputArg(steamGame, 'drm'),
        ...overlayProbeArg(steamGame)
      })
      if (r.status === 'ok') overlayTokens = r.tokens
      else await notifyOverlaySetupFailed(steamGame, r.step, r.cause)
    }
  }
  return fireBridgeWineLaunch(steamGame, exePath, ready.bottleSettings, {
    ready,
    gameWinPath,
    traceFile: trace.traceFile,
    anchorLine,
    macSteamClientDir,
    ...(overlayTokens ? { overlayTokens } : {})
  })
}
