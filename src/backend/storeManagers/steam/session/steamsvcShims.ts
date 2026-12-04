import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMSVC_ENSURE_CLIENT_READY,
  RUST_STEAMSVC_NOTE_AUTH_TRIGGER,
  RUST_STEAMSVC_NOTE_REFRESH_TRIGGER,
  RUST_STEAMSVC_PROBE_CREDENTIAL,
  RUST_STEAMSVC_REFRESH,
  RUST_STEAMSVC_SESSION_ACQUIRE,
  RUST_STEAMSVC_SESSION_ACQUIRE_OPEN
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamCmLicense } from './steamCmTypes'
import type {
  AcquireAuthenticatedOpts,
  AuthSessionReason,
  AuthSessionRefusal
} from './sessionTypes'

/**
 * The typed async shims over Rust's Steam services (`gamelib-steamsvc`, Phase 90, P-01, D-07). The Steam session policy
 * (the token read, the logon, the verdict, the trigger gates, the whole Refresh) is Rust's; the TypeScript that is
 * left under `steam/session/` is the thin layer the later-phase TS (90.1 depot and install, 90.2 launch and adoption,
 * 94 sign-in probe, 95 to 98 bridge and the shell cutover) calls until its own slice ports.
 *
 * Each shim is exactly one returned typed `requestRustInvoke(RUST_STEAMSVC_*)` call (the 86 shape rule, enforced by
 * `steamServicesShimSchedule.test.ts`): no second call, no statement before it, arguments built only from the shim's
 * parameters. A rejection from Rust propagates; whether to fail soft is the caller's.
 *
 * None of these takes or returns a refresh token (T-90-49): the stored credential never leaves Rust. A shim answers
 * `Promise<unknown>`, the type of the transport; the reply shape each channel documents is named beside it, and the
 * caller that reads it narrows it (`sessionShim.ts` does so for the acquire pair).
 *
 * Each shim is a row in `steamServicesShimSchedule.test.ts` with the phase that deletes it. No timer, no handle and
 * nothing at load (the sidecar exit contract).
 */

/** The ok reply of `steamsvc_session_acquire` and `steamsvc_session_acquire_open`. */
type SteamsvcAcquireGrant = {
  ok: true
  leaseId: number
  /** The account's 64-bit SteamID as a decimal string. */
  steamId: string
  /** null when the licence list could not be read: unknown, never "owns nothing" (79 C1/WR-05). */
  licenses: SteamCmLicense[] | null
}

/** The refusal reply: `refusal` is absent when Rust named none. Rust also names the failure of a `logon-rejected`, which nothing in TS reads. */
type SteamsvcAcquireRefusal = {
  ok: false
  refusal?: AuthSessionRefusal
}

/** What `steamsvc_session_acquire` answers (and `steamsvc_session_acquire_open`, whose refusal carries nothing). */
export type SteamsvcAcquireReply = SteamsvcAcquireGrant | SteamsvcAcquireRefusal

/** One of the six triggers a TS caller may note; `boot-probe` is not one (only the probe op notes it, T-49-16). */
export type SteamsvcAuthTrigger = RustInvokeArgsOf<
  typeof RUST_STEAMSVC_NOTE_AUTH_TRIGGER
>[0]['trigger']

/** The roots and in-flight set only TS can compute, which one Refresh needs (P-04). */
export type SteamsvcRefreshCall = RustInvokeArgsOf<
  typeof RUST_STEAMSVC_REFRESH
>[0]

/**
 * Leases an authenticated CM session, opening it when it is not already open. Answers a
 * {@link SteamsvcAcquireReply}: `{ ok: true, leaseId, steamId, licenses }` or `{ ok: false, refusal }`.
 */
export async function steamsvcSessionAcquire(
  rust: RustInvokeDeps,
  opts: AcquireAuthenticatedOpts
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_SESSION_ACQUIRE, [opts])
}

/** Leases a session that is already open, never opening one. Answers the acquire's ok shape or `{ ok: false }`. */
export async function steamsvcSessionAcquireOpen(
  rust: RustInvokeDeps,
  reason: AuthSessionReason
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_SESSION_ACQUIRE_OPEN, [
    { reason }
  ])
}

/** The Steam boot sign-in probe. Answers `'unknown' | 'healthy' | 'expired'`. */
export async function steamsvcProbeCredential(
  rust: RustInvokeDeps
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_PROBE_CREDENTIAL, [])
}

/** Whether the native Steam client is installed and running for an app. Answers `{ status, ready, error? }`. */
export async function steamsvcEnsureClientReady(
  rust: RustInvokeDeps,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_ENSURE_CLIENT_READY, [appId])
}

/** Notes a Steam trigger: it sets the label the next keyring read logs (a label only). Answers `{}`. */
export async function steamsvcNoteAuthTrigger(
  rust: RustInvokeDeps,
  trigger: SteamsvcAuthTrigger
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_NOTE_AUTH_TRIGGER, [{ trigger }])
}

/**
 * Notes the trigger a `refreshLibrary` dispatch implies and arms its one-shot logon grant. `runner` and `origin` are the
 * renderer's raw values: an absent one is `undefined`, which the default turns into the `null` the wire carries (a JSON
 * frame drops an `undefined` property). Answers `{}`.
 */
export async function steamsvcNoteRefreshTrigger(
  rust: RustInvokeDeps,
  runner: string | null = null,
  origin: string | null = null
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_NOTE_REFRESH_TRIGGER, [
    { runner, origin }
  ])
}

/**
 * One whole Steam Refresh in Rust. Answers `{ exec, bridgeAppIds }`, and `exec` is always an object, with the reason
 * word in `stderr` when the Refresh did not sync (quick 261205-402).
 */
export async function steamsvcRefresh(
  rust: RustInvokeDeps,
  call: SteamsvcRefreshCall
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_REFRESH, [call])
}
