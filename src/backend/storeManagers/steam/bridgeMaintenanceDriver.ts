/**
 * The TypeScript drivers of the bridge maintenance ops (Phase 95.3, 95.3-14): the uninstall of a bridge game's own
 * per-game bottle. Scheduled `deletedBy: 96`, with `bridgeInstallDriver.ts` (OD-A: one channel per op behind a thin
 * driver, the router's answers unchanged). No caller is switched here: 95.3-15 cuts the uninstall over and deletes
 * `uninstallBridge.ts`.
 *
 * Rust does the work (`steambridge_uninstall`): the guarded bottle removal and, for a removed or absent bottle, the
 * owner's observation (the badge, the toast, the `done`). What stays TS, and why:
 *
 * - the facts only TS holds: the removal guard facts from the one `bridgeRemovalFacts` (a read failure sends
 *   `knownInstalls: null`, which the engine guard refuses, so the bottle is left in place), the poll roots and whether the
 *   bridge copy decides `is_installed` for the observation. The bottle is never sent: Rust derives it from the app id;
 * - the notices (OD-F): a refusal runs `refuseWithRemovalNotice(.., 'remove-bottle')` and a failure `failUninstall`,
 *   which own the notice and its `seq` (`steampoll_next_notice_seq`), so the frames the frontend dedupes on are unchanged.
 *
 * Log lines name the app id and an outcome word only: no path, no bottle name, no error text from Rust.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { ExecResult } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SteamGameHandle } from './router/steamGameHandle'
import { removalFactsFor } from './bridgeInstallDriver'
import { isBridgeAuthoritativeForInstallState } from './library/installRoot'
import { pollRootsFor } from './pollRust/rustSteamPoll'
import { refuseWithRemovalNotice } from './safeSteamRemove'
import { failUninstall } from './uninstallBottle'
import { steambridgeUninstall } from './session/bridgeShims'
import { parseBridgeUninstallReply } from './session/bridgeReplies'

/** What the op rejects with when the removal ran and the owner's observation did not (the TS observe rejection). */
const OBSERVE_FAILED = 'steambridge_uninstall:observe-failed'

/** The category word of a rejection, or `unknown`; never a path. */
function rejectionWord(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  return /^[a-z0-9_:-]{1,64}$/i.test(text) ? text : 'unknown'
}

/**
 * The poll roots the observation reads, on the bridge source, with whether the bridge copy decides `is_installed`. A root
 * that cannot be resolved (a non-numeric app id has no per-game bottle, so the bridge root throws) falls back to the
 * roots without it: such an id never reaches an observation, since the removal answers its name guard first.
 */
function observeFactsFor(steamGame: SteamGameHandle) {
  const { deps, appId } = steamGame
  let roots: ReturnType<typeof pollRootsFor>
  try {
    roots = pollRootsFor(deps, appId, 'bridge')
  } catch {
    roots = pollRootsFor(deps, appId, 'native')
  }
  return {
    roots,
    bridgeAuthoritative: isBridgeAuthoritativeForInstallState(deps, appId)
  }
}

/**
 * Uninstalls a bridge game: its own per-game bridge bottle and nothing else (G-95-3), over the Rust op. A removed or absent
 * bottle answers `{ stdout: '', stderr: '' }` (Rust's observation already settled the tile and sent the toast); a refusal
 * runs the removal-refusal notice and answers `refused`; an error runs the uninstall-failed notice and answers `failed`.
 * A rejection naming the observation (`steambridge_uninstall:observe-failed`) is rethrown, as the TS observe rejection
 * was; every other rejection fails the uninstall like an unreadable reply. Never sends a bottle name or a path of the
 * bottle.
 */
export async function driveBridgeUninstall(
  steamGame: SteamGameHandle
): Promise<ExecResult> {
  const { deps, appId } = steamGame
  const reply = await steambridgeUninstall(deps, {
    appId,
    removal: { ...removalFactsFor(steamGame) },
    observe: observeFactsFor(steamGame)
  }).then(parseBridgeUninstallReply, (error: unknown) => {
    if (rejectionWord(error) === OBSERVE_FAILED) throw error
    logWarning(
      `SteamGame: the Rust bridge uninstall did not answer for appId ${appId} (${rejectionWord(error)})`,
      LogPrefix.Steam
    )
    return parseBridgeUninstallReply(undefined)
  })
  if (reply.outcome === 'refused') {
    logWarning(
      `SteamGame: the bridge uninstall of appId ${appId} was refused (${reply.reason})`,
      LogPrefix.Steam
    )
    return refuseWithRemovalNotice(
      steamGame,
      {
        outcome: 'refused',
        reason: reply.reason,
        ...(reply.otherKey !== undefined ? { otherKey: reply.otherKey } : {})
      },
      'remove-bottle'
    )
  }
  if (reply.outcome === 'error') {
    logWarning(
      `SteamGame: the bridge uninstall of appId ${appId} failed`,
      LogPrefix.Steam
    )
    return failUninstall(
      steamGame,
      `Failed to remove bridge bottle: ${reply.error}`
    )
  }
  logInfo(
    `SteamGame: the bridge uninstall of appId ${appId} finished (${reply.outcome})`,
    LogPrefix.Steam
  )
  return { stdout: '', stderr: '' }
}
