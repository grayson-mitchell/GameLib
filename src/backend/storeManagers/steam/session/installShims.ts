import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_INSTALL
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The typed async shims over Rust's Steam install ops (`gamelib-steaminstall`, Phase 90.1, D-23). The install, update,
 * uninstall and depot path is Rust's; the TypeScript that survives 90.1 (the interim route shells, the bridge, the
 * download queue, the library manager) reaches it only through these until its own slice ports.
 *
 * Each shim is exactly one returned typed `requestRustInvoke(RUST_STEAMINSTALL_*)` call (the 86 shape rule, enforced by
 * `steamServicesShimSchedule.test.ts`): no second call, no statement before it, arguments built only from the shim's
 * parameters. A rejection from Rust propagates; whether to fail soft is the caller's. Before the shell's boot every
 * channel answers `steaminstall:not-ready`.
 *
 * None of these takes or returns a credential, a depot key or a manifest request code (T-90.1-62): those never leave
 * Rust. A shim answers `Promise<unknown>`, the type of the transport; `installReplies.ts` holds the narrower each
 * caller reads the reply through, which fails closed.
 *
 * Each shim is a row in `steamServicesShimSchedule.test.ts` with the phase of its last TS caller (90.1-03 census). No
 * timer, no handle and nothing at load (the sidecar exit contract).
 */

/**
 * One native depot install (the queue's install of a native or bottle-native target, and the bridge install's depot
 * leg). Answers `{ result, handoff? }`: the `InstallResult`, and on a finished native route the manifest the adoption
 * tail reads (`parseInstallReply`).
 */
export async function steaminstallInstall(
  rust: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_STEAMINSTALL_INSTALL>[0]
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_INSTALL, [args])
}

/**
 * Cancels the app's install run and every cancellable op in flight for it (validate, helper waits, bridge depot jobs,
 * verify, select files, prescreen, estimate, shared redist). Answers a boolean: whether anything was cancelled.
 */
export async function steaminstallCancel(
  rust: RustInvokeDeps,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_CANCEL, [{ appId }])
}
