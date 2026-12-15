import {
  RUST_GOG_ACHIEVEMENTS,
  RUST_GOG_PLAYTIME_GET,
  RUST_GOG_PRESENCE_SETTING_CHANGED
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG presence, achievements and playtime transport (Phase 92.1, 92.1-03, D-12): the `disableGOGPresence` setting change, the
 * game page's achievements and the total played run in Rust (`gamelib-gog`), and the shims here are the TypeScript end of it. Each
 * body is one returned typed call (the 86 shape rule, `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes
 * each one (98 for the setting listener, which stays TypeScript until the settings move; 92.2 for the router's two reads).
 *
 * The answers are `unknown`, because the transport is untyped. There is no TypeScript fallback (D-13, 83 D-04): a rejected call (the
 * shell not ready, a lost reply) rejects the caller. Nothing in this file holds state, a timer or work at import (the sidecar exit
 * contract).
 */

/** The `disableGOGPresence` setting change: `[disabled]`, answering `null`. The thin settings listener sends it and keeps no timer. */
export async function gogPresenceSettingChanged(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_PRESENCE_SETTING_CHANGED>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_PRESENCE_SETTING_CHANGED, args)
}

/** The thin router's `getAchievements`: `[appName, lang?]` (`lang` may be `null` or left out), answering GOG's list, `[]` when there is none. */
export async function gogAchievements(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_ACHIEVEMENTS>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_ACHIEVEMENTS, args)
}

/** The thin router's `getGOGPlaytime`: `[appName]`, answering the total played (`time_sum`), or `null`. */
export async function gogPlaytimeGet(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_PLAYTIME_GET>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_PLAYTIME_GET, args)
}
