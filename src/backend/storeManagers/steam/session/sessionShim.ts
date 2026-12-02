import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { RUST_STEAMCM_SESSION_RELEASE } from 'common/types/sidecarTransport'
import type { SignInProbeOutcome } from 'common/signInState'
import type { SteamCmClient } from '../cm/SteamCmClient'
import { createRustCmClient } from '../cm/RustCmClient'
import { createLiveLeaseClient } from '../cm/liveLeaseClient'
import type { SteamCmLicense } from '../cm/steamCmTypes'
import type { SteamStoresDeps } from '../library/installRoot'
import type {
  AcquireAuthenticatedOpts,
  AuthSessionReason,
  AuthSessionRefusal,
  AuthenticatedLease,
  OpenAuthenticatedLease
} from '../userTypes'
import {
  steamsvcProbeCredential,
  steamsvcSessionAcquire,
  steamsvcSessionAcquireOpen,
  type SteamsvcAcquireReply
} from './steamsvcShims'

/**
 * The surviving TypeScript face of the Steam session (Phase 90, P-01). Every member the TS that is still to port calls
 * on the old `SteamUser` is here, backed by one Rust call (`steamsvc_*`) or by a read of the config mirror. It holds
 * NO session policy: the token read, the logon, the credential verdict, the shutdown and sign-out fences and the
 * idle close are `gamelib-steamsvc`'s. It reads and returns no token (T-90-49) and imports nothing from the token
 * store.
 *
 * The one piece of TS state is the lease table: the leases this process holds on the Rust CM session, in acquisition
 * order, so `getClient()` can answer synchronously. `getClient()` hands out one client bound to no lease, which sends
 * each call over the latest held lease at the moment of the call (79-REVIEW C1/CR-01: a caller holding its own lease
 * keeps working when a different lease it happened to be handed, a concurrent Refresh's, is released). A call with no
 * lease held fails `leaseUnknown`, the failure Rust gives a released lease. The table is per shim, not module state.
 *
 * Logging names the reason and the refusal only, never an argument or a result. Sidecar exit contract: no timer,
 * socket or child, nothing at load, and a release is fire-and-forget over the existing transport.
 */

/** The credential refusal the last acquire ended with, as the Rust CM reported it: a kind and an `eresult`. */
type SteamLogonFailure = { message: string; eresult?: number }

export interface SteamSessionShim {
  /** Leases the authenticated session, opening it when it is not open. One `steamsvc_session_acquire`. */
  acquireAuthenticated(
    opts: AcquireAuthenticatedOpts
  ): Promise<AuthenticatedLease>
  /** A lease on a session that is ALREADY open, or null: never opens one. One `steamsvc_session_acquire_open`. */
  acquireOpenAuthenticated(
    reason: AuthSessionReason
  ): Promise<OpenAuthenticatedLease | null>
  /** The live client over the latest held lease, or null when none is held. */
  getClient(): SteamCmClient | null
  /** The credential refusal the last acquire ended with, or null. */
  getLogonFailure(): SteamLogonFailure | null
  /** configStore `userData.steamId` when it is a numeric SteamID64 string. */
  getPersistedSteamId64(): string | undefined
  /** The config mirror's `isLoggedIn`. */
  isLoggedIn(): boolean
  /** The boot sign-in probe verdict; Rust reads the keyring. One `steamsvc_probe_credential`. */
  probeCredentialPresence(): Promise<SignInProbeOutcome>
  /** Forget every held lease without telling Rust (Rust fences a sign-out; shutdown skips IPC). */
  dropLeases(): void
  /** Stdin EOF: drops the leases. No IPC, the shell owns the teardown. */
  releaseForShutdown(): Promise<void>
}

export type SteamSessionShimDeps = {
  rustInvoke: RustInvokeDeps
  stores: SteamStoresDeps['stores']
}

/** True for the six refusal words the session policy may answer (a word it does not know is client-not-ready). */
function isRefusal(word: unknown): word is AuthSessionRefusal {
  switch (word) {
    case 'shutting-down':
    case 'not-signed-in':
    case 'token-unreadable':
    case 'token-absent':
    case 'logon-rejected':
    case 'client-not-ready':
      return true
    default:
      return false
  }
}

