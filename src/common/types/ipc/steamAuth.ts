import { z } from 'zod'

import type {
  SteamBottleConfig,
  SteamBottleEligibilityVerdict,
  SteamBridgeRouteReason,
  SteamBridgeRouteVerdict
} from '../steam'

import {
  nonEmptyString,
  optionalArg,
  wineInstallationArg,
  type InvokeFns
} from './schemaTypes'

const noArgs = z.tuple([])

/** A Steam appId in the string form callers send (digits only, bounded). */
function steamAppIdArg() {
  return z.string().regex(/^\d{1,10}$/)
}

// SteamBridgeRouteReason, listed so a rename fails the drift guard below.
const BRIDGE_ROUTE_REASONS = [
  'seed',
  'scan-clean',
  'pending-scan',
  'no-steam-api',
  'user-forced-bridge',
  'scan-miss',
  'known-bad',
  'win64-no-shim',
  'user-forced-bottle',
  'failed-this-session'
] as const
// Drift guard both ways: a reason added to or removed from the union fails tsc here.
type ReasonListMatchesUnion =
  SteamBridgeRouteReason extends (typeof BRIDGE_ROUTE_REASONS)[number]
    ? (typeof BRIDGE_ROUTE_REASONS)[number] extends SteamBridgeRouteReason
      ? true
      : never
    : never
const reasonListMatchesUnion: ReasonListMatchesUnion = true
void reasonListMatchesUnion

// Phase 90 (90-15, SC1, D-06): the Steam sign-in, sign-out, redeem, identity, client-setup and synced-at channels
// (`steamStartQR`, `steamPollQR`, `steamPollCredential`, `steamStartCredentials`, `steamSubmitGuard`,
// `getSteamUserInfo`, `checkSteamInstalled`, `getSteamSyncedAt`, `redeemSteamKey`, `steamClientSetupStart`,
// `steamClientSetupRecheck`, and the `logoutSteam` send) are native `steamsvc` channels (nativeChannels.json,
// typed in native.ts); the Rust shell answers them over the Steam services, so none has a zod schema or a sidecar
// handler here.
export const steamAuthAsyncArgs = {
  getSteamInstallSize: z.tuple([steamAppIdArg()]),
  // Phase 17 (17-04): provisions the dedicated Steam CrossOver bottle. Bottled-Steam auth
  // stays opaque (D-04).
  steamBottleProvision: z.tuple([
    optionalArg(
      z.strictObject({
        bottleName: nonEmptyString(256).optional(),
        wineVersion: wineInstallationArg().optional()
      })
    )
  ]),
  isSteamBottleProvisioned: noArgs,
  steamBottleStatus: noArgs,
  // Phase 34.13 (34.13-07): backend-authoritative bottle-eligibility verdict.
  isSteamBottleEligible: z.tuple([nonEmptyString(64)]),
  // Phase 51 Plan 03: composed bridge-vs-bottle route verdict for one game.
  getSteamBridgeRoute: z.tuple([steamAppIdArg(), optionalArg(z.boolean())]),
  // Phase 51 Plan 03: persists the user's own bridge/bottle override.
  setSteamBridgeUserRoute: z.tuple([
    z.strictObject({
      appId: steamAppIdArg(),
      userRoute: z.enum(['bottle', 'bridge']).nullable(),
      acknowledgeReason: z.enum(BRIDGE_ROUTE_REASONS).optional()
    })
  ]),
  // quick-260821-le0: sweeps every recorded install root for a Steam title.
  steamRemoveAllCopies: z.tuple([nonEmptyString(64)]),
  // Phase 34.13 (34.13-07), D-14: persists the install form's chosen wine engine.
  persistBottleWineVersion: z.tuple([wineInstallationArg()])
}

interface SteamAuthAsyncReturns {
  getSteamInstallSize: Promise<string>
  steamBottleProvision: Promise<{
    status: 'done' | 'error'
    error?: string
    errorCode?: 'crossover-missing'
  }>
  isSteamBottleProvisioned: Promise<boolean>
  steamBottleStatus: Promise<
    Pick<SteamBottleConfig, 'provisioned' | 'bottleName'>
  >
  isSteamBottleEligible: Promise<SteamBottleEligibilityVerdict>
  getSteamBridgeRoute: Promise<SteamBridgeRouteVerdict>
  setSteamBridgeUserRoute: Promise<{ ok: boolean; error?: string }>
  steamRemoveAllCopies: Promise<{
    removed: number
    refused: number
    error?: string
  }>
  persistBottleWineVersion: Promise<{
    status: 'done' | 'error'
    error?: string
  }>
}

export type SteamAuthAsync = InvokeFns<
  typeof steamAuthAsyncArgs,
  SteamAuthAsyncReturns
>
