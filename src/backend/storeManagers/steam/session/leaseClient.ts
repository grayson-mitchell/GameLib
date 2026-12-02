/**
 * Phase 90 (D-08, SC3): the lease-bound and anonymous Steam CM client, relocated unchanged in behaviour
 * from the deleted `cm/` directory (`SteamCmClient.ts`, `RustCmClient.ts`, `liveLeaseClient.ts`,
 * `rustSteamCm.ts`, `RustAnonClient.ts`). The session shim and the 90.1 depot and install TS call it until
 * their own slice ports.
 *
 * `SteamCmClient` is the exact subset of steam-user's client that production calls, in steam-user's own call
 * shapes (Phase 79, D-03, D-18). `createRustCmClient` backs it with one Rust CM lease: every method is one
 * `invokeSteamCm` carrying the lease id. A failed op becomes an `Error` shaped like steam-user's (`.eresult`
 * when the CM sent one), so existing catch blocks keep working.
 *
 * Exit contract: no timers, no handles, no work at import.
 * Logging: errors carry the channel, the kind and the eresult only, never args or results; they carry refresh
 * tokens, passwords, guard codes, product keys and request codes. The debug line names the channel only.
 */
import { logDebug, logError, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  RUST_STEAMCM_ANON_PRODUCT_INFO,
  RUST_STEAMCM_CONTENT_SERVERS,
  RUST_STEAMCM_DEPOT_KEY,
  RUST_STEAMCM_MANIFEST_REQUEST_CODE,
  RUST_STEAMCM_OWNED_APPS,
  RUST_STEAMCM_PERSONAS,
  RUST_STEAMCM_PRODUCT_INFO,
  RUST_STEAMCM_REDEEM_KEY
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RawContentServer } from '../depot/planModel'
import type {
  RustSteamCmClientChannel,
  SteamCmArgsFor,
  SteamCmLicense,
  SteamCmOpFailure,
  SteamCmOpResult,
  SteamCmProductInfo,
  SteamCmResultFor,
  SteamCmUserOwnedApps
} from './steamCmTypes'

/** What `getProductInfo` resolves with (the former steam-user shape). */
type ProductInfoResult = SteamCmProductInfo

/** A SteamID object or its 64-bit decimal string, as steam-user accepts. */
type SteamIdLike = { getSteamID64(): string } | string

export interface SteamCmClient {
  steamID: { getSteamID64(): string; toString(): string } | null
  /** null when the lease's licence list could not be read: unknown, never "owns nothing" (C1/WR-05). */
  licenses: SteamCmLicense[] | null
  getProductInfo(
    apps: number[],
    packages: number[],
    inclTokens?: boolean
  ): Promise<ProductInfoResult>
  getDepotDecryptionKey(
    appId: number,
    depotId: number,
    callback: (err: Error | null, key: Buffer) => void
  ): void
  getContentServers(
    appId: number,
    callback: (err: Error | null, servers: RawContentServer[]) => void
  ): void
  getManifestRequestCode(
    appId: number,
    depotId: number,
    manifestId: string,
    branch: string
  ): Promise<{ requestCode: unknown }>
  /**
   * No production caller: Refresh reads the owned set through `steamsvc_refresh`. Kept as the TS
   * face of `steamcm_owned_apps`, which the golden parity test drives. The Rust op has no app
   * filter, so the options carry none: steam-user's `filterAppids` was dropped rather than
   * silently ignored (79-REVIEW C1/IN-01).
   */
  getUserOwnedApps(
    steamID: SteamIdLike,
    options?: {
      includePlayedFreeGames?: boolean
      includeFreeSub?: boolean
    }
  ): Promise<SteamCmUserOwnedApps>
  getPersonas(
    steamids: SteamIdLike[]
  ): Promise<{ personas: Record<string, { player_name?: string }> }>
  redeemKey(key: string): Promise<{
    purchaseResultDetails: number
    packageList: Record<string, string>
  }>
}

/**
 * The one typed rustInvoke call for the lease-bound and anonymous CM channels. A rejection
 * propagates; the adapters own the mapping of `{ok:false}` results to errors.
 */
