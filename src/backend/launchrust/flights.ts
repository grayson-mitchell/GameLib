import { RUST_LAUNCH_FLIGHT_END } from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The launch single-flight's one TypeScript end (Phase 88.3, 88.3-18, D-04, SC4; 90.2-25): the one `runner:appName`
 * single-flight table lives in Rust (`gamelib-launch`'s `LaunchFlights`, 88.3-11). Play, Restart Steam now and launch
 * without Steam enter it in Rust (90.2-13, 90.2-17), so 90.2-25 deleted the `begin` and `wait` shims and the
 * `createRustLaunchFlights` glue with their last callers (the TS Steam dispatch, the adoption restart and `directLaunch/`).
 * What survives is `end`: the bridge launch branch ends the flight Rust adopted for it (D-16; `bridge/bridgeLaunchRoute.ts`,
 * whose launch-without-Steam arm in `bridge/directLaunchBridge.ts` runs inside it, 97). The shim is one returned typed call
 * (D-06); the schedule in `engineWineShimSchedule.test.ts` pins that and the phase that deletes it.
 */

/** The flight a leader ends, as the `launch_flight_end` zod schema takes it. */
export type LaunchFlightEnd = RustInvokeArgsOf<typeof RUST_LAUNCH_FLIGHT_END>[0]

/**
 * Settles the flight `flightId` leads: every joiner receives `result`, and the key is released. Resolves `true` when Rust held the
 * id, `false` for a stale or forged one, as `unknown`. A lookup, inside the 60 s bound.
 */
export async function launchFlightEnd(
  deps: RustInvokeDeps,
  flight: LaunchFlightEnd
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LAUNCH_FLIGHT_END, [flight])
}
