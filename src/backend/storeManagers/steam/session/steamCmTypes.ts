/**
 * Types only; no work at import.
 *
 * Mirrors the `gamelib-steamcm` op arg structs and result shapes (serde camelCase, 64-bit values as
 * decimal strings) for the lease-bound and anonymous channels the TS adapters call. Phase 90 (P-11, 90-19)
 * retired the channels that carried session policy or a token (the licences, personas, redeem, owned-apps
 * and Refresh ops among them): those are `steamsvc_*`, and the crate ops stay for the CLI.
 */
import type {
  RUST_STEAMCM_ANON_PRODUCT_INFO,
  RUST_STEAMCM_CONTENT_SERVERS,
  RUST_STEAMCM_DEPOT_KEY,
  RUST_STEAMCM_MANIFEST_REQUEST_CODE,
  RUST_STEAMCM_PRODUCT_INFO,
  RUST_STEAMCM_STORE_APPDETAILS,
  RUST_STEAMCM_STORE_ENRICH
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { SteamGameInfo } from 'common/types/steam'
import type { SteamMetadataCacheEntry } from '../stores'

/* Moved verbatim from the depot plan model, planModel.ts (90.1-03, Wave 0): the session layer outlives depot/,
 * which 90.1 deletes. */
/** Raw per-server shape client.getContentServers resolves with — the full
 *  field set steam-user's cdn.js actually returns (confirmed by reading
 *  source, widened in diagnostic cycle 4 from a Host/vhost-only declaration).
 *  `usetokenauth` added cycle 7 (steam-install-slow-start): steam-user's own
 *  cdn.js `getContentServers` reduction has this field HARD-CODED commented
 *  out (`//usetokenauth: '1'`) in the installed steam-user@5.3.0 source — so
 *  in practice it is always absent/undefined from every real directory
 *  response observed so far — but is declared as a real field (not assumed
 *  always-false) so a future steam-user version that DOES populate it is
 *  honored automatically by `reduceContentServers`'s `usetokenauth === 1`
 *  check below, matching steam-user's own `contentServer.usetokenauth == 1`
 *  gate exactly.
 *  Named + exported so `reduceContentServers` (depot/contentServers.ts) is directly testable
 *  against fixture data without a live CM round-trip. */
export interface RawContentServer {
  Host?: string
  vhost?: string
  type?: string
  sourceid?: number
  cell?: number
  // Debug/steam-install-slow-start (cycle 8): the directory's REAL response
  // returns `load`/`weightedload` as STRINGS (confirmed via the cycle-4/5
  // RAW JSON dump, e.g. `"weightedload": "130"`), not numbers — widened from
  // `number` to `number | string` to match what steam-user's cdn.js actually
  // hands back. `reduceContentServers` (depot/contentServers.ts) coerces via `Number(...)`
  // (NaN-guarded) before storing into `weightedLoads`.
  load?: number | string
  weightedload?: number | string
  preferred_server?: boolean
  NumEntriesInClientList?: number
  https_support?: string
  usetokenauth?: number
  allowed_app_ids?: number[]
}

/** The channels a lease-bound or anonymous CM client calls (session, sign-in and token ops are not here). */
export type RustSteamCmClientChannel =
  | typeof RUST_STEAMCM_ANON_PRODUCT_INFO
  | typeof RUST_STEAMCM_CONTENT_SERVERS
  | typeof RUST_STEAMCM_DEPOT_KEY
  | typeof RUST_STEAMCM_MANIFEST_REQUEST_CODE
  | typeof RUST_STEAMCM_PRODUCT_INFO
  | typeof RUST_STEAMCM_STORE_APPDETAILS
  | typeof RUST_STEAMCM_STORE_ENRICH

type SteamCmFailureKind =
  | 'leaseUnknown'
  | 'timeout'
  | 'eresult'
  | 'network'
  | 'replaced'
  | 'protocol'
  | 'ambiguous'
  | 'shuttingDown'
  | 'unsupported'
  | 'badAppId'
  | 'http'
  | 'tooLarge'
  | 'parse'

export type SteamCmOpFailure = {
  ok: false
  kind: SteamCmFailureKind
  eresult?: number
}

/** `{ok:true,result}` or `{ok:false,kind,eresult?}`, the envelope every signed-in op returns. */
export type SteamCmOpResult<T> = { ok: true; result: T } | SteamCmOpFailure

/** One `client.licenses` element; only the field production reads is typed. */
export interface SteamCmLicense {
  package_id?: number
}

/** The `getProductInfo` result shape the production callers read (the former steam-user type). */
export interface SteamCmProductInfo {
  apps: Record<
    number,
    { changenumber?: number; missingToken?: boolean; appinfo?: any } // eslint-disable-line @typescript-eslint/no-explicit-any
  >
  packages: Record<number, unknown>
  unknownApps: number[]
  unknownPackages: number[]
}

interface SteamCmProductInfoResult {
  apps?: Record<number, { appinfo?: unknown; missingToken?: boolean }>
  packages?: Record<number, unknown>
  unknownApps?: number[]
  unknownPackages?: number[]
}

interface SteamCmDepotKeyResult {
  eresult: number
  keyHex: string
}

/** `steamcm_store_enrich` result; `entry`/`game` are absent for `noData`. */
interface StoreEnrichResult {
  kind: 'delisted' | 'enriched' | 'noData'
  entry?: SteamMetadataCacheEntry
  game?: SteamGameInfo
}

/** `steamcm_store_appdetails` result (`StoreDetails` in the crate). */
interface StoreDetails {
  delisted: boolean
  data: Record<string, unknown> | null
  storageBytes: number | null
  macMinOs: string | null
  macArch: string | null
}

export type SteamCmArgsFor<C extends RustSteamCmClientChannel> =
  RustInvokeArgsOf<C> extends readonly [infer A] ? A : never

interface SteamCmResultMap {
  steamcm_anon_product_info: SteamCmProductInfoResult
  steamcm_content_servers: RawContentServer[]
  steamcm_depot_key: SteamCmDepotKeyResult
  steamcm_manifest_request_code: { requestCode: string }
  steamcm_product_info: SteamCmProductInfoResult
  steamcm_store_appdetails: StoreDetails
  steamcm_store_enrich: StoreEnrichResult
}

export type SteamCmResultFor<C extends RustSteamCmClientChannel> =
  SteamCmOpResult<SteamCmResultMap[C]>
