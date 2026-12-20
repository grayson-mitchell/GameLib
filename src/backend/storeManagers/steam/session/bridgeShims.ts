import { RUST_STEAMBRIDGE_HELPER_HOSTING } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The typed async shim over Rust's one Steam bridge op the sidecar still asks (`gamelib-steambridge`, Phase 95). The
 * bridge install, its bottle provision and its engine facts are Rust's own (98.3), so their shims are deleted
 * (98.3-13).
 *
 * The shim is exactly one returned typed `requestRustInvoke(RUST_STEAMBRIDGE_*)` call (the 86 shape rule, enforced by
 * `steamServicesShimSchedule.test.ts`): no second call, no statement before it. A rejection from Rust propagates;
 * whether to fail soft is the caller's. Before the shell's boot the channel answers `steambridge:not-ready`.
 *
 * It answers `Promise<unknown>`, the type of the transport; `bridgeReplies.ts` holds the narrower the caller reads the
 * reply through, which fails closed. No timer, no handle and nothing at load (the sidecar exit contract). The crate
 * never calls TS (D-03): nothing here is a listener.
 */

/**
 * Asks Rust whether any native helper is hosting a bridged game (96-17; `steambridge_helper_hosting`). Takes no argument and
 * answers `{ hosting }`; `parseHelperHostingReply` narrows it and reads anything but `{ hosting: false }` as hosting. The
 * sidecar's quit wiring (`bootstrap.ts`) calls it until 98.
 */
export async function steambridgeHelperHosting(
  rust: RustInvokeDeps
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_HELPER_HOSTING, [])
}
