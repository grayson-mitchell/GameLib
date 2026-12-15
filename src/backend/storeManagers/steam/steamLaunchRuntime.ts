/**
 * The boot-owned Steam launch-path runtime (66.4-06, D-05).
 *
 * The chains a Steam launch touches live in per-file `createX()` closures: the platform-capture chain.
 * (The bottle process monitor registry and the bottled-Steam raise loop left with the bottled launch's
 * move to Rust, 96.3-16; the DRM / overlay runner registry and the DRM-mode notice latch left with the TS DRM and
 * overlay in 97.3-14.) This bundle builds one, once per boot, in the
 * 'steam-launch-runtime' boot step; consumers reach it through `Pick<>` slices on ManagerDeps (D-01).
 *
 * Construction only allocates empty collections: no I/O and no timer (sidecar exit contract).
 */
import { createPlatformCaptureQueue } from './platformCapture'
import type { PlatformCaptureQueue } from './platformCapture'

export interface SteamLaunchRuntime {
  platformCapture: PlatformCaptureQueue
}

export function createSteamLaunchRuntime(): SteamLaunchRuntime {
  return {
    platformCapture: createPlatformCaptureQueue()
  }
}