export function invokeSteamCm<C extends RustSteamCmClientChannel>(
  deps: RustInvokeDeps,
  channel: C,
  args: SteamCmArgsFor<C>
): Promise<SteamCmResultFor<C>> {
  logDebug(`[steamcm] rust ${channel}`, LogPrefix.Steam)
  return deps.requestRustInvoke(channel, [
    args
  ] as unknown as RustInvokeArgsOf<C>) as Promise<SteamCmResultFor<C>>
}

export interface RustCmLease {
  leaseId: number
  /** The account's 64-bit SteamID as a decimal string. */
  steamId: string
  /** null when steamcm_licenses failed: unknown, never "owns nothing" (C1/WR-05). */
  licenses: SteamCmLicense[] | null
}

type SteamCmError = Error & {
  eresult?: number
  steamcmKind: SteamCmOpFailure['kind']
  purchaseResultDetails?: number
  packageList?: Record<string, string>
}

function toSteamCmError(
  channel: RustSteamCmClientChannel,
  failure: SteamCmOpFailure
): SteamCmError {
  const err = new Error(
    `steamcm ${channel} failed: ${failure.kind}`
  ) as SteamCmError
  err.steamcmKind = failure.kind
  if (typeof failure.eresult === 'number') err.eresult = failure.eresult
  return err
}

/** Unwraps `{ok:true,result}`; a failure rejects with {@link toSteamCmError}. */
export function unwrapSteamCm<T>(
  channel: RustSteamCmClientChannel,
  r: SteamCmOpResult<T>
): T {
  if (!r.ok) throw toSteamCmError(channel, r)
  return r.result
}

function steamIdString(id: SteamIdLike): string {
  return typeof id === 'string' ? id : id.getSteamID64()
}

function toCallback<T>(
  p: Promise<T>,
  cb: (err: Error | null, value: T) => void
): void {
  p.then(
    (v) => cb(null, v),
    (e: unknown) =>
      cb(e instanceof Error ? e : new Error(String(e)), undefined as T)
  ).catch((e: unknown) => {
    logError(
      ['steamcm callback threw:', e instanceof Error ? e.name : typeof e],
      LogPrefix.Steam
    )
  })
}

export function createRustCmClient(
  deps: RustInvokeDeps,
  lease: RustCmLease
): SteamCmClient {
  const { leaseId, steamId } = lease
  const client: SteamCmClient = {
    steamID: { getSteamID64: () => steamId, toString: () => steamId },
    licenses: lease.licenses,

    async getProductInfo(apps, packages, inclTokens = false) {
      const r = await invokeSteamCm(deps, RUST_STEAMCM_PRODUCT_INFO, {
        leaseId,
        apps,
        packages,
        inclTokens
      })
      return unwrapSteamCm(
        RUST_STEAMCM_PRODUCT_INFO,
        r
      ) as unknown as SteamCmProductInfo
    },

    getDepotDecryptionKey(appId, depotId, callback) {
      toCallback(
        invokeSteamCm(deps, RUST_STEAMCM_DEPOT_KEY, {
          leaseId,
          appId,
          depotId
        }).then((r) =>
          Buffer.from(unwrapSteamCm(RUST_STEAMCM_DEPOT_KEY, r).keyHex, 'hex')
        ),
        callback
      )
    },

    getContentServers(appId, callback) {
      toCallback(
        invokeSteamCm(deps, RUST_STEAMCM_CONTENT_SERVERS, {
          leaseId,
          appId
        }).then((r) => unwrapSteamCm(RUST_STEAMCM_CONTENT_SERVERS, r)),
        callback
      )
    },

    async getManifestRequestCode(appId, depotId, manifestId, branch) {
      const r = await invokeSteamCm(deps, RUST_STEAMCM_MANIFEST_REQUEST_CODE, {
        leaseId,
        appId,
        depotId,
        manifestId,
        branch
      })
      return unwrapSteamCm(RUST_STEAMCM_MANIFEST_REQUEST_CODE, r)
    },

    async getUserOwnedApps(id, opts) {
      const r = await invokeSteamCm(deps, RUST_STEAMCM_OWNED_APPS, {
        leaseId,
        steamId: steamIdString(id),
        includeAppinfo: true,
        includePlayedFreeGames: opts?.includePlayedFreeGames ?? false,
        includeFreeSub: opts?.includeFreeSub ?? false,
        skipUnvettedApps: true
      })
      return unwrapSteamCm(
        RUST_STEAMCM_OWNED_APPS,
        r
      ) as unknown as SteamCmUserOwnedApps
    },

    async getPersonas(ids) {
      const r = await invokeSteamCm(deps, RUST_STEAMCM_PERSONAS, {
        leaseId,
        steamIds: ids.map(steamIdString)
      })
      return unwrapSteamCm(RUST_STEAMCM_PERSONAS, r)
    },

    async redeemKey(key) {
      const r = await invokeSteamCm(deps, RUST_STEAMCM_REDEEM_KEY, {
        leaseId,
        key
      })
      const res = unwrapSteamCm(RUST_STEAMCM_REDEEM_KEY, r)
      if (res.eresult !== 1) {
        // steam-user rejects a non-OK reply with the purchase verdict on the error.
        const err = toSteamCmError(RUST_STEAMCM_REDEEM_KEY, {
          ok: false,
          kind: 'eresult',
          eresult: res.eresult
        })
        err.purchaseResultDetails = res.purchaseResultDetails
        err.packageList = res.packageList
        throw err
      }
      return {
        purchaseResultDetails: res.purchaseResultDetails,
        packageList: res.packageList
      }
    }
  }
  return client
}

