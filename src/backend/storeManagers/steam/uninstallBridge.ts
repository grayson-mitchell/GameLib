/**
 * The bridge half of the Steam uninstall (Phase 90.1, 90.1-24, user ruling 1). Scheduled: `deletedBy: 95`. Moved
 * unchanged out of `gameUninstall.ts` (the 62-06 precedent: no behaviour change): `uninstallBridgeGame`, the removal
 * of a bridge install (the per-game bridge bottle, or the install root and its manifest in the legacy shared bottle).
 * `uninstallRouteShell.ts` routes here when `findBridgeInstallBottle` finds the install; nothing here reaches Rust's
 * native uninstall terminal.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { rmSync } from 'node:fs'
import { join } from 'node:path'
import { ExecResult } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { pollUninstallOnce } from './library/uninstallPolling'
import { getBottleSteamappsDir } from './bottle'
import { removePerGameBridgeBottle } from './bridgeBottleLifecycle'
import { guardedRemoveTree } from 'backend/safety/rustSafety'
import { refuseWithRemovalNotice, steamSafetyRequest } from './safeSteamRemove'
import { getBridgeBottleSettings, bridgeBottleNameFor } from './bridgeBottle'
import { steambridgeResolveLaunchExe } from './session/bridgeShims'
import { parseResolveLaunchExeReply } from './session/bridgeReplies'
import type { SteamGameHandle } from './router/steamGameHandle'
import {
  markBridgeGameUninstalled,
  resolveBridgeGameInstallRoot
} from './bridgeInstallState'
import { failUninstall } from './uninstallBottle'

export async function uninstallBridgeGame(
  steamGame: SteamGameHandle
): Promise<ExecResult> {
  const bottleName = getBridgeBottleSettings(
    steamGame.deps,
    steamGame.appId
  ).wineCrossoverBottle
  if (bottleName === bridgeBottleNameFor(steamGame.appId)) {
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
          ...(result.otherKey !== undefined
            ? { otherKey: result.otherKey }
            : {})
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
    // gets the "Game Uninstalled" toast. markBridgeGameUninstalled() did
    // neither (live 2026-10-27, Grim Dawn 219990: native copy survived, no
    // message, badge flipped back to Play on the next refresh).
    await pollUninstallOnce(steamGame.deps, steamGame.appId, 'bridge')
    return { stdout: '', stderr: '' }
  }

  // A rejection narrows to no exe, the branch below that leaves the manifest alone.
  const exePath = await steambridgeResolveLaunchExe(steamGame.deps, {
    appId: steamGame.appId,
    offline: false
  }).then(parseResolveLaunchExeReply, parseResolveLaunchExeReply)
  if (!exePath) {
    // 261017-bqw: this branch deliberately does NOT touch the manifest.
    // The launch-exe resolve answers no exe on no CM client, a PICS
    // failure or no Windows launch entry — in all three, the game's
    // files are usually still on disk. Deleting only the manifest here
    // would orphan an install GameLib could no longer see. A surviving
    // manifest re-marks a game whose files still exist, so it stays
    // visible, which is the correct outcome for this branch.
    logWarning(
      `SteamGame: uninstallBridgeGame could not resolve the bridge install location for appId ${steamGame.appId} — nothing to remove`,
      LogPrefix.Steam
    )
    await markBridgeGameUninstalled(steamGame)
    return { stdout: '', stderr: '' }
  }

  const installRoot = resolveBridgeGameInstallRoot(
    steamGame,
    exePath,
    bottleName
  )
  if (!installRoot) {
    logWarning(
      `SteamGame: uninstallBridgeGame rejected an exe path outside the bridge bottle's common/ dir for appId ${steamGame.appId}`,
      LogPrefix.Steam
    )
    return {
      stdout: '',
      stderr: `Refused to uninstall: unsafe path for appId ${steamGame.appId}`,
      refused: true
    }
  }

  // 261017-bqw (A-12 answered): no NUMERIC_APP_ID guard is added here.
  // It would be unreachable — getBridgeBottleSettings(steamGame.appId) on this
  // method's first line already throws for a non-numeric appId (via
  // bridgeBottleNameFor's NUMERIC_APP_ID test), and isBridgeEligible()
  // only admits allowlisted ids, which bridge/allowlist.ts validates with
  // a `^\d+$` zod regex. manifestPath is built only from steamGame.appId and
  // the resolved bottle's own steamapps dir, never from any other string.
  const manifestPath = join(
    getBottleSteamappsDir(steamGame.deps.paths, bottleName),
    `appmanifest_${steamGame.appId}.acf`
  )

  // Phase 82 (D-10/D-13): the install root goes through the Rust guard; the trust root is the
  // bridge bottle's own steamapps/common, derived from settings and paths, never from the manifest.
  // A non-yes check leaves the install root and the manifest alone, so a second click re-runs the
  // same checks; a delete that ran and is not confirmed clean keeps the manifest for the same reason.
  const removal = await guardedRemoveTree(
    steamGame.deps,
    steamSafetyRequest(steamGame, [
      {
        id: 'install',
        path: installRoot,
        kind: 'game-install',
        trustRoot: join(
          getBottleSteamappsDir(steamGame.deps.paths, bottleName),
          'common'
        )
      }
    ])
  )
  if (removal.outcome !== 'removed') {
    return refuseWithRemovalNotice(steamGame, {
      outcome: removal.outcome,
      ...(removal.reason ? { reason: removal.reason } : {}),
      ...(removal.otherKey ? { otherKey: removal.otherKey } : {})
    })
  }

  try {
    rmSync(manifestPath, { force: true })
  } catch (error) {
    logWarning(
      [
        `SteamGame: uninstallBridgeGame failed to remove "${manifestPath}" for appId ${steamGame.appId}`,
        error
      ],
      LogPrefix.Steam
    )
    return await failUninstall(
      steamGame,
      `Failed to remove bridge install: ${String(error)}`
    )
  }

  logInfo(
    `SteamGame: removed bridge install for appId ${steamGame.appId} at "${installRoot}" and its manifest "${manifestPath}"`,
    LogPrefix.Steam
  )
  // Same completion as the per-game branch above.
  await pollUninstallOnce(steamGame.deps, steamGame.appId, 'bridge')
  return { stdout: '', stderr: '' }
}
