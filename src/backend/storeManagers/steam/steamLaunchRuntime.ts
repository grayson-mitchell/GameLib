/**
 * The boot-owned Steam launch-path runtime (66.4-06, D-05).
 *
 * The maps, chains and latches a Steam launch touches live in per-file `createX()` closures:
 * the DRM / overlay runner registry, the DRM-mode notice latch and the platform-capture chain.
 * (The bottle process monitor registry and the bottled-Steam raise loop left with the bottled launch's
 * move to Rust, 96.3-16.) This bundle builds one of each, once per boot, in the
 * 'steam-launch-runtime' boot step; consumers reach it through `Pick<>` slices on ManagerDeps (D-01).
 *
 * Construction only allocates empty collections: no I/O and no timer (sidecar exit contract).
 */
import { createDrmBridgeRunners } from './bridgeBottle'
import type { DrmBridgeRunners } from './bridgeBottle'
import { createDrmModeNoticeLatch } from './gameDrmLaunch'
import type { DrmModeNoticeLatch } from './gameDrmLaunch'
import { createPlatformCaptureQueue } from './platformCapture'
import type { PlatformCaptureQueue } from './platformCapture'

export interface SteamLaunchRuntime {
  drmRunners: DrmBridgeRunners
  drmNotice: DrmModeNoticeLatch
  platformCapture: PlatformCaptureQueue
}

export function createSteamLaunchRuntime(): SteamLaunchRuntime {
  return {
    drmRunners: createDrmBridgeRunners(),
    drmNotice: createDrmModeNoticeLatch(),
    platformCapture: createPlatformCaptureQueue()
  }
}
