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
import type { InstallResult } from 'common/types/game_manager'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { noteAutoUpdateAttempt } from '../autoUpdateAttempts'
import { updateBridgeGame } from '../updateBridge'

/**
 * The bridge update Rust routed (`steamlaunch_update`'s `bridge` answer, 90.2-18): the three runs `games.ts`'s
 * `updateBridgeRoute` made (deleted with it, 90.2-25), read from the answer. An opt-in DLC change runs with Rust's ids (digit strings, u32, once each,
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
