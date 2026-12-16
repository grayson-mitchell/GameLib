import {
  RUST_NILE_CHANGE_INSTALL_PATH,
  RUST_NILE_CHANGE_VERSION_PINNED_STATUS,
  RUST_NILE_FORCE_UNINSTALL,
  RUST_NILE_IMPORT,
  RUST_NILE_INSTALL_INFO,
  RUST_NILE_INSTALL_STATE,
  RUST_NILE_IS_LOGGED_IN,
  RUST_NILE_LIBRARY_SNAPSHOT,
  RUST_NILE_LIST_UPDATES,
  RUST_NILE_MOVE_INSTALL,
  RUST_NILE_PROBE_SESSION,
  RUST_NILE_REFRESH,
  RUST_NILE_REFRESH_INSTALLED,
  RUST_NILE_REPAIR,
  RUST_NILE_STOP,
  RUST_NILE_STOP_GAME,
  RUST_NILE_UNINSTALL,
  RUST_NILE_USER_DATA,
  type RustInvokeChannel
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Amazon library and game transport (Phase 92.3, 92.3-07, D-12, D-20, D-21): the thin nile router's calls (92.3-09) and the
 * mirror's boot pull reach the library and game ops Rust owns (`gamelib-nile`, wired in 92.3-01) through the shims here, one per
 * channel. Each body is one returned typed call (the 86 shape rule, `checkShimShape`); `nileShimSchedule.test.ts` pins that and the
 * phase that deletes each shim: 98, with the router pair (the cross-runner channels keep a Steam TypeScript leg until then). The
 * install and update shims are `flows.ts`, the download manager's hand-off, deleted in 93.
 *
 * Every argument list is the channel's own zod tuple (`RustInvokeArgsOf`), so a tuple change is a type error here, and every answer
 * is `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript fallback (D-13,
 * 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller. Nothing in this
 * file holds state, a timer or work at import (the sidecar exit contract).
 */

/** The positional arguments a call on channel `C` sends: the channel's own zod tuple. */
type Args<C extends RustInvokeChannel> = RustInvokeArgsOf<C>

/**
 * The boot pull of the library mirror (92.3-07): `[]`, answering the whole Rust library state as `{ rev, entries, installed }`. The
 * caller bounds its own wait. Deleted in 98 with the mirror it feeds and the router pair.
 */
export async function nileLibrarySnapshot(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_LIBRARY_SNAPSHOT, [])
}

/** The thin router's `changeInstallPath`: `[appName, newAppPath]`, moving the game's install path in memory and in `installed.json`. Answers `null`. */
export async function nileChangeInstallPath(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_CHANGE_INSTALL_PATH>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_CHANGE_INSTALL_PATH, args)
}

/** The thin router's `changeVersionPinnedStatus`: `[appName, status]`; Amazon has no version pinning, so Rust only logs it. Answers `null`. */
export async function nileChangeVersionPinnedStatus(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_CHANGE_VERSION_PINNED_STATUS>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_CHANGE_VERSION_PINNED_STATUS, args)
}

/** The thin router's `forceUninstall`: `[appName]`, taking the game out of `installed.json` and deleting no file. Answers `null`. Unbounded. */
export async function nileForceUninstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_FORCE_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_FORCE_UNINSTALL, args)
}

/** The thin router's `importGame`: `[appName, folderPath]`, answering the run's `ExecResult` (its `error` set from nile's `ERROR [IMPORT]` line). Unbounded. */
export async function nileImport(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_IMPORT>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_IMPORT, args)
}

/** The thin router's `getInstallInfo`: `[appName]`, answering nile's install info for the game (cached); a failure rejects. Unbounded. */
export async function nileInstallInfo(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_INSTALL_INFO>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_INSTALL_INFO, args)
}

/** The thin router's `installState`: `[appName, state]`, the game became installed (`true`) or is gone (`false`) in the library. Answers `null`. */
export async function nileInstallState(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_INSTALL_STATE>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_INSTALL_STATE, args)
}

/** The thin router's `listUpdateableGames`: `[]`, answering the app names nile reports updateable. Unbounded. */
export async function nileListUpdates(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_LIST_UPDATES, [])
}

/**
 * The thin router's `moveInstall`: `[appName, newInstallPath, { knownInstalls, protectedRoots? }]` under the removal census (a census
 * that could not be read, `knownInstalls: null`, refuses and moves nothing). The census object crosses untouched; 92.3-13 changes who
 * builds it. Unbounded.
 */
export async function nileMoveInstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_MOVE_INSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_MOVE_INSTALL, args)
}

/** The thin router's `refresh` (`handleRefreshLibrary`'s Amazon leg): `[]`, answering `{ stderr, stdout }` once the single-flight library sync ends. Unbounded. */
export async function nileRefresh(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_REFRESH, [])
}

/** The thin router's `refreshInstalled`: `[]`, reading `installed.json` into the installed map again. Answers `null`. */
export async function nileRefreshInstalled(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_REFRESH_INSTALLED, [])
}

/** The thin router's `repair`: `[appName]`, answering the run's `ExecResult`. Unbounded. */
export async function nileRepair(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_REPAIR>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_REPAIR, args)
}

/** The download manager's cancel of an install, update or repair running under the app name: `[appName]`, answering `{ aborted }`. */
export async function nileStop(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_STOP>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_STOP, args)
}

/** The thin router's `NileGame.stop`: `[appName, stopWine]`, the tracked kill of a running game and, with `stopWine`, its wine server. Answers `null`. */
export async function nileStopGame(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_STOP_GAME>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_STOP_GAME, args)
}

/** The thin router's `uninstall`: `[appName]`, answering the run's `ExecResult` (the shortcut steps stay with the router). Unbounded. */
export async function nileUninstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_NILE_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_UNINSTALL, args)
}

/**
 * @public exported on purpose ahead of its first caller: the `rustInvoke` channel (92.3-15) needs a shim row in `nileShimSchedule.test.ts`.
 * Whether `current_user.json` holds an Amazon account (92.3-15, the carry-forward of 92.3-08): `[]`, answering a boolean. A stored
 * account whose token no longer works is still signed in here; only the probe can tell. No caller yet: the sign-in owner's `NileSource`
 * calls the crate in process. Deleted in 98 with the router pair.
 */
export async function nileIsLoggedIn(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_IS_LOGGED_IN, [])
}

/**
 * @public exported on purpose ahead of its first caller: the `rustInvoke` channel (92.3-15) needs a shim row in `nileShimSchedule.test.ts`.
 * The Amazon session probe's run (92.3-15, the carry-forward of 92.3-08): `[]`, answering `{ outcome, epoch }` (`list-updates --json`
 * under the abort id `signin-probe-nile`, classified in Rust). Never an error: a run that could not start is `unknown`. No caller yet:
 * the sign-in owner's `NileSource` calls the crate in process. Deleted in 98 with the router pair.
 */
export async function nileProbeSession(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_PROBE_SESSION, [])
}

/**
 * @public exported on purpose ahead of its first caller: the `rustInvoke` channel (92.3-15) needs a shim row in `nileShimSchedule.test.ts`.
 * The stored Amazon account (92.3-15): `[]`, answering `{ name, user_id }` or `null` for no account. No caller yet (the renderer's
 * `getAmazonUserInfo` is native over the same crate op). Deleted in 98 with the router pair.
 */
export async function nileUserData(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_USER_DATA, [])
}
