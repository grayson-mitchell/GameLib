/**
 * Bridge install state lifted out of gameInstall (65-11, D-12 step 4): the DRM
 * signal / prescreen persistence and the installed/uninstalled library flips.
 * Leaf: takes `steamGame`, a `SteamGameHandle` (90.2-21, D-04), via `import type`.
 */
import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import { logWarning, LogPrefix } from 'backend/logger'
import { reportDetectedFix } from 'backend/launchrust/knownFixes'
import * as bottle from './bottle'
import * as bridgeBottle from './bridgeBottle'
import {
  readBridgeVerdict,
  setBridgeSteamApiPrescreen,
  writeBridgeDrmVerdict
} from './bridge/bridgeVerdict'
import {
  steamlibBridgeInstalled,
  steamlibBridgeUninstalled
} from './mirror/libraryShims'
import type { SteamGameHandle } from './router/steamGameHandle'

/**
 * Quick 261024-br4: persists `placeShimForGame`'s Steam DRM signal
 * (`bridge.drm`) and decides whether it is a dead end. An absent signal
 * (not checked / PE did not parse) leaves the stored value alone; `null`
 * (parsed, not CEG) clears a stale 'ceg'. Returns the CEG markers when the
 * caller must stop, or null -- including when the user forced 'bridge'
 * (D-51-11), which is logged and honoured.
 */
export function persistBridgeDrmSignal(
  steamGame: SteamGameHandle,
  drm: { kind: 'ceg'; markers: string[] } | null | undefined,
  caller: 'installBridgeGame' | 'launchBridgeGame'
): string[] | null {
  if (drm === undefined) return null
  writeBridgeDrmVerdict(
    steamGame.deps,
    steamGame.appId,
    drm ? 'ceg' : undefined
  )
  if (drm?.kind !== 'ceg') return null
  // Phase 57 detector 2: before the forced-bridge return so a forced title
  // still reports (Pitfall 6); covers installBridgeGame and launchBridgeGame;
  // retried naturally on the next install or launch via the client's sent
  // record (D-16/D-18). Fire-and-forget, never awaited.
  void reportDetectedFix(
    steamGame.deps,
    {
      appId: steamGame.appId,
      key: 'drm',
      op: 'add',
      detector: 'ceg'
    },
    steamGame.deps.config.getSettings().shareDetectedFixes === true
  ).catch(() => {
    logWarning(
      `SteamGame: known-fix report failed for appId ${steamGame.appId}`,
      LogPrefix.Steam
    )
  })
  if (
    readBridgeVerdict(steamGame.deps, steamGame.appId)?.userRoute === 'bridge'
  ) {
    logWarning(
      `SteamGame: ${caller} found Steam CEG DRM for appId ${steamGame.appId} (${drm.markers.join(', ')}) but the user forced the bridge -- continuing`,
      LogPrefix.Steam
    )
    return null
  }
  return drm.markers
}

/**
 * CR-04: reconcile the persisted steam_api prescreen with a placement
 * result. 'none' is only ever written over undefined/'none'/'unknown'
 * (never downgrading a real x86/x64/both), and a persisted 'none' is
 * upgraded to the scanned arch when the placement found a real import.
 */
export function reconcileBridgePrescreen(
  steamGame: SteamGameHandle,
  shimResult: {
    status: string
    verdict?: { arch: 'x86' | 'x64' }
  }
): void {
  const current = readBridgeVerdict(steamGame.deps, steamGame.appId)?.steamApi
  if (shimResult.status === 'no-steam-api') {
    if (current === undefined || current === 'none' || current === 'unknown') {
      setBridgeSteamApiPrescreen(steamGame.deps, steamGame.appId, 'none')
    }
    return
  }
  if (
    (shimResult.status === 'placed' ||
      shimResult.status === 'placed-miss' ||
      shimResult.status === 'already-placed') &&
    shimResult.verdict &&
    current === 'none'
  ) {
    setBridgeSteamApiPrescreen(
      steamGame.deps,
      steamGame.appId,
      shimResult.verdict.arch
    )
  }
}

