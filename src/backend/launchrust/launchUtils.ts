import { RUST_LAUNCH_EPIC_SERVICE_OFFLINE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The `utils.ts` launch rows live in Rust (Phase 88.1, `gamelib-launch`): the Epic status check (`isEpicServiceOffline`).
 * The callers reach it through this shim; its body is one returned typed call (D-06), which `engineWineShimSchedule.test.ts` pins
 * together with the phase that deletes it. The wine self-heal shim (`checkWineBeforeLaunchRust`) and the adapter behind it
 * (`launchAdapters.ts`) went in 92.3-20: the GOG and Amazon setups that called it are Rust's.
 *
 * There is no TypeScript fallback (D-19): a rejected call (an argument the crate refused, the shell not ready, a lost
 * reply) fails the caller that asked.
 */

/** The Epic services the status page tells apart. */
export type EpicService = 'Epic Games Store' | 'Fortnite' | 'Rocket League'

/**
 * Whether the Epic status page says `service` (the Epic Games Store when absent) is down. Rust answers `true` when the
 * app is known to be offline (the engine's online flag, which the TS online monitor feeds through `setEngineOnline`; inside
 * the monitor's first probe round its `check-online` is not an answer yet, so Rust asks the page, 91.2-32), shows the
 * offline notification itself and logs the failures. Resolves a boolean as `unknown`, the transport being untyped. Rejects with Rust's category word when the call could not be made.
 */
export async function isEpicServiceOffline(
  deps: RustInvokeDeps,
  service?: EpicService
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LAUNCH_EPIC_SERVICE_OFFLINE, [service])
}