/** Narrows what Rust answered; anything malformed is a plain refusal, never a thrown error or a half-built lease. */
function parseAcquireReply(raw: unknown): SteamsvcAcquireReply {
  if (typeof raw !== 'object' || raw === null) return { ok: false }
  const r = raw as Record<string, unknown>
  if (r.ok === true) {
    if (typeof r.leaseId !== 'number' || typeof r.steamId !== 'string') {
      return { ok: false }
    }
    return {
      ok: true,
      leaseId: r.leaseId,
      steamId: r.steamId,
      licenses: Array.isArray(r.licenses)
        ? (r.licenses as SteamCmLicense[])
        : null
    }
  }
  const refusal = isRefusal(r.refusal) ? r.refusal : undefined
  const f = r.logonFailure as { kind?: unknown } | null | undefined
  const failure =
    typeof f === 'object' && f !== null && typeof f.kind === 'string'
      ? (f as { kind: string; eresult?: number | null })
      : undefined
  return {
    ok: false,
    ...(refusal ? { refusal } : {}),
    ...(failure ? { logonFailure: failure } : {})
  }
}

const errName = (err: unknown): string =>
  err instanceof Error ? err.name : typeof err

export function createSteamSessionShim(
  deps: SteamSessionShimDeps
): SteamSessionShim {
  const { rustInvoke, stores } = deps
  // Leases held on the Rust CM session, keyed by lease id, in acquisition order. getClient() answers from here.
  const leases = new Map<number, SteamCmClient>()
  // The last acquire refusal's logon failure; cleared by the next acquire.
  let logonFailure: SteamLogonFailure | null = null

  const latestLease = (): SteamCmClient | null => {
    let last: SteamCmClient | null = null
    for (const c of leases.values()) last = c
    return last
  }
  const live = createLiveLeaseClient(latestLease)

  const release = (leaseId: number): void => {
    leases.delete(leaseId)
    rustInvoke
      .requestRustInvoke(RUST_STEAMCM_SESSION_RELEASE, [{ leaseId }])
      .catch((err: unknown) => {
        logWarning(
          `Steam: the Rust CM lease release failed (${errName(err)})`,
          LogPrefix.Steam
        )
      })
  }

  /** An idempotent release for one lease: the second call sends nothing. */
  const makeRelease = (leaseId: number): (() => void) => {
    let released = false
    return () => {
      if (released) return
      released = true
      release(leaseId)
    }
  }

  const bind = (grant: {
    leaseId: number
    steamId: string
    licenses: SteamCmClient['licenses']
  }): SteamCmClient => {
    const client = createRustCmClient(rustInvoke, grant)
    leases.set(grant.leaseId, client)
    return client
  }

  return {
    async acquireAuthenticated(opts) {
      logonFailure = null
      let reply: SteamsvcAcquireReply
      try {
        reply = parseAcquireReply(
          await steamsvcSessionAcquire(rustInvoke, opts)
        )
      } catch (err) {
        logWarning(
          `Steam: the Rust CM session acquire failed (${errName(err)})`,
          LogPrefix.Steam
        )
        return { ok: false, reason: 'client-not-ready' }
      }
      if (!reply.ok) {
        const refusal = reply.refusal ?? 'client-not-ready'
        if (refusal === 'logon-rejected' && reply.logonFailure) {
          logonFailure = {
            message: reply.logonFailure.kind,
            ...(typeof reply.logonFailure.eresult === 'number'
              ? { eresult: reply.logonFailure.eresult }
              : {})
          }
        }
        return { ok: false, reason: refusal }
      }
      return {
        ok: true,
        client: bind(reply),
        release: makeRelease(reply.leaseId)
      }
    },

    async acquireOpenAuthenticated(reason) {
      let reply: SteamsvcAcquireReply
      try {
        reply = parseAcquireReply(
          await steamsvcSessionAcquireOpen(rustInvoke, reason)
        )
      } catch {
        return null
      }
      if (!reply.ok) return null
      const client = bind(reply)
      logInfo(
        `[Steam] CM session reused mode=authenticated reason=${reason}`,
        LogPrefix.Steam
      )
      return { client, release: makeRelease(reply.leaseId) }
    },

    getClient: () => (leases.size > 0 ? live : null),

    getLogonFailure: () => logonFailure,

    getPersistedSteamId64() {
      const steamId =
        stores.steam.configStore.get_nodefault('userData')?.steamId
      return typeof steamId === 'string' && /^\d+$/.test(steamId)
        ? steamId
        : undefined
    },

    isLoggedIn: () =>
      Boolean(stores.steam.configStore.get_nodefault('isLoggedIn')),

    async probeCredentialPresence() {
      const outcome = await steamsvcProbeCredential(rustInvoke)
      return outcome === 'healthy' || outcome === 'expired'
        ? outcome
        : 'unknown'
    },

    dropLeases() {
      leases.clear()
    },

    releaseForShutdown() {
      // No IPC: the shell's stdin-EOF / exit hook owns the Rust session teardown, and a rustInvoke here would
      // race the closing transport.
      leases.clear()
      return Promise.resolve()
    }
  }
}
