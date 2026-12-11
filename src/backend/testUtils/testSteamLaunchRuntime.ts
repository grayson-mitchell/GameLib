/**
 * A fresh, isolated Steam launch runtime for consumer tests (66.4-06). Plain object, no jest APIs:
 * every call builds its own DRM runner registry, notice latch and capture chain, so two tests never
 * share state. The runtime chain is required lazily (testServices builds one by default for every
 * suite, and loading it at import would pull the steam launch modules in ahead of suites that mock
 * them).
 */
import type { SteamLaunchRuntime } from '../storeManagers/steam/steamLaunchRuntime'

export function createTestSteamLaunchRuntime(): SteamLaunchRuntime {
  /* eslint-disable @typescript-eslint/no-require-imports */
  const { createSteamLaunchRuntime } =
    require('../storeManagers/steam/steamLaunchRuntime') as typeof import('../storeManagers/steam/steamLaunchRuntime')
  /* eslint-enable @typescript-eslint/no-require-imports */
  return createSteamLaunchRuntime()
}
