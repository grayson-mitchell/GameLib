import { ExecResult } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { isMac } from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'
import { reconcileInstallState } from './installReconcile'
import { syncOwnedLibraryRust, tryMacSteamRefresh } from './rustRefresh'
import { macSteamPathEnabled } from './macSteamPathFlag'

export async function refresh(deps: ManagerDeps): Promise<ExecResult | null> {
  // Synchronous and before any await, so a grant armed by the dispatch that
  // triggered THIS call is consumed by this call (and by no other).
  const grant = deps.steamSession.authTrigger.consumeSteamRefreshLogonGrant()

  // Exit path 0: nothing to sync against. `init()` has ALREADY pushed the
  // cached library to the frontend (RESEARCH Finding 9), so emitting 'idle'
  // renders a populated grid and clears any stale 'syncing'.
  const refuseDeferred = async (): Promise<null> => {
    logInfo(
      `Steam: library refresh deferred — no explicit Refresh and no open Steam session, showing the cached library with no CM logon (trigger=${deps.steamSession.authTrigger.currentTriggerLabel()})`,
      LogPrefix.Steam
    )
    await reconcileInstallState(deps, 'restoreLocal')
    deps.sendFrontendMessage('steamSyncStatus', { status: 'idle' })
    return null
  }

  let release: () => void
  let client: NonNullable<ReturnType<ManagerDeps['steamUser']['getClient']>>
  if (grant && isMac && macSteamPathEnabled()) {
    // D-14: the running Mac Steam client's own owned set first. No lease, no logon, so it cannot
    // sign Friends out. No grant means no attempt (the deferral rule below is unchanged).
    const macSteamId = deps.steamUser.getPersistedSteamId64()
    if (macSteamId) {
      const mac = await tryMacSteamRefresh(deps, macSteamId)
      if (mac.kind === 'done') return mac.exec
      logInfo(
        `Steam Refresh: Mac Steam path unavailable (${mac.reason}), using CM`,
        LogPrefix.Steam
      )
    }
  }
  if (grant) {
    // An inferred store-exit refresh acquires as a plain 'user-refresh' (quick 261114-aqa).
    const inferred = grant === 'store-exit'
    const lease = await deps.steamUser.acquireAuthenticated({
      reason: inferred ? 'user-refresh' : grant
    })
    if (!lease.ok) {
      // steam-sync-false-failed-banner: "not ready" is not one condition. A
      // terminal CM rejection (AccessDenied) schedules no retry; name it.
      const rejection =
        lease.reason === 'logon-rejected'
          ? deps.steamUser.getLogonFailure()
          : null
      logWarning(
        rejection
          ? `Steam rejected the stored-credential logon (${rejection.message}), skipping library refresh`
          : `Steam client not ready (${lease.reason}), skipping library refresh`,
        LogPrefix.Steam
      )
      // UAT 23: a signed-out boot showed no Steam games and
      // `update check apps=0` because the backend map stayed empty here.
      await reconcileInstallState(deps, 'restoreLocal')
      // 34.15 D-07 exit path 1 of 4.
      deps.sendFrontendMessage('steamSyncStatus', {
        status: 'failed',
        reason:
          lease.reason === 'logon-rejected'
            ? 'logon-rejected'
            : 'client-not-ready'
      })
      return null
    }
    release = lease.release
    client = lease.client
  } else {
    const open = await deps.steamUser.acquireOpenAuthenticated('user-refresh')
    if (!open) return refuseDeferred()
    release = open.release
    client = open.client
  }

  try {
    if (!client.steamID) {
      logWarning(
        'Steam client not ready (no steamID), skipping library refresh',
        LogPrefix.Steam
      )
      await reconcileInstallState(deps, 'restoreLocal')
      deps.sendFrontendMessage('steamSyncStatus', {
        status: 'failed',
        reason: 'client-not-ready'
      })
      return null
    }
    // 34.15 D-06/D-07: 'syncing' is emitted only once a usable lease exists,
    // which gives the Steam sync tri-state STRUCTURAL meaning ("a refresh is
    // currently running").
    deps.sendFrontendMessage('steamSyncStatus', { status: 'syncing' })
    return await syncOwnedLibraryRust(deps, client)
  } finally {
    release()
  }
}

/**
 * The install-badge reconciliation (D-01/D-02): triggered by the shell's window-focus frame, not by polling, and
 * flipped only after confirmed ACF data, never optimistically from a click. Since Phase 89 the diff is the owner's
 * (`steamlib_reconcile`, mode `focus`): it reads the native libraries, the Phase 17 bottle and the bridge bottles
 * (native wins, then the bottle, then a bridge copy; a bridge-eligible title consults the bridge alone), changes only
 * the entries whose installed flag, version or install path differ, and pushes those. Here the focus pass is the one
 * call, then the arch check for each native install it flipped (quick 261024-exo).
 */
export async function refreshInstallState(deps: ManagerDeps): Promise<void> {
  await reconcileInstallState(deps, 'focus')
}
