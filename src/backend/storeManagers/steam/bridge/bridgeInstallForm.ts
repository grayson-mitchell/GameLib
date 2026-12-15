/**
 * The install form's one remaining bridge-and-bottle write (D-51-10/11), moved unchanged out of `installFormIpc.ts`,
 * which 90.2-25 deleted (D-08): `handleSetSteamBridgeUserRoute` (the `setSteamBridgeUserRoute` channel: the user's
 * bridge/bottle override and the notice acknowledgement), registered by `sidecar/steamAuthFlowRegistration.ts`. The
 * install form's read, `isSteamBottleEligible`, is Rust's (90.2-22), and so is its engine write,
 * `persistBottleWineVersion` (96.3-09: the shape checks, the provenance check against the detected engines and the
 * rebuilt object, in `steamlaunch_dispatch.rs`). Its schedule row is in `steamLaunchShimSchedule.test.ts`.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { SteamBridgeRouteReason } from 'common/types/steam'
import { logWarning, LogPrefix } from 'backend/logger'
import type { SteamStoresDeps } from '../library/installRoot'
import { NOTICE_REASONS } from './bridgeRoute'
import {
  setBridgeUserRoute,
  setBridgeNoticeAcknowledged
} from './bridgeVerdict'
import { NUMERIC_APP_ID } from '../gameConstants'

/**
 * D-51-10/11 (Plan 13): the validation core for the `setSteamBridgeUserRoute`
 * channel -- persists (or removes) the user's own bridge/bottle override
 * and, when `acknowledgeReason` is present, records which notice the user
 * just dismissed/accepted. Takes `unknown`, not a typed object (T-51-10): the
 * renderer payload is untrusted at runtime despite its `common/types/ipc.ts`
 * contract.
 *
 * Every rejection below returns BEFORE either `bridgeVerdict.ts` writer runs
 * -- no partial write on a structurally invalid payload (T-51-30).
 *
 * `acknowledgeReason` is validated against `NOTICE_REASONS`
 * (`bridge/bridgeRoute.ts`) rather than the full `SteamBridgeRouteReason`
 * union: only the three reasons that ever drive a notice/dialog
 * ('known-bad', 'scan-miss', 'win64-no-shim') are legitimate acknowledgement
 * targets -- a reason like 'seed' can never have been shown as a notice, so
 * accepting it here would let an acknowledgement be recorded for a dialog
 * that was never displayed.
 */
export async function handleSetSteamBridgeUserRoute(
  deps: SteamStoresDeps,
  raw: unknown
): Promise<{ ok: boolean; error?: string }> {
  if (typeof raw !== 'object' || raw === null) {
    logWarning(
      'handleSetSteamBridgeUserRoute: rejected a non-object payload (T-51-30)',
      LogPrefix.Steam
    )
    return { ok: false, error: 'invalid-payload' }
  }

  const candidate = raw as Record<string, unknown>
  const { appId, userRoute, acknowledgeReason } = candidate

  if (typeof appId !== 'string' || !NUMERIC_APP_ID.test(appId)) {
    logWarning(
      'handleSetSteamBridgeUserRoute: rejected a non-string or non-numeric appId (T-51-30)',
      LogPrefix.Steam
    )
    return { ok: false, error: 'invalid-appId' }
  }

  if (userRoute !== 'bottle' && userRoute !== 'bridge' && userRoute !== null) {
    logWarning(
      'handleSetSteamBridgeUserRoute: rejected an invalid userRoute (T-51-30)',
      LogPrefix.Steam
    )
    return { ok: false, error: 'invalid-userRoute' }
  }

  if (acknowledgeReason !== undefined) {
    if (
      typeof acknowledgeReason !== 'string' ||
      !NOTICE_REASONS.includes(acknowledgeReason as SteamBridgeRouteReason)
    ) {
      logWarning(
        'handleSetSteamBridgeUserRoute: rejected an acknowledgeReason outside the notice reasons (T-51-30)',
        LogPrefix.Steam
      )
      return { ok: false, error: 'invalid-acknowledgeReason' }
    }
  }

  setBridgeUserRoute(deps, appId, userRoute === null ? undefined : userRoute)
  if (typeof acknowledgeReason === 'string') {
    setBridgeNoticeAcknowledged(deps, appId, acknowledgeReason)
  }

  return { ok: true }
}
