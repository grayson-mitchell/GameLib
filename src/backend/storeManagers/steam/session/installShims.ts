import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_DELETE_CANCELLED,
  RUST_STEAMINSTALL_DETECT_UPDATES,
  RUST_STEAMINSTALL_DOWNLOAD_DEPOTS,
  RUST_STEAMINSTALL_ESTIMATE_UPDATE,
  RUST_STEAMINSTALL_HANDOFF,
  RUST_STEAMINSTALL_HELPER_REQUEST,
  RUST_STEAMINSTALL_INSTALL,
  RUST_STEAMINSTALL_LIBRARY_TARGETS,
  RUST_STEAMINSTALL_PRESCREEN,
  RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED,
  RUST_STEAMINSTALL_READ_ACF_INSTALLDIR,
  RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS,
  RUST_STEAMINSTALL_RESUME,
  RUST_STEAMINSTALL_SELECT_FILES,
  RUST_STEAMINSTALL_SHARED_REDIST,
  RUST_STEAMINSTALL_UNINSTALL_NATIVE,
  RUST_STEAMINSTALL_UPDATE_NATIVE,
  RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER,
  RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
  RUST_STEAMINSTALL_VALIDATE,
  RUST_STEAMINSTALL_VERIFY,
  type RustInvokeChannel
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

/** The one object a channel takes, as its zod tuple types it. */
type OpArgs<C extends RustInvokeChannel> = RustInvokeArgsOf<C>[0]

/**
 * One native depot install (the queue's install of a native or bottle-native target, and the bridge install's depot
 * leg). Answers `{ result, handoff? }`: the `InstallResult`, and on a finished native route the manifest the adoption
 * tail reads (`parseInstallReply`).
 */
export async function steaminstallInstall(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_INSTALL>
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

/** The setting-OFF hand-off to Steam (client gate, InstallApp or `steam://install`, the delegated poll). Answers `{ result }`. */
export async function steaminstallHandoff(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_HANDOFF>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_HANDOFF, [args])
}

/** Resumes an interrupted native install (verify or finalize, then the install poll). Answers `null`, always. */
export async function steaminstallResume(
  rust: RustInvokeDeps,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_RESUME, [{ appId }])
}

/**
 * Deletes the partial native install a cancelled download left, against every store's known installs and the
 * protected roots. Answers `{ status: 'deleted' }` or `{ status: 'refused', reason }`.
 */
export async function steaminstallDeleteCancelled(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_DELETE_CANCELLED>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_DELETE_CANCELLED, [args])
}

/** Whether the download queue's head is already a current full install. Answers a boolean. */
export async function steaminstallQueueHeadInstalled(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED, [args])
}

/**
 * One update-detection pass over the installed Steam apps (or `appIds` of them). Answers the `SteamUpdateState`s the
 * owner recorded, in library order. The default `{}` is a whole-library pass.
 */
export async function steaminstallDetectUpdates(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_DETECT_UPDATES> = {}
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_DETECT_UPDATES, [args])
}

/** Updates a Steam-registered game through the native client. Answers the `InstallResult`. */
export async function steaminstallUpdateNative(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_UPDATE_NATIVE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_UPDATE_NATIVE, [args])
}

/**
 * The pre-launch update prompt's decision for a bridge launch, from the queue facts only TS holds. Answers
 * `{ kind: 'launch' | 'ask' | 'abort-notice' | 'invalid-args', ... }`; never touches the queue (D-04).
 */
export async function steaminstallUpdatePromptPlan(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN, [args])
}

/** Records the prompt's answer (`dont-ask-again` writes the ack). Answers `{ kind: 'launch' | 'queue-update' }`. */
export async function steaminstallUpdatePromptAnswer(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER, [args])
}

/** One native-root uninstall in the route shell's mode (`gamelib`, `direct` or `delegate`). Answers an `ExecResult`. */
export async function steaminstallUninstallNative(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_UNINSTALL_NATIVE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_UNINSTALL_NATIVE, [args])
}

/**
 * Verifies a Steam-registered game through Steam. Answers an `ExecResult`, or rejects with the message the TS threw (a
 * running game, files Steam still reports bad), which the repair dispatcher shows.
 */
export async function steaminstallValidate(
  rust: RustInvokeDeps,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_VALIDATE, [{ appId }])
}

/**
 * One InstallApp (`kind: 'install'`) or MoveApp (`kind: 'move'`) request to running Mac Steam through the bundled
 * helper. Answers the helper outcome (`{ kind: 'ok' | 'unavailable' | 'error' | ... }`).
 */
export async function steaminstallHelperRequest(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_HELPER_REQUEST>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_HELPER_REQUEST, [args])
}

/** The registered Steam libraries an install can target. Answers `SteamLibraryTarget[]`. */
export async function steaminstallLibraryTargets(
  rust: RustInvokeDeps
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_LIBRARY_TARGETS, [])
}

/** The ACF's `installdir` for an app in `steamappsDir`. Answers a string or `null`. */
export async function steaminstallReadAcfInstalldir(
  rust: RustInvokeDeps,
  steamappsDir: string,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_READ_ACF_INSTALLDIR, [
    { steamappsDir, appId }
  ])
}

/** The ACF's buildid and installed depots for an app in `steamappsDir`. Answers `{ buildid?, installedDepots }` or `null`. */
export async function steaminstallReadAcfInstalledDepots(
  rust: RustInvokeDeps,
  steamappsDir: string,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS, [
    { steamappsDir, appId }
  ])
}

/** The bridge install or update of one app's depots into its bottle. Answers the depot outcome `{ status, ... }`. */
export async function steaminstallDownloadDepots(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_DOWNLOAD_DEPOTS>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_DOWNLOAD_DEPOTS, [args])
}

/** Bridge Verify of one installed app against its installed manifests. Answers the depot outcome `{ status, ... }`. */
export async function steaminstallVerify(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_VERIFY>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_VERIFY, [args])
}

/** Downloads only the selected depot files (the original-file restore). Answers `{ status, files, error? }`. */
export async function steaminstallSelectFiles(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_SELECT_FILES>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_SELECT_FILES, [args])
}

/** The bridge's steam_api prescreen. Answers `'none' | 'x86' | 'x64' | 'both' | 'unknown'`. */
export async function steaminstallPrescreen(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_PRESCREEN>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_PRESCREEN, [args])
}

/**
 * Downloads the Steamworks shared redistributables a game declares into the shared cache. Answers
 * `{ status: 'offline' | 'none' | 'ok', depots, failed, skipped }`, or rejects with what the TS threw.
 */
export async function steaminstallSharedRedist(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_SHARED_REDIST>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_SHARED_REDIST, [args])
}

/** A bridge update's download estimate, recorded through the owner. Answers the `SteamUpdateEstimate` or `{ error }`. */
export async function steaminstallEstimateUpdate(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMINSTALL_ESTIMATE_UPDATE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_ESTIMATE_UPDATE, [args])
}

/**
 * Where a bridge install lives and what it has installed. Answers `{ bridgeBottleName, steamappsDir, installdir,
 * branch, oldGidByDepot }` (the GIDs as `[depotId, gid]` pairs) or `{ error }`.
 */
export async function steaminstallBridgeUpdateContext(
  rust: RustInvokeDeps,
  appId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT, [
    { appId }
  ])
}
