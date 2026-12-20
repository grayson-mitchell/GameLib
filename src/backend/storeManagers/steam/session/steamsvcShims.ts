import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import { RUST_STEAMSVC_NOTE_AUTH_TRIGGER } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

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
 * caller that reads it narrows it. (98.3-14 deleted the session acquire shim with the lease side of the session shim.)
 *
 * Each shim is a row in `steamServicesShimSchedule.test.ts` with the phase that deletes it. No timer, no handle and
 * nothing at load (the sidecar exit contract).
 */

/** One of the six triggers a TS caller may note; `boot-probe` is not one (only the probe op notes it, T-49-16). */
export type SteamsvcAuthTrigger = RustInvokeArgsOf<
  typeof RUST_STEAMSVC_NOTE_AUTH_TRIGGER
>[0]['trigger']

/** Notes a Steam trigger: it sets the label the next keyring read logs (a label only). Answers `{}`. */
export async function steamsvcNoteAuthTrigger(
  rust: RustInvokeDeps,
  trigger: SteamsvcAuthTrigger
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMSVC_NOTE_AUTH_TRIGGER, [{ trigger }])
}
