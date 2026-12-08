/**
 * The bridge half of the Steam uninstall (Phase 90.1, 90.1-24, user ruling 1). Scheduled: `deletedBy: 95`. Moved
 * unchanged out of `gameUninstall.ts` (the 62-06 precedent: no behaviour change): `uninstallBridgeGame`, the removal
 * of a bridge install, which is the title's own per-game bridge bottle and nothing else (G-95-3: the shared
 * `GameLibSteamBridge` bottle is retired, so an install left there is never touched by an uninstall).
 * `uninstallRouteShell.ts` routes here when `findBridgeInstallBottle` finds the install; nothing here reaches Rust's
 * native uninstall terminal.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { ExecResult } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { pollUninstallOnce } from './library/uninstallPolling'
import { removePerGameBridgeBottle } from './bridgeBottleLifecycle'
import { refuseWithRemovalNotice } from './safeSteamRemove'
import { bridgeBottleNameFor } from './bridgeBottle'
import type { SteamGameHandle } from './router/steamGameHandle'
import { failUninstall } from './uninstallBottle'

export async function uninstallBridgeGame(
  steamGame: SteamGameHandle
): Promise<ExecResult> {
  // A non-numeric appId has no per-game bottle name: removePerGameBridgeBottle answers it as a typed
  // `error` (its name guard), which fails the uninstall below, where this used to throw.
  const bottleName = bridgeBottleNameFor(steamGame.appId) ?? '(no valid name)'
  const result = await removePerGameBridgeBottle(
    steamGame.deps,
    steamGame.appId
  )
  if (result.status === 'refused') {
    // Phase 82 (D-11/D-13): the guard stopped the bottle removal before anything was touched.
    logWarning(
      `SteamGame: uninstallBridgeGame refused to remove per-game bottle "${bottleName}" for appId ${steamGame.appId} (${result.reason})`,
      LogPrefix.Steam
    )
    return refuseWithRemovalNotice(
      steamGame,
      {
        outcome: 'refused',
        reason: result.reason,
        ...(result.otherKey !== undefined ? { otherKey: result.otherKey } : {})
      },
      'remove-bottle'
    )
  }
  if (result.status === 'error') {
    logWarning(
      `SteamGame: uninstallBridgeGame failed to remove per-game bottle "${bottleName}" for appId ${steamGame.appId}: ${result.error}`,
      LogPrefix.Steam
    )
    return await failUninstall(
      steamGame,
      `Failed to remove bridge bottle: ${result.error}`
    )
  }
  logInfo(
    `SteamGame: removed per-game bridge bottle "${bottleName}" for appId ${steamGame.appId} (${result.status})`,
    LogPrefix.Steam
  )
  // Finish through pollUninstallOnce, like uninstallBottleGameDirectly():
  // its 'absent' branch checks the other roots, so a surviving native or
  // bottle copy keeps the badge and gets its notice, and a full uninstall
  // gets the "Game Uninstalled" toast (live 2026-10-27, Grim Dawn 219990: a
  // bare mark-uninstalled left a surviving native copy with no message and
  // the badge flipped back to Play on the next refresh).
  await pollUninstallOnce(steamGame.deps, steamGame.appId, 'bridge')
  return { stdout: '', stderr: '' }
}
