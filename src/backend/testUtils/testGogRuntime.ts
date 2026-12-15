/**
 * A fresh, isolated GOG runtime for consumer tests (66.4-10, 92.1-16). Every call builds its own mirror, so two tests
 * never share state. Required lazily so suites that mock gog modules are not pulled in at import.
 */
import type { GogRuntime } from '../storeManagers/gog/gogRuntime'

export function createTestGogRuntime(): GogRuntime {
  /* eslint-disable @typescript-eslint/no-require-imports */
  const { createGogRuntime } =
    require('../storeManagers/gog/gogRuntime') as typeof import('../storeManagers/gog/gogRuntime')
  /* eslint-enable @typescript-eslint/no-require-imports */
  return createGogRuntime()
}
