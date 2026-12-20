/**
 * The CrossOver locator the Steam consumer tests start a test Steam bottle from (87-56c, replacing `testEngineRuntime.ts`).
 * No jest APIs: a plain function. 98.3-16: the fake transport that stood beside it (`createTestEngineTransport`) is deleted
 * with its last user.
 */
import { crossoverBinDirSync } from '../enginewine/twin'
import type { SteamCrossoverLocator } from '../storeManagers/steam/bottle'
import { crossoverHintWineBins } from '../storeManagers/steam/engine/crossoverBinDir'

/**
 * @public Reached by `testSteamBottle.ts` through a lazy `require` (a static import would load the Steam bottle at module
 * load), which knip does not follow.
 *
 * The CrossOver locator a test Steam bottle starts from, wired as the boot's facade is (87-56b): the synchronous read is
 * the twin of Rust's `resolve_bin_dir_sync`.
 */
export function createTestCrossoverLocator(
  userHome: string
): SteamCrossoverLocator {
  return {
    resolveCrossoverBinDir: (opts) =>
      crossoverBinDirSync(userHome, crossoverHintWineBins(opts ?? {})) ??
      undefined
  }
}
