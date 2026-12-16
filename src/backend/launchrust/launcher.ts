import type { LaunchParams, StatusPromise } from 'common/types'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import { settleLaunchStatus } from '../launchBuilderReply'
import { launchRun } from './funnel'
import type { LaunchRunRequest } from './funnel'

/**
 * The `Launcher` the TypeScript callers use until 98 (Phase 88.3, 88.3-16, D-01, D-25): every member is a scheduled Rust shim, so the module
 * holds no launch logic. It was `createLauncher` in `backend/launcher.ts`, which was the TS funnel body until the Rust funnel took every Play
 * (88.3-10). 92.3-20 deleted the members nothing called any more (`prepareLaunch`, `prepareWineLaunch`, `setupEnvVars`,
 * `setupWrapperEnvVars`, `setupWrappers`, `getKnownFixesEnvVariables`, `verifyWinePrefix`) with the shims and the adapter file behind
 * them: their last callers were the TS Amazon, sideload and common store managers (92.3-16, 92.3-18).
 */

/** What the launcher is built from (66.1, D-02): constructed once per boot by createStoreManagers; only the Rust transport. */
export type LauncherDeps = RustInvokeDeps

/** Launcher members; pure helpers stay module-level because they need no deps. */
export interface Launcher {
  launchEventCallback(params: LaunchParams): StatusPromise
  /**
   * The boot's sidecar -> Rust request leg, which the launcher already holds. Exposed so a flow that builds `RustInvokeDeps` for a
   * Rust-backed shim (the recent-games writes in the Steam launch dispatch) reads it from the launcher it already receives.
   */
  readonly requestRustInvoke: RustInvokeDeps['requestRustInvoke']
}

/** The Play as the `launch_run` schema takes it: the chosen launch option copied to a plain object, an absent one left out. */
function toLaunchRunRequest(params: LaunchParams): LaunchRunRequest {
  const { launchArguments, ...rest } = params
  return launchArguments
    ? { ...rest, launchArguments: { ...launchArguments } }
    : rest
}

/** The launcher, built once per boot with its own deps (D-02). */
export function createLauncher(deps: LauncherDeps): Launcher {
  return {
    // D-01, D-04, D-25: every non-Steam Play runs in the Rust funnel; nothing of the TS sequence runs here.
    launchEventCallback: async (params) =>
      settleLaunchStatus(await launchRun(deps, toLaunchRunRequest(params))),
    // A getter, so a getter-backed deps object stays call-time like the members above.
    get requestRustInvoke() {
      return deps.requestRustInvoke
    }
  }
}
