import {
  RUST_LEGENDARY_APPLY_MAC_ARCH,
  RUST_LEGENDARY_CHANGE_INSTALL_PATH,
  RUST_LEGENDARY_EXTRA_INFO,
  RUST_LEGENDARY_FORCE_UNINSTALL,
  RUST_LEGENDARY_GAME_INFO,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_LAUNCH_OPTIONS,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_REFRESH_INSTALLED,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_UNINSTALL,
  type RustInvokeChannel
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Epic library transport (Phase 91.2, 91.2-11, D-42 wave G): the thin `LegendaryRouterGame` and `LegendaryRouterLibrary` reach
 * the library ops Rust owns (`gamelib-legendary`, wired in 91.1-23) through the shims here, one per channel. Each body is one
 * returned typed call (the 86 shape rule, `checkShimShape`); `legendaryShimSchedule.test.ts` pins that and the phase that deletes
 * them (98, with the router).
 *
 * Every answer is `unknown`, because the transport is untyped; the router reads what it needs out of it. There is no TypeScript
 * fallback (D-13, 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller.
 * The library-changing ops reply only after the mirror's frame is handed over (91.2-05), so a caller that awaits one reads its own
 * write back from the mirror.
 */

/** The request object each channel's zod tuple takes. */
type Req<C extends RustInvokeChannel> = RustInvokeArgsOf<C>[0]

/**
 * `LegendaryRouterGame.uninstall`: `legendary uninstall <app> -y` under the app name's abort id, the title marked not installed
 * and the renderer told to refresh (Rust does both). Answers the run's `{ stdout, stderr, error?, abort? }`. Unbounded.
 */
export async function legendaryUninstall(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_UNINSTALL, [request])
}

/** `LegendaryRouterGame.forceUninstall`: `legendary uninstall <app> -y --keep-files`, then the renderer refresh. Answers `null`. */
export async function legendaryForceUninstall(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_FORCE_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_FORCE_UNINSTALL, [request])
}

/** `LegendaryRouterGame.repair`: `legendary repair <app> -y --skip-sdl`. Answers the run's `{ stdout, stderr, error?, abort? }`. Unbounded. */
export async function legendaryRepair(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_REPAIR>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_REPAIR, [request])
}

/** `LegendaryRouterGame.importGame`: `legendary import`. Answers the run's `{ stdout, stderr, error, abort? }`, `ERROR:` lines in `error`. */
export async function legendaryImport(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_IMPORT>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_IMPORT, [request])
}

/** `LegendaryRouterGame.moveInstall`: moves the install under a new parent folder. Answers `{ status: 'done' | 'error', error? }`. Unbounded. */
export async function legendaryMoveInstall(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_MOVE_INSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_MOVE_INSTALL, [request])
}

/** `LegendaryRouterGame.syncSaves`: one cloud-save sync. Answers everything legendary printed, or `No path provided.` for an empty path. Unbounded. */
export async function legendarySyncSaves(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_SYNC_SAVES>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_SYNC_SAVES, [request])
}

/** `LegendaryRouterLibrary.changeGameInstallPath`: records the new path in Rust's library and tells legendary (`--skip-move`). Answers `null`. */
export async function legendaryChangeInstallPath(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_CHANGE_INSTALL_PATH>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_CHANGE_INSTALL_PATH, [request])
}

/** `LegendaryRouterLibrary.getInstallInfo`: the cached install info with a manifest, else `legendary info` (retried). A failure rejects. Unbounded. */
export async function legendaryGetInstallInfo(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_GET_INSTALL_INFO>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_GET_INSTALL_INFO, [request])
}

/** `LegendaryRouterLibrary.listUpdateableGames`: the app names with a newer build than the installed one. Unbounded. */
export async function legendaryListUpdateable(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_LIST_UPDATEABLE, [])
}

/** `LegendaryRouterLibrary.getLaunchOptions`: the launch options array (empty for a title not installed or third-party managed). Unbounded. */
export async function legendaryLaunchOptions(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_LAUNCH_OPTIONS>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_LAUNCH_OPTIONS, [request])
}

/** `LegendaryRouterGame.getExtraInfo`: the game page's description, requirements and store link. Unbounded; Rust bounds each request. */
export async function legendaryExtraInfo(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_EXTRA_INFO>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_EXTRA_INFO, [request])
}

/** One title's `LegendaryGameInfo` read from its metadata file, or `null` for a title not in the account. */
export async function legendaryGameInfo(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_GAME_INFO>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_GAME_INFO, [request])
}

/** `LegendaryRouterLibrary.refresh`: legendary's account list and every title's metadata into the library. Answers `{ stderr, stdout }`. Unbounded. */
export async function legendaryRefresh(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_REFRESH, [])
}

/** `LegendaryRouterLibrary.refreshInstalled`: `installed.json` and the third-party list into the installed map. Answers `null`. */
export async function legendaryRefreshInstalled(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_REFRESH_INSTALLED, [])
}

/** The Mac arch verdict's apply (`checkInstalledMacArch`'s `apply`): the verdict into Rust's entry and the stored library. Answers `null`. */
export async function legendaryApplyMacArch(
  deps: RustInvokeDeps,
  request: Req<typeof RUST_LEGENDARY_APPLY_MAC_ARCH>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_APPLY_MAC_ARCH, [request])
}
