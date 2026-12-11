import {
  RUST_LEGENDARY_IS_LOGGED_IN,
  RUST_LEGENDARY_LOGIN,
  RUST_LEGENDARY_LOGOUT,
  RUST_LEGENDARY_PROBE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Epic sign-in transport (Phase 91.1, 91.1-12, D-10, D-11, D-25): `LegendaryUser.login`, `logout` and the session probe run in
 * Rust (`gamelib-legendary`), and the shims here are the TypeScript end of it. Each body is one returned typed call (the 86 shape
 * rule, `checkShimShape`); `legendaryShimSchedule.test.ts` pins that and the phase that deletes each one (99, the sidecar's
 * retirement).
 *
 * The answers are `unknown`, because the transport is untyped; each caller narrows what it reads. There is no TypeScript fallback
 * (D-13, 83 D-04): a rejected call (a failure the crate reports, the shell not ready, a lost reply) rejects the caller, which
 * decides what to do with it.
 */

/**
 * `LegendaryUser.logout` (91.1-12, D-10): `legendary auth --delete`, the storage and cookie wipe through the shell's login window and
 * the credential cleanup, run in Rust. Answers `null` on a clean sign-out and rejects with the crate's fixed text when credentials
 * or session cookies may remain (never swallowed here: sign-out must not report success with Epic data left, T-91.1-26). The wipe
 * waits on the login window and the network, so the channel is unbounded (`UNBOUNDED_RUST_CHANNELS`); the app shutdown ends it.
 */
export async function legendaryLogout(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_LOGOUT, [])
}

/**
 * `LegendaryUser.login` (91.1-12, D-11): `legendary auth --code <code>`, then the expiry flag cleared and the account read and stored,
 * run in Rust. Answers `{ status: 'done' | 'failed', data }` as `unknown` (`data` is `null` where the TS answered `undefined`); the
 * handler narrows it and notes the sign-in. An empty code answers `failed`. The code is a credential: it rides this one call and no
 * log line, answer or error carries it. The channel is unbounded (`UNBOUNDED_RUST_CHANNELS`); rejects with Rust's fixed text when the
 * call could not be made.
 */
export async function legendaryLogin(
  deps: RustInvokeDeps,
  code: string
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_LOGIN, [code])
}

/**
 * `probeLegendarySession`'s run (91.1-12): `legendary status --json` under the abort id `signin-probe-legendary`, its output captured
 * and classified in Rust. Answers `'healthy' | 'expired' | 'unknown'` as `unknown`; the probe narrows it and keeps the outcome
 * bookkeeping, and the bound-abort of the pass still ends the run by its id. Bounded (the generic 60 s cap outlasts the pass's 45 s).
 */
export async function legendaryProbe(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_PROBE, [])
}

/**
 * `LegendaryUser.isLoggedIn` (91.1-12): whether legendary's `user.json` exists, asked of Rust. Answers a boolean as `unknown`. The boot
 * user reconcile uses it so nothing in the bootstrap reads the file itself.
 */
export async function legendaryIsLoggedIn(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_IS_LOGGED_IN, [])
}