/**
 * Given a resolved bridge launch exe path (resolveBridgeLaunchExe, Task
 * 1), derives the game's own install ROOT directory —
 * `steamapps/common/<installdir>` — via resolve()+relative() containment
 * (never path.join/string-prefix — the project's own established "path.join
 * is not containment" lesson, mirrored from shimGenerate.ts's
 * isContainedWithin). Returns undefined if exePath does not resolve
 * inside the bridge bottle's `common/` dir at all — should be
 * unreachable in practice since resolveBridgeLaunchExe only ever returns
 * paths it built from that SAME root, but this is a defensive check, not
 * an assumption of trust.
 */
export function resolveBridgeGameInstallRoot(
  steamGame: SteamGameHandle,
  exePath: string,
  bottleNameOverride?: string
): string | undefined {
  // quick/261016-u1w (D-B threading): a fresh install already knows
  // EXACTLY which bottle it just placed files into (installBridgeGame's
  // own bridgeBottleName, via bridgeBottleNameFor -- D-A) and passes it
  // straight through here, bypassing the resolver entirely so this stays
  // consistent with the install it just performed. Without an override
  // (the uninstall path), fall back to resolving THIS game's bottle via
  // getBridgeBottleSettings (per-game if ready, else the legacy shared
  // bottle if that's actually where its manifest lives).
  const bottleName =
    bottleNameOverride ??
    bridgeBottle.getBridgeBottleSettings(steamGame.deps, steamGame.appId)
      .wineCrossoverBottle
  const commonRoot = resolve(
    bottle.getBottleSteamappsDir(steamGame.deps.paths, bottleName),
    'common'
  )
  const resolvedExePath = resolve(exePath)
  const relFromCommon = relative(commonRoot, resolvedExePath)
  const installdirSegment = relFromCommon.split(sep)[0]

  if (
    !installdirSegment ||
    relFromCommon.startsWith('..') ||
    isAbsolute(relFromCommon)
  ) {
    return undefined
  }

  return join(commonRoot, installdirSegment)
}

/**
 * Flips is_installed:true for a completed bridge install, since the bridge
 * path has no ACF poller that can observe completion (see the deviation note
 * in installBridgeGame). Phase 89 (D-01, D-10): the flip is the owner's
 * `bridge_installed` op (`{ install_path, install_size: '', platform:
 * 'Windows' }`, persisted and pushed to the renderer by Rust), and this
 * resolves once its reply is in the mirror.
 */
export async function markBridgeGameInstalled(
  steamGame: SteamGameHandle,
  installPath: string
): Promise<void> {
  await steamlibBridgeInstalled(steamGame.deps, steamGame.appId, installPath)
  // Quick 261029-mbi: no 'done' here. The install keeps going (shared
  // redists, DRM prefetch) and installBridgeGame sends the one final 'done';
  // an early one cleared "Finishing install…" and showed Play for a moment.
}

/**
 * Flips is_installed:false for a bridge uninstall — the bridge bottle has no
 * ACF poller either (uninstallBridgeGame performs a real, synchronous file
 * removal, so this is the correct completion signal, not an ACF
 * observation). Keep-entry shape: the owner never deletes the entry.
 *
 * Phase 89 (D-01, D-10): the flip is the owner's `bridge_uninstalled` op, and
 * Rust also sends the `gameStatusUpdate` 'done' (D-UAT-24-07: without it the
 * frontend's "Uninstalling" pill never clears even though the backend
 * uninstall succeeded; it is sent whether or not the entry is present), so
 * there is no TS status send here.
 */
export async function markBridgeGameUninstalled(
  steamGame: SteamGameHandle
): Promise<void> {
  await steamlibBridgeUninstalled(steamGame.deps, steamGame.appId)
}
