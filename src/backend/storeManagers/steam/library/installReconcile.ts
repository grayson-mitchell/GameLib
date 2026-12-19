import { logWarning, LogPrefix } from 'backend/logger'
import { isMac } from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'
import { RUST_STEAMPOLL_STATUS } from 'common/types/sidecarTransport'
import { steamlibReconcile } from '../mirror/libraryShims'
import { invokeSteamPoll } from '../pollRust/rustSteamPoll'
import type { PollStatus } from '../pollRust/steamPollTypes'
import { verifyMacArchGroundTruth } from './macArch'

/**
 * quick 261024-exo: the arch-check backstop for a delegated steam://install whose poll already stopped (no-manifest
 * window or MAX_TICKS expired while the app stayed open). A focus reconcile is then the only thing that sees the
 * false -> true flip, and it is Rust's (89-17), which names the appIds whose native install it just found. A live
 * poll runs the same check on its own 'installed' tick, so one is skipped when a poll is registered (no double
 * prompt); `verifyMacArchGroundTruth`'s cached-verdict early return makes a repeat cheap. Fire-and-forget, after the
 * badge flip, so it can never delay it. Never rejects.
 */
export async function verifyFlippedNative(
  deps: ManagerDeps,
  appIds: readonly string[],
  onMac: boolean
): Promise<void> {
  if (!onMac || appIds.length === 0) return
  let activeInstallPolls: Set<string>
  try {
    const status = (await invokeSteamPoll(
      deps,
      RUST_STEAMPOLL_STATUS
    )) as PollStatus
    activeInstallPolls = new Set(status.installs.map((i) => i.appId))
  } catch (err) {
    logWarning(
      ['Steam: install poll status read failed; skipping the arch check:', err],
      LogPrefix.Steam
    )
    return
  }
  for (const appId of appIds) {
    if (activeInstallPolls.has(appId)) continue
    const installPath =
      deps.steamSession.libraryState.library.get(appId)?.install?.install_path
    if (!installPath) continue
    void verifyMacArchGroundTruth(deps, appId, installPath, 'native')
  }
}

/**
 * The window-focus and the restore-local reconcile (D-13): one pass of the owner's install-state diff, then the arch
 * check for the native installs it flipped. Never rejects: a failed pass says nothing about what is installed, and the
 * next focus retries (WR-01 of the 75 review).
 */
async function reconcileInstallState(
  deps: ManagerDeps,
  mode: 'focus' | 'restoreLocal',
  onMac: boolean
): Promise<void> {
  try {
    const outcome = await steamlibReconcile(deps, { mode })
    await verifyFlippedNative(deps, outcome.flippedNative, onMac)
  } catch (err) {
    logWarning(
      [`Steam: install-state reconcile (${mode}) failed:`, err],
      LogPrefix.Steam
    )
  }
}

/**
 * The install-badge reconciliation (D-01/D-02): run after a finished Steam move (the window-focus pass is Rust's,
 * `gamelib_app::install_reconcile`, recorded from this function by `testUtils/installReconcileOracle`), and
 * flipped only after confirmed ACF data, never optimistically from a click. Since Phase 89 the diff is the owner's
 * (`steamlib_reconcile`, mode `focus`): it reads the native libraries, the Phase 17 bottle and the bridge bottles
 * (native wins, then the bottle, then a bridge copy; a bridge-eligible title consults the bridge alone), changes only
 * the entries whose installed flag, version or install path differ, and pushes those. Here the focus pass is the one
 * call, then the arch check for each native install it flipped (quick 261024-exo).
 */
export async function refreshInstallState(
  deps: ManagerDeps,
  onMac: boolean = isMac
): Promise<void> {
  await reconcileInstallState(deps, 'focus', onMac)
}
