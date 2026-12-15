import {
  RUST_GOG_DEFAULT_SAVE_PATHS,
  RUST_GOG_SYNC_SAVES
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG cloud-save transport (Phase 92.1, 92.1-03, 92-22): the save-sync dialog's default locations and a cloud-save sync run in
 * Rust (`gamelib-gog`), and the shims here are the TypeScript end of it. Each body is one returned typed call (the 86 shape rule,
 * `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes each one (92.2 for both: the cross-runner
 * `getDefaultSavePath` channel and the router's `syncSaves` go native there).
 *
 * The answers are `unknown`, because the transport is untyped; the caller narrows what it reads. There is no TypeScript fallback (D-13,
 * 83 D-04): a rejected call (a failure the crate reports, the shell not ready, a lost reply) rejects the caller. Nothing in this file
 * holds state, a timer or work at import (the sidecar exit contract).
 */

/**
 * The save-sync dialog's default save locations for a GOG title (`getDefaultSavePath`'s GOG arm): `[{ appName, alreadyDefined?,
 * documents? }]`. `documents` is the Documents folder the TypeScript read (`null` when it could not). The crate bounds every text and
 * list again and answers the fixed `gog_default_save_paths:bad-args` for anything else.
 */
export async function gogDefaultSavePaths(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_DEFAULT_SAVE_PATHS>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_DEFAULT_SAVE_PATHS, args)
}

/**
 * The thin router's `syncSaves`: `[{ appName, arg, locations? }]` (`arg` one of the four direction words), answering the text `gogdl`
 * printed. Unbounded (`UNBOUNDED_RUST_CHANNELS`): it runs `gogdl` against GOG's cloud.
 */
export async function gogSyncSaves(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_SYNC_SAVES>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_SYNC_SAVES, args)
}
