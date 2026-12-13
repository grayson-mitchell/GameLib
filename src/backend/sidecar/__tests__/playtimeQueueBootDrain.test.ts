/**
 * The sidecar no longer drains the queued GOG playtime at boot (92.1-10, D-17; todo 2026-09-06, quick-260908-wk0, moved).
 *
 * The `playtime-queue-drain` boot step ran `library.gog.syncQueuedPlaytime()` once online. From 92.1-10 the GOG library manager the
 * sidecar builds is the thin router over Rust (`GogRouterLibrary`, no `syncQueuedPlaytime`), and Rust owns the drain: the boot
 * task calls `playtime::drain_when_online` after its init, and the engine's online transition pays an owed one
 * (`presence::on_online`). This file proves the TypeScript leg is off, so no commit has two drains (T-92.1-24): the boot builds
 * the router, the bootstrap module no longer holds the helper, and the boot step is gone.
 *
 * WHY A DEDICATED FILE: each case boots via `bootFresh()` in a fresh module registry (D-08). NO per-suite `jest.mock('os', ...)`:
 * containment is `src/backend/jest.setupContainment.ts`'s.
 */

// ── axios — never a real network call (initOnlineMonitor()'s pingSites() runs during init()) ─
jest.mock('axios', () => ({
  __esModule: true,
  default: {
    head: jest.fn(() => Promise.resolve({ status: 200 })),
    get: jest.fn(),
    create: jest.fn(() => ({ get: jest.fn(), head: jest.fn() }))
  }
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { bootFresh } from './helpers/sidecarHarness'

describe('92.1-10 -- the sidecar boot no longer drains the queued GOG playtime (Rust does)', () => {
  it('the boot builds the router as the GOG manager, which has no queued-playtime drain to call', () => {
    const { services } = bootFresh({
      services: { storeRoot: createTestStoreRoot() }
    })
    /* eslint-disable @typescript-eslint/no-require-imports */
    const { GogRouterLibrary } =
      require('../../storeManagers/gog/router/gogRouterLibrary') as typeof import('../../storeManagers/gog/router/gogRouterLibrary')
    /* eslint-enable @typescript-eslint/no-require-imports */
    const gog = services.managers?.library.gog as unknown
    expect(gog).toBeInstanceOf(GogRouterLibrary)
    expect((gog as Record<string, unknown>).syncQueuedPlaytime).toBeUndefined()
  })

  it('the bootstrap module no longer holds the drain helper or its boot step', () => {
    bootFresh()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const bootstrap = require('../bootstrap') as Record<string, unknown>
    expect(bootstrap.syncQueuedPlaytimeWhenOnline).toBeUndefined()
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'bootstrap.ts'), 'utf8')
    )
    expect(source).not.toMatch(/syncQueuedPlaytime/)
    expect(source).not.toMatch(/'playtime-queue-drain'/)
  })
})
