/**
 * A fresh, isolated Steam install runtime for consumer tests (66.4-09). Plain object, no jest APIs:
 * every call builds its own lock table and counters, so two tests never share state. Required lazily
 * (testServices builds one by default for every suite, and loading it at import would pull the steam
 * modules in ahead of suites that mock them). Takes no transport since 90.1-26 (the depot job registry
 * left with `depotRust/`).
 */
import type { SteamInstallRuntime } from '../storeManagers/steam/steamInstallRuntime'

export function createTestSteamInstallRuntime(): SteamInstallRuntime {
  /* eslint-disable @typescript-eslint/no-require-imports */
  const { createSteamInstallRuntime } =
    require('../storeManagers/steam/steamInstallRuntime') as typeof import('../storeManagers/steam/steamInstallRuntime')
  /* eslint-enable @typescript-eslint/no-require-imports */
  return createSteamInstallRuntime()
}
