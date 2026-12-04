import type { ManagerDeps } from 'backend/services/types'
import { invokeSteamPoll } from '../pollRust/rustSteamPoll'
import {
  RUST_STEAMPOLL_INSTALL_CANCEL_DELEGATED,
  RUST_STEAMPOLL_STATUS
} from 'common/types/sidecarTransport'
import type { PollStatus } from '../pollRust/steamPollTypes'

// ── Install polling lifecycle (D-07) ─────────────────────────────────────────
// Phase 80 (D-01): the poll loop is Rust (steampoll); these are the thin API calls. 90.2-25: `startInstallPolling`
// went with its last caller, the install route shell (Rust's install starts its own poll).

/**
 * True while a Steam-owned (delegated) install poll is active for `appId`.
 * Its one caller is `gamedetails/dispatch.kill()`, which skips the abort
 * controller lookup for it (a delegated install has none by design;
 * quick 261106-pvk).
 */
export async function isDelegatedInstallPolling(
  deps: Pick<ManagerDeps, 'requestRustInvoke'>,
  appId: string
): Promise<boolean> {
  const status = (await invokeSteamPoll(
    deps,
    RUST_STEAMPOLL_STATUS
  )) as PollStatus
  return (
    status.installs.find((i) => i.appId === appId)?.delegatedToSteamClient ===
    true
  )
}

/**
 * Cancel for a Steam-owned (delegated) install (quick 261105-vfq, CONTEXT
 * D-Cancel): stops GameLib's wait and reverts the status at once. Nothing is
 * cancelled inside Steam. Returns true when a delegated poll was stopped;
 * false when there is no poll or it is not delegated. Rust stops the poll and
 * sends the terminal status itself.
 */
export async function cancelDelegatedInstall(
  deps: Pick<ManagerDeps, 'requestRustInvoke'>,
  appId: string
): Promise<boolean> {
  return (await invokeSteamPoll(deps, RUST_STEAMPOLL_INSTALL_CANCEL_DELEGATED, {
    appId
  })) as boolean
}
