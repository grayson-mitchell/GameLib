import {
  RUST_LEGENDARY_CLEANUP,
  RUST_LEGENDARY_CLEAR_CACHE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Epic cache transport (Phase 91.2, 91.2-10, research gap 2): the Epic half of `clearCache`, the language change's game-info
 * clear and `legendary cleanup` are done by Rust (`gamelib-legendary`), and the shims here are the TypeScript end of it. Each body is one returned typed call
 * (the 86 shape rule, `checkShimShape`); `legendaryShimSchedule.test.ts` pins that and the phase that deletes them (98).
 *
 * There is no TypeScript fallback (D-13, 83 D-04): a rejected call (a failure the crate reports, the shell not ready, a lost reply)
 * rejects the caller, which logs it (`clearCache` and the language change do not await).
 */

/**
 * `clearCache`'s legendary arm. Scope `'all'` empties the install info, library and game info caches (the version change and the
 * Settings "clear cache" button); `'gameinfo'` empties the game info cache only (a language change). Only those three cache stores are
 * touched: never `user.json`, `installed.json` or a game folder. Answers `null`.
 */
export async function legendaryClearCache(
  deps: RustInvokeDeps,
  scope: 'all' | 'gameinfo'
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_CLEAR_CACHE, [scope])
}

/**
 * `startLegendaryCleanup`'s `legendary cleanup`: Rust runs it under the logout's abort id `legandary-cleanup` (the one cleanup spelling),
 * with an idle bound the TS fire-and-forget run did not have. Answers `null` once the run ended, whatever legendary's exit code, or
 * rejects with the runner's fixed text when the run could not start or went silent. The channel is unbounded
 * (`UNBOUNDED_RUST_CHANNELS`): Rust bounds the run's silence.
 */
export async function legendaryCleanup(deps: RustInvokeDeps): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_CLEANUP, [])
}
