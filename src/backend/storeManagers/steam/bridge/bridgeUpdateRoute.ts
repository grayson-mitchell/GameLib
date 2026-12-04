/**
 * The bridge arm of `SteamGame.update()` (D-04, 90.2-23), moved unchanged out of `games.ts` (the 62-06 precedent: no
 * behaviour change) so the router's `update` is a branch and one call. Scheduled: `deletedBy: 95`, with `updateBridge.ts`,
 * the bridge update it runs.
 *
 * Phase 74: a bridge install gets the chunk-level delta (`updateBridgeGame`); Steam-registered installs are handed to
 * Steam and Phase 17 bottle installs are neither, so neither comes here. Quick 261122-rgi (D-01/D-04): an opt-in DLC
 * change is applied only to a bridge install, through the same delta job.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { Game, InstallResult } from 'common/types/game_manager'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { findBridgeInstallBottle } from '../bridgeBottle'
import { noteAutoUpdateAttempt } from '../autoUpdateAttempts'
import { updateBridgeGame } from '../updateBridge'

/**
 * The bridge update of `steamGame` for `overwrites`, or `undefined` when no bridge bottle holds its install (the
 * caller's own route then applies). An opt-in DLC change runs with the digit ids, never unattended; an unattended
 * update records its attempt before the run (CR-02: every early return or throw is covered); a user update runs as is.
 */
export function updateBridgeRoute(
  steamGame: SteamGameHandle,
  overwrites?: Parameters<Game['update']>[0]
): Promise<InstallResult> | undefined {
  if (!findBridgeInstallBottle(steamGame.deps.paths, steamGame.appId)) {
    return undefined
  }
  if (overwrites?.steamOptInDlc !== undefined) {
    const optInDlc = new Set(
      overwrites.steamOptInDlc.filter((id) => /^\d+$/.test(id))
    )
    return updateBridgeGame(steamGame, { optInDlc })
  }
  if (overwrites?.unattended === true) {
    // CR-02: recorded before the run so every early return or throw is covered.
    noteAutoUpdateAttempt(steamGame.deps, steamGame.appId)
    return updateBridgeGame(steamGame, { unattended: true })
  }
  return updateBridgeGame(steamGame)
}

/**
 * The bridge update Rust routed (`steamlaunch_update`'s `bridge` answer, 90.2-18): the same three runs as
 * `updateBridgeRoute`, read from the answer. An opt-in DLC change runs with Rust's ids (digit strings, u32, once each,
 * T-90.2-62), never unattended; an unattended update records its attempt before the run (CR-02); a user update runs as is.
 */
export function updateBridgeAnswer(
  steamGame: SteamGameHandle,
  answer: { unattended: boolean; optInDlc: string[] | null }
): Promise<InstallResult> {
  if (answer.optInDlc !== null) {
    return updateBridgeGame(steamGame, { optInDlc: new Set(answer.optInDlc) })
  }
  if (answer.unattended) {
    // CR-02: recorded before the run so every early return or throw is covered.
    noteAutoUpdateAttempt(steamGame.deps, steamGame.appId)
    return updateBridgeGame(steamGame, { unattended: true })
  }
  return updateBridgeGame(steamGame)
}
