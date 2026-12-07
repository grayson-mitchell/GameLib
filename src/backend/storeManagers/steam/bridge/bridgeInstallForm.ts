/**
 * The install form's two bridge-and-bottle writes (D-14, D-51-10/11), moved unchanged out of `installFormIpc.ts`, which
 * 90.2-25 deleted (D-08): `persistInstallFormWineVersion` (the `persistBottleWineVersion` channel: the bottle engine,
 * validated and provenance-checked before `bottle.ts` persists it) and `handleSetSteamBridgeUserRoute` (the
 * `setSteamBridgeUserRoute` channel: the user's bridge/bottle override and the notice acknowledgement). Both are
 * registered by `sidecar/steamAuthFlowRegistration.ts`. The install form's read, `isSteamBottleEligible`, is Rust's
 * (90.2-22). Scheduled: `deletedBy: 96`, with the bottle helper whose store they write.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { SendFrontendMessage } from '../../../host/frontendMessage'
import type { WineInstallation } from 'common/types'
import type { SteamBridgeRouteReason } from 'common/types/steam'
import type { GlobalConfigSlice } from 'backend/config'
import { logWarning, LogPrefix } from 'backend/logger'
import type { ProcessRunner } from 'backend/process/types'
import type { AppPaths } from 'backend/process/context'
import type { SteamStoresDeps } from '../library/installRoot'
import type { SteamBottle } from '../bottle'
import { NOTICE_REASONS } from './bridgeRoute'
import {
  setBridgeUserRoute,
  setBridgeNoticeAcknowledged
} from './bridgeVerdict'
import { NUMERIC_APP_ID } from '../gameConstants'

const WINE_INSTALLATION_TYPES = [
  'wine',
  'proton',
  'crossover',
  'toolkit'
] as const
type WineInstallationType = (typeof WINE_INSTALLATION_TYPES)[number]

/**
 * D-14: validates an untrusted renderer payload and, only when it
 * structurally matches a `WineInstallation`, rebuilds a FRESH object from
 * known fields only and persists it via `bottle.ts`'s existing
 * `persistBottleWineVersion()` primitive — never forwarding the renderer's
 * object by reference. Forwarding it would let an unknown key ride along,
 * get persisted, and later surface again through `getSteamBottleSettings()`
 * inside a `GameSettings`.
 *
 * Takes `unknown`, not `WineInstallation`, for the same reason
 * `redeemSteamKey`'s main-process guard does (`main.ts:888-897`): the value
 * crosses a trust boundary, and its compile-time type is not something the
 * renderer can be held to at runtime.
 *
 * Deliberately does NOT reject a `'toolkit'` (GPTK) engine, or any other
 * non-CrossOver engine — backend engine rejection is an explicitly Deferred
 * Idea (CONTEXT.md `<deferred>`; D-16 is a frontend-only filter, and the
 * folded GPTK todo's backend half stays open). Do not harden this into scope
 * creep.
 *
 * 34.13 review A-04 / A-15 — PROVENANCE, which is a different question from
 * TYPE and is why the `type: 'crossover'` fast-path added by 539bc979c does
 * not close this. Everything this seam validated was SHAPE, so
 * `{ bin: '/Users/x/Downloads/anything', name: 'X', type: 'crossover' }` was
 * accepted, persisted DURABLY into `steamBottleConfigStore`, and then spawned
 * on the next bottled Steam operation: `getSteamBottleSettings()` hands it to
 * `runWineCommand`, `launcher.ts` does `wineVersion.bin.replaceAll("'", '')`
 * and spawns it, and `wineserver` is spawned with no existence check at all.
 * `validWine()` is purely `existsSync(bin)` — it proves the file is THERE,
 * never that GameLib discovered it. Every legitimate value on this path comes
 * from `getAlternativeWine()`, so membership in that list is the check that
 * was missing.
 *
 * FAILS CLOSED, and that is safe here rather than a wedge: refusing the
 * persist degrades to exactly the behaviour D-15 already guarantees — the
 * guided bottle setup derives its own engine when nothing was persisted —
 * which is what `SteamDialog.handleInstall`'s own comment states as the
 * contract for a failed persist. So an empty or unavailable detection list
 * costs the user nothing beyond re-choosing.
 *
 * Async because `getAlternativeWine()` is. Both registrations
 * (`main.ts`, `sidecar/steamAuthFlowRegistration.ts`) already wrap the call in
 * an `async` handler that `return`s it, so the returned promise is awaited by
 * the IPC layer with no call-site change — the "signature change ripples
 * through two runtime registrations" concern recorded when A-04 was skipped
 * does not apply.
 *
 * Never logs the submitted `bin` path — a rejection names the failing field,
 * never the submitted value.
 */
