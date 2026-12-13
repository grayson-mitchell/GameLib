import { RUST_GOG_PROBE_SESSION } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG sign-in probe transport (Phase 92.1, 92.1-03, D-22): the probe pass's GOG arm runs its `gogdl auth` in Rust (`gamelib-gog`),
 * and the shim here is the TypeScript end of it. The body is one returned typed call (the 86 shape rule, `checkShimShape`);
 * `gogShimSchedule.test.ts` pins that and the phase that deletes it (92.2, D-22, with the TypeScript probe pass).
 *
 * The answer is `unknown`, because the transport is untyped; the probe narrows it. There is no TypeScript fallback (D-13, 83 D-04): a
 * rejected call (the shell not ready, a lost reply) rejects the caller. Nothing in this file holds state, a timer or work at import
 * (the sidecar exit contract).
 */

/**
 * The sign-in probe pass's GOG run: `[]`, answering `{ credentialsPresent, verdict, epoch }` (the verdict of the one `gogdl auth` in
 * flight, with the sign-in epoch captured before it started). Never an error for a run that could not start: that is `unknown`. The
 * caller bounds the run with the abort id `gogdl-get-credentials`, so the channel is under the generic cap.
 */
export async function gogProbeSession(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_PROBE_SESSION, [])
}
