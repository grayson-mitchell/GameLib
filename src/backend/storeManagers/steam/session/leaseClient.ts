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
  RUST_STEAMCM_CONTENT_SERVERS,
  RUST_STEAMCM_DEPOT_KEY,
  RUST_STEAMCM_MANIFEST_REQUEST_CODE,
  RUST_STEAMCM_PRODUCT_INFO
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type {
  RawContentServer,
  RustSteamCmClientChannel,
  SteamCmArgsFor,
  SteamCmLicense,
  SteamCmOpFailure,
  SteamCmOpResult,
  SteamCmProductInfo,
  SteamCmResultFor
} from './steamCmTypes'

/** What `getProductInfo` resolves with (the former steam-user shape). */
type ProductInfoResult = SteamCmProductInfo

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
  /** null when the acquire reply carried no readable licence list: unknown, never "owns nothing" (C1/WR-05). */
  licenses: SteamCmLicense[] | null
}

type SteamCmError = Error & {
  eresult?: number
  steamcmKind: SteamCmOpFailure['kind']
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
function unwrapSteamCm<T>(
  channel: RustSteamCmClientChannel,
  r: SteamCmOpResult<T>
): T {
  if (!r.ok) throw toSteamCmError(channel, r)
  return r.result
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
    }
  }
  return client
}