/**
 * A client that is not bound to one lease: every call goes through whichever lease is held at the
 * moment of the call. `SteamUser.getClient()` hands this out (review 79 C1/CR-01), so a caller that
 * holds its own lease (an install) keeps working when a different lease it happened to be handed
 * (a concurrent Refresh's) is released. Without a held lease a call fails as `leaseUnknown`, the
 * same failure the Rust session gives a released lease.
 */
export function createLiveLeaseClient(
  current: () => SteamCmClient | null
): SteamCmClient {
  const noLease = (): Error =>
    Object.assign(new Error('steamcm: no Steam CM lease is held'), {
      steamcmKind: 'leaseUnknown' as const
    })
  const pick = (): SteamCmClient => {
    const c = current()
    if (!c) throw noLease()
    return c
  }
  return {
    get steamID() {
      return current()?.steamID ?? null
    },
    get licenses() {
      return current()?.licenses ?? null
    },
    getProductInfo: async (...a) => pick().getProductInfo(...a),
    getDepotDecryptionKey(appId, depotId, callback) {
      const c = current()
      if (!c) return callback(noLease(), Buffer.alloc(0))
      c.getDepotDecryptionKey(appId, depotId, callback)
    },
    getContentServers(appId, callback) {
      const c = current()
      if (!c) return callback(noLease(), [])
      c.getContentServers(appId, callback)
    },
    getManifestRequestCode: async (...a) => pick().getManifestRequestCode(...a),
    getUserOwnedApps: async (...a) => pick().getUserOwnedApps(...a),
    getPersonas: async (...a) => pick().getPersonas(...a),
    redeemKey: async (...a) => pick().redeemKey(...a)
  }
}

/** The anonymous PICS client's face: no lease, no credential; the Rust anon actor owns its connection (Phase 79, D-04). */
export interface RustAnonPicsClient {
  getProductInfo(
    apps: number[],
    packages: number[],
    inclTokens?: boolean
  ): Promise<{
    apps?: Record<number, { appinfo?: unknown; missingToken?: boolean }>
    unknownApps?: number[]
  }>
}

export function createRustAnonClient(deps: RustInvokeDeps): RustAnonPicsClient {
  return {
    async getProductInfo(apps, packages, inclTokens = false) {
      const r = await invokeSteamCm(deps, RUST_STEAMCM_ANON_PRODUCT_INFO, {
        apps,
        packages,
        inclTokens
      })
      return unwrapSteamCm(RUST_STEAMCM_ANON_PRODUCT_INFO, r)
    }
  }
}
