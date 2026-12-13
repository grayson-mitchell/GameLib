import {
  RUST_GOG_APPLY_MAC_ARCH,
  RUST_GOG_CHANGE_PINNED_STATUS,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_GOG_EXECUTABLE,
  RUST_GOG_EXTRA_INFO,
  RUST_GOG_FORCE_UNINSTALL,
  RUST_GOG_IMPORT,
  RUST_GOG_INSTALL_INFO,
  RUST_GOG_LAUNCH_OPTIONS,
  RUST_GOG_LIBRARY_SNAPSHOT,
  RUST_GOG_LIST_UPDATEABLE,
  RUST_GOG_MOVE_INSTALL,
  RUST_GOG_PRODUCT_API,
  RUST_GOG_REDIST_QUEUE_ELEMENT,
  RUST_GOG_REFRESH,
  RUST_GOG_REFRESH_INSTALLED,
  RUST_GOG_REPAIR,
  RUST_GOG_UNINSTALL,
  type RustInvokeChannel
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG library and game transport (Phase 92.1, 92.1-03, D-12, D-21, D-22): the thin GOG router's calls (92.1-07), the mirror's boot
 * pull (92.1-06), the sign-in probe (92.1-12) and the cache, save and download-manager cut-overs (92.1-14) reach the library and game
 * ops Rust owns (`gamelib-gog`, wired in 92.1-01 and 92.1-02) through the shims here, one per channel. Each body is one returned typed
 * call (the 86 shape rule, `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes each shim (the phase of
 * its last caller).
 *
 * Every argument list is the channel's own zod tuple (`RustInvokeArgsOf`), so a tuple change is a type error here, and every answer is
 * `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript fallback (D-13, 83
 * D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller. Nothing in this file
 * holds state, a timer or work at import (the sidecar exit contract).
 */

/** The positional arguments a call on channel `C` sends: the channel's own zod tuple. */
type Args<C extends RustInvokeChannel> = RustInvokeArgsOf<C>

/**
 * The thin router's `uninstall`: `gogdl` removes the install under the removal census, `[appName, { shouldRemovePrefix? }, { knownInstalls
 * | null, protectedRoots?, knownTitles? }]`. A census that could not be read (`knownInstalls: null`) refuses on the crate's
 * `gamelib-safety` guard and deletes nothing. Unbounded.
 */
export async function gogUninstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_UNINSTALL, args)
}

/**
 * The boot pull of the library mirror (92.1-06): `[]`, answering the whole Rust library state as `{ rev, games, installed,
 * missingInstallFolders }`. The caller bounds its own wait.
 */
export async function gogLibrarySnapshot(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_LIBRARY_SNAPSHOT, [])
}

/**
 * The thin router's `getInstallInfo`: `[appName, platform?, { branch?, build? }?]` (a left-out middle argument is `null`), answering the
 * install info `gogdl info` reports. Unbounded.
 */
export async function gogInstallInfo(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_INSTALL_INFO>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_INSTALL_INFO, args)
}

/** The thin router's `listUpdateableGames`: `[]`, answering the app names with an update. Unbounded. */
export async function gogListUpdateable(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_LIST_UPDATEABLE, [])
}

/** The thin router's `getExtraInfo`: `[appName]`, answering the game page's description, requirements and store link. */
export async function gogExtraInfo(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_EXTRA_INFO>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_EXTRA_INFO, args)
}

/** The thin router's `getLaunchOptions`: `[appName]`, answering the launch options array (empty with fewer than two launch tasks). */
export async function gogLaunchOptions(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_LAUNCH_OPTIONS>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_LAUNCH_OPTIONS, args)
}

/**
 * The thin router's `refresh` (`handleRefreshLibrary`'s GOG leg): `[{ disableLogs? }?]`, answering `{ stderr, stdout }` once the
 * single-flight library refresh ends. The shell replaces `disableLogs` with the stored setting. Unbounded.
 */
export async function gogRefresh(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_REFRESH>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_REFRESH, args)
}

/** The thin router's `refreshInstalled`: `[]`, reading `installed.json` into the installed map. Answers `null`. */
export async function gogRefreshInstalled(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_REFRESH_INSTALLED, [])
}

/** A native Mac build's arch verdict: `[appName, '32' | '64']`, recorded in the in-memory entry. Answers `null`. */
export async function gogApplyMacArch(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_APPLY_MAC_ARCH>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_APPLY_MAC_ARCH, args)
}

/** The thin router's `changeVersionPinnedStatus`: `[appName, status]`, the game's version-pinned flag. Answers `null`. */
export async function gogChangePinnedStatus(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_CHANGE_PINNED_STATUS>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_CHANGE_PINNED_STATUS, args)
}

/** The thin router's `getExecutable`: `[appName]`, answering the primary play task's path; a game with none rejects. */
export async function gogExecutable(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_EXECUTABLE>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_EXECUTABLE, args)
}

/** The thin router's GOG product API read: `[appName, expand]`, answering `{ status, data }`, or `null` for any failure. */
export async function gogProductApi(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_PRODUCT_API>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_PRODUCT_API, args)
}

/** The offline-installer changes check: `[appName]`, answering `null`. Unbounded. */
export async function gogCheckOfflineInstaller(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_CHECK_OFFLINE_INSTALLER>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_CHECK_OFFLINE_INSTALLER, args)
}

/**
 * The thin router's `moveInstall`: `[appName, newInstallPath, removal]` under the removal census (a census that could not be read
 * refuses and moves nothing). Unbounded.
 */
export async function gogMoveInstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_MOVE_INSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_MOVE_INSTALL, args)
}

/** The thin router's `repair`: `[appName]`, answering the run's result. Unbounded. */
export async function gogRepair(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_REPAIR>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_REPAIR, args)
}

/** The thin router's `importGame`: `[appName, folderPath]`, answering the run's result. Unbounded. */
export async function gogImport(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_IMPORT>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_IMPORT, args)
}

/** The thin router's `forceUninstall`: `[appName]`, taking the entry out of `installed.json` and deleting no file. Answers `null`. */
export async function gogForceUninstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_FORCE_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_FORCE_UNINSTALL, args)
}

/**
 * The download manager's redist queue element (`createRedistDMQueueElement`, D-12): `[{ gameInfo, queuedAppNames? }]`, answering the
 * download-queue element, or `null` when the redist update is already queued.
 */
export async function gogRedistQueueElement(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_REDIST_QUEUE_ELEMENT>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_REDIST_QUEUE_ELEMENT, args)
}
