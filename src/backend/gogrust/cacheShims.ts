import {
  RUST_GOG_ACHIEVEMENTS_CLEAR,
  RUST_GOG_CLEAR_CACHE
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG cache transport (Phase 92.1, 92.1-03, 92-20): the GOG half of `clearCache` and `clearAchievementCache` are done by Rust
 * (`gamelib-gog`), and the shims here are the TypeScript end of it. Each body is one returned typed call (the 86 shape rule,
 * `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes each one (98, with the TypeScript `utils.ts`
 * clears).
 *
 * The answers are `unknown`, because the transport is untyped. There is no TypeScript fallback (D-13, 83 D-04): a rejected call (a
 * cache that could not be emptied, the shell not ready, a lost reply) rejects the caller. Nothing in this file holds state, a timer or
 * work at import (the sidecar exit contract).
 */

/**
 * `clearCache(deps, 'gog', { keepInstalled })`'s GOG half, used by Clear Cache, the version-change clear and the sign-outs:
 * `[{ keepInstalled? }]`. With `keepInstalled` the installed games' library entries are written back after the clear. Answers `null`
 * once the caches are emptied and the mirror's frames are handed over.
 */
export async function gogClearCache(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_CLEAR_CACHE>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_CLEAR_CACHE, args)
}

/** `clearAchievementCache`: `[appName?]` (no app clears the whole cache). Answers `null`. */
export async function gogAchievementsClear(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_ACHIEVEMENTS_CLEAR>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_ACHIEVEMENTS_CLEAR, args)
}
