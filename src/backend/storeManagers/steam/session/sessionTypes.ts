/**
 * Phase 90 (D-08, SC3): the session-lease types, relocated unchanged from the deleted `userTypes.ts`. The session
 * shim and the 90.1 depot and install TS name them until their own slice ports. Types only; no work at import.
 */
import type { SteamCmClient } from './leaseClient'

export type AuthSessionReason =
  | 'user-refresh'
  | 'login'
  | 'user-install'
  | 'prescreen'
  | 'redeem'
  | 'shared-redist'
  | 'plan-retry'
  | 'original-restore'

export type AuthSessionRefusal =
  | 'shutting-down'
  | 'not-signed-in'
  | 'token-unreadable'
  | 'token-absent'
  | 'logon-rejected'
  | 'client-not-ready'

export interface AcquireAuthenticatedOpts {
  reason: AuthSessionReason
  appName?: string
}

export type AuthenticatedLease =
  | { ok: true; client: SteamCmClient; release: () => void }
  | { ok: false; reason: AuthSessionRefusal }

export interface OpenAuthenticatedLease {
  client: SteamCmClient
  release: () => void
}
