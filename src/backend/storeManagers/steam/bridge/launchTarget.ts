/**
 * The directory a bridge game's process starts in, read from the launch target the Rust resolver recorded
 * (`.bridge.launchTarget`, written by `gamelib-steambridge`'s `launch_exe`).
 *
 * Phase 95 (SC4): the launch-exe resolver and its PICS helpers moved to Rust (`steambridge_resolve_launch_exe`, reached
 * through `session/bridgeShims.ts`), so this file holds only the working-dir read `gameBridgeWineLaunch.ts` still imports.
 * It goes with that launch branch in Phase 96 (a survivor row in `steamServicesShimSchedule.test.ts`).
 */

import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import { logWarning, LogPrefix } from 'backend/logger'
import { readBridgeVerdict } from './bridgeVerdict'
import type { SteamStoresDeps } from '../library/installRoot'
import { sanitizeInstalldir } from '../installdirShape'
import { getBottleSteamappsDir } from '../bottle'
import { getBridgeBottleSettings, type BridgeBottleDeps } from '../bridgeBottle'
import { NUMERIC_APP_ID } from '../gameConstants'

/**
 * Resolves a PICS `workingdir` (relative to the install dir, either separator)
 * to an absolute directory that is contained in `installRoot`. Returns
 * `installRoot` when there is no workingdir and `undefined` when the value is
 * unsafe (absolute, drive-lettered, or escaping the install root), so the
 * caller falls back to the install root.
 */
function containWorkingDir(
  installRoot: string,
  workingdir: string | undefined
): string | undefined {
  if (!workingdir) return installRoot
  const segments = workingdir.split(/[\\/]+/).filter((seg) => seg.length > 0)
  if (
    /^[a-zA-Z]:/.test(workingdir) ||
    workingdir.startsWith('/') ||
    workingdir.startsWith('\\') ||
    workingdir.includes('\0') ||
    segments.includes('..')
  ) {
    return undefined
  }
  const candidate = resolve(installRoot, ...segments)
  const rel = relative(resolve(installRoot), candidate)
  if (rel.startsWith('..' + sep) || rel === '..' || isAbsolute(rel)) {
    return undefined
  }
  return candidate
}

/**
 * The directory a bridge game's process must start in. Real Steam starts a
 * game in its install root (or the launch entry's `workingdir`), NOT in the
 * exe's own directory; Grim Dawn (`x64/Grim Dawn.exe`) looks for
 * `database/` and `Resources/` relative to the cwd and null-derefs when it is
 * started from `x64/`. Reads the launch target the Rust resolver
 * recorded moments earlier, so it needs no PICS round trip. Never throws;
 * returns `undefined` when there is no stored target, so the caller falls back
 * to the install root it can derive from the exe path.
 */
export function resolveBridgeLaunchWorkingDir(
  deps: SteamStoresDeps & BridgeBottleDeps,
  appId: string
): string | undefined {
  if (!NUMERIC_APP_ID.test(appId)) return undefined
  try {
    const stored = readBridgeVerdict(deps, appId)?.launchTarget
    if (!stored) return undefined
    const bottleName = getBridgeBottleSettings(deps, appId).wineCrossoverBottle
    const steamappsDir = getBottleSteamappsDir(deps.paths, bottleName)
    const installdir = sanitizeInstalldir(
      stored.installdir,
      appId,
      steamappsDir
    )
    const installRoot = join(steamappsDir, 'common', installdir)
    const contained = containWorkingDir(installRoot, stored.workingdir)
    if (contained === undefined) {
      logWarning(
        `resolveBridgeLaunchWorkingDir: ignoring unsafe workingdir for appId ${appId}, using the install root`,
        LogPrefix.Steam
      )
      return installRoot
    }
    return contained
  } catch (error) {
    logWarning(
      [`resolveBridgeLaunchWorkingDir: failed for appId ${appId}`, error],
      LogPrefix.Steam
    )
    return undefined
  }
}
