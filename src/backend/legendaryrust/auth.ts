import {
  RUST_LEGENDARY_IS_LOGGED_IN,
  RUST_LEGENDARY_PROBE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Epic sign-in transport (Phase 91.1, 91.1-12, D-10, D-11, D-25): `LegendaryUser.login`, `logout` and the session probe run in
 * Rust (`gamelib-legendary`); `login` and `logout` are native channels since 92.3-15 and the shims here are the TypeScript end of the
 * probe and the signed-in check. Each body is one returned typed call (the 86 shape
 * rule, `checkShimShape`); `legendaryShimSchedule.test.ts` pins that and the phase that deletes each one (99, the sidecar's
 * retirement).
 *
 * The answers are `unknown`, because the transport is untyped; each caller narrows what it reads. There is no TypeScript fallback
 * (D-13, 83 D-04): a rejected call (a failure the crate reports, the shell not ready, a lost reply) rejects the caller, which
 * decides what to do with it.
 */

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
