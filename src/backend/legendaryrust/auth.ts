import { RUST_LEGENDARY_LOGOUT } from 'common/types/sidecarTransport'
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