export async function persistInstallFormWineVersion(
  deps: {
    runner: Pick<ProcessRunner, 'run'>
    config: Pick<GlobalConfigSlice, 'getAlternativeWine'>
    paths: Pick<AppPaths, 'toolsPath' | 'userHome' | 'configPath'>
    steamBottle: Pick<SteamBottle, 'persistBottleWineVersion'>
    sendFrontendMessage: SendFrontendMessage
  },
  input: unknown
): Promise<{
  status: 'done' | 'error'
  error?: string
}> {
  if (typeof input !== 'object' || input === null) {
    logWarning(
      'persistInstallFormWineVersion: rejected a non-object payload (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-payload' }
  }

  const candidate = input as Record<string, unknown>
  const { bin, name, type, lib, lib32, wineserver } = candidate

  if (typeof bin !== 'string' || bin.length === 0) {
    logWarning(
      'persistInstallFormWineVersion: rejected payload with an invalid "bin" field (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-bin' }
  }
  if (typeof name !== 'string' || name.length === 0) {
    logWarning(
      'persistInstallFormWineVersion: rejected payload with an invalid "name" field (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-name' }
  }
  if (
    typeof type !== 'string' ||
    !WINE_INSTALLATION_TYPES.includes(type as WineInstallationType)
  ) {
    logWarning(
      'persistInstallFormWineVersion: rejected payload with an invalid "type" field (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-type' }
  }
  if (lib !== undefined && typeof lib !== 'string') {
    logWarning(
      'persistInstallFormWineVersion: rejected payload with an invalid "lib" field (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-lib' }
  }
  if (lib32 !== undefined && typeof lib32 !== 'string') {
    logWarning(
      'persistInstallFormWineVersion: rejected payload with an invalid "lib32" field (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-lib32' }
  }
  if (wineserver !== undefined && typeof wineserver !== 'string') {
    logWarning(
      'persistInstallFormWineVersion: rejected payload with an invalid "wineserver" field (T-34.13-07-02)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'invalid-wineserver' }
  }

  // PROVENANCE (A-04/A-15): the `bin` must be one GameLib itself detected.
  // A rejecting/throwing detector is treated as "cannot vouch" and fails
  // closed — see this function's own JSDoc for why that degrades safely.
  let detected: WineInstallation[]
  try {
    detected = await deps.config.getAlternativeWine({
      runner: deps.runner,
      paths: deps.paths,
      sendFrontendMessage: deps.sendFrontendMessage
    })
  } catch (error) {
    logWarning(
      `persistInstallFormWineVersion: could not enumerate detected wine engines, refusing to persist (${String(
        error
      )})`,
      LogPrefix.Steam
    )
    return { status: 'error', error: 'unknown-bin' }
  }
  if (!detected.some((engine) => engine.bin === bin)) {
    logWarning(
      'persistInstallFormWineVersion: rejected a payload whose "bin" is not among the engines GameLib detected (T-34.13-07-02 provenance half)',
      LogPrefix.Steam
    )
    return { status: 'error', error: 'unknown-bin' }
  }

  const rebuilt: WineInstallation = {
    bin,
    name,
    type: type as WineInstallationType
  }
  if (lib !== undefined) rebuilt.lib = lib
  if (lib32 !== undefined) rebuilt.lib32 = lib32
  if (wineserver !== undefined) rebuilt.wineserver = wineserver

  deps.steamBottle.persistBottleWineVersion(rebuilt)
  return { status: 'done' }
}

/**
 * D-51-10/11 (Plan 13): the validation core for the `setSteamBridgeUserRoute`
 * channel -- persists (or removes) the user's own bridge/bottle override
 * and, when `acknowledgeReason` is present, records which notice the user
 * just dismissed/accepted. Takes `unknown`, not a typed object (same T-51-10
 * posture as `persistInstallFormWineVersion` above): the renderer payload is
 * untrusted at runtime despite its `common/types/ipc.ts` contract.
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
