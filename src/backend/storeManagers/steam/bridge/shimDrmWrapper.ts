/**
 * SteamStub and CEG detection for the bridge launch routing. Phase 95 (SC4, 95-13): the placement and its drmWrapper
 * result stamp moved to Rust (`gamelib-steambridge`'s `place` and `drm_stamp`), so this file holds only the two
 * detectors the launch routing (`bridge/drm/drmScanExe.ts`, `bridge/directLaunchBridge.ts`) still imports; both go with
 * those callers in Phase 97 (survivor rows in `steamServicesShimSchedule.test.ts`).
 */

import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { invokeScan } from 'backend/scanners/rustScan'
import { RUST_SCAN_STEAMSTUB_SECTION } from 'common/types/sidecarTransport'
import { detectSteamDrmInPe } from './peScan'
import type { SteamExeDrmSignal } from './shimOriginals'

/**
 * Phase 52 Plan 08 (ROADMAP Scope 4): true SteamStub detection from the PE
 * section table. Phase 63: the Rust op reads at most 8192 bytes
 * (PE_SECTION_SCAN_BYTES); never rejects. Callers pass only a contained real
 * path already confirmed to lie inside the real path of the game folder
 * (dirname of the launch exe). The caller enforces this:
 * detectLaunchDrmWrapper.
 */
export async function detectDrmWrapper(
  deps: RustInvokeDeps,
  exePath: string,
  _caller = 'detectDrmWrapper'
): Promise<'steamstub' | 'none' | undefined> {
  try {
    const r = await invokeScan(deps, RUST_SCAN_STEAMSTUB_SECTION, { exePath })
    if (r.drmWrapper === null) {
      logWarning(
        `detectDrmWrapper: could not read "${exePath}" (${String(r.readError)})`,
        LogPrefix.Steam
      )
      return undefined
    }
    return r.drmWrapper
  } catch (error) {
    logWarning(
      `detectDrmWrapper: could not read "${exePath}" (${String(error)})`,
      LogPrefix.Steam
    )
    return undefined
  }
}

/**
 * Quick 261024-br4: path-based SteamStub/CEG scan (Phase 63: the Rust op
 * does the ranged reads, never slurping the exe, T-br4-02). Returns
 * undefined when the PE did not parse or the read failed (logged, treated as
 * not CEG). A SteamStub `.bind` section is logged here. Routing happens at
 * launch: games.ts sends a `.bind` exe with no CEG markers to
 * steamclient-layer DRM mode before any shim placement (Phase 56, D-12).
 */
export async function detectExeSteamDrm(
  deps: RustInvokeDeps,
  appId: string,
  exePath: string
): Promise<SteamExeDrmSignal | null | undefined> {
  const result = await detectSteamDrmInPe(deps, exePath, 'detectExeSteamDrm')
  if (result.readError !== null) {
    logWarning(
      `detectExeSteamDrm: Steam DRM detection could not read the exe for appId ${appId} -- treating as not CEG (${result.readError})`,
      LogPrefix.Steam
    )
    return undefined
  }
  if (!result.parsed) {
    logWarning(
      `detectExeSteamDrm: Steam DRM detection could not parse the exe as a PE for appId ${appId} -- treating as not CEG`,
      LogPrefix.Steam
    )
    return undefined
  }
  if (result.hasBindSection) {
    logInfo(
      `detectExeSteamDrm: SteamStub .bind section present in the exe for appId ${appId} (launch routes it to steamclient-layer DRM mode, Phase 56)`,
      LogPrefix.Steam
    )
  }
  if (result.cegMarkers.length > 0) {
    logWarning(
      `detectExeSteamDrm: Steam CEG DRM detected in the exe for appId ${appId} (${result.cegMarkers.join(', ')})`,
      LogPrefix.Steam
    )
    return { kind: 'ceg', markers: result.cegMarkers }
  }
  return null
}
