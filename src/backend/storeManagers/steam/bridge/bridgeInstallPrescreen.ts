/**
 * The bridge install prescreen and its re-resolve (D-04, 90.2-19). Scheduled: `deletedBy: 95`. Moved unchanged out of
 * `installRouteShell.ts`'s `install()` (the bottle-eligible branch; the 62-06 precedent: no behaviour change), which
 * 90.2 deletes (D-08). The bottle-or-bridge route answer (`bottleInstallRoute.ts`) calls it between the route read and
 * the CrossOver error, as `install()` did. The screen is Rust's (`steaminstall_prescreen`), on its own `prescreen`
 * lease.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { InstallResult } from 'common/types/game_manager'
import type { SteamBridgeRouteVerdict } from 'common/types/steam'
import * as bottle from '../bottle'
import * as bridgeBottle from '../bridgeBottle'
import { steaminstallPrescreen } from '../session/installShims'
import { parsePrescreenReply } from '../session/installReplies'
import { readBridgeVerdict, setBridgeSteamApiPrescreen } from './bridgeVerdict'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { bridgeRoute as resolveEligibilityBridgeRoute } from '../gameEligibility'
import { installResultForRefusal } from '../installFlight'

/**
 * Screens a title the bridge route would install with no steamApi screened yet, then re-resolves the route over the
 * screened value. Answers the route to act on (`bridgeRoute` itself when no screen was owed), or the install result
 * for a refused `prescreen` lease, which ends the install.
 */
export async function prescreenBridgeInstall(
  steamGame: SteamGameHandle,
  bridgeRoute: SteamBridgeRouteVerdict,
  forceWindowsViaBottle: boolean
): Promise<{ verdict: SteamBridgeRouteVerdict } | { refusal: InstallResult }> {
  // D-51-06 (Plan 17): the cheap pre-install screen ROADMAP sub-decision
  // 2 left open -- measured by research as NOT free (a second, separate
  // depot plan), so it only runs for a title that would otherwise land on
  // 'pending-scan' with no steamApi screened yet (a title already carrying
  // a steamApi value -- even one that itself still resolves to
  // 'pending-scan', e.g. a screened x64 title with the shim present --
  // has already paid this cost once and must not pay it again). A screen
  // failure ('unknown') never blocks the install -- the Rust prescreen
  // never fails, and its narrower reads a rejection as 'unknown'.
  if (
    bridgeRoute.route === 'bridge' &&
    bridgeRoute.reason === 'pending-scan' &&
    readBridgeVerdict(steamGame.deps, steamGame.appId)?.steamApi === undefined
  ) {
    const bridgeBottleName = bridgeBottle.bridgeBottleNameFor(steamGame.appId)
    // Phase 54: a short lease for the screen alone, so a refusal here
    // stops before a second wrap attempt in installBridgeGame.
    const prescreenLease = await steamGame.deps.steamUser.acquireAuthenticated({
      reason: 'prescreen',
      appName: steamGame.appId
    })
    if (!prescreenLease.ok) {
      return {
        refusal: installResultForRefusal(steamGame, prescreenLease.reason)
      }
    }
    try {
      const prescreenResult = await steaminstallPrescreen(steamGame.deps, {
        appId: steamGame.appId,
        opts: {
          os: 'windows',
          targetSteamappsDir: bridgeBottleName
            ? bottle.getBottleSteamappsDir(
                steamGame.deps.paths,
                bridgeBottleName
              )
            : '',
          installdir: steamGame.appId,
          defaultSteamPath: steamGame.deps.config.getSettings().defaultSteamPath
        }
      }).then(parsePrescreenReply, parsePrescreenReply)
      setBridgeSteamApiPrescreen(
        steamGame.deps,
        steamGame.appId,
        prescreenResult
      )
    } finally {
      prescreenLease.release()
    }
    return {
      verdict: resolveEligibilityBridgeRoute(steamGame, {
        windowsBuildChosen: forceWindowsViaBottle
      })
    }
  }
  return { verdict: bridgeRoute }
}
