import { RUST_LEGENDARY_DEFAULT_SAVE_PATH } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Epic default save path transport (Phase 91.2, 91.2-09, research gap 1): the save-sync dialog's default path for an Epic title
 * (`getDefaultSavePath`'s legendary arm in `save_sync.ts`) is computed in Rust (`gamelib-legendary`), and the shim here is the
 * TypeScript end of it. The body is one returned typed call (the 86 shape rule, `checkShimShape`); `legendaryShimSchedule.test.ts` pins
 * that and the phase that deletes it (98).
 *
 * There is no TypeScript fallback (D-13, 83 D-04): a rejected call (a failure the crate reports, the shell not ready, a lost reply)
 * rejects the caller, which is the dialog's own error path.
 */

/**
 * `getDefaultLegendarySavePath(appName)`: the save path legendary computes for a title. Rust discards a stored path first (the one
 * write the crate makes to `installed.json`), checks the Wine prefix of a title that is not native, runs
 * `legendary sync-saves <app> --skip-upload --skip-download --accept-path` under the abort id `<app>-savePath`, refreshes the installed
 * set and answers the new path as a string (typed `unknown` here, because the transport is untyped; `save_sync.ts` narrows it), or an empty text when legendary stored none. The channel is unbounded
 * (`UNBOUNDED_RUST_CHANNELS`): the run is a network call, and Rust bounds its silence.
 */
export async function legendaryDefaultSavePath(
  deps: RustInvokeDeps,
  appName: string
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_DEFAULT_SAVE_PATH, [{ appName }])
}
