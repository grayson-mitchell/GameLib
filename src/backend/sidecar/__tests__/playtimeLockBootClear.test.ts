/**
 * The sidecar no longer clears a stranded GOG playtime-sync lock at boot (92.1-10, D-17; finding A1 LEG 2, quick-260907-odi,
 * moved).
 *
 * The `lock` sentinel in the file-backed `playtimeSyncQueue` store used to be cleared by the sidecar's `playtime-lock-clear`
 * boot step (`clearStrandedPlaytimeSyncLock`). The GOG library init is Rust's from 92.1-10, and `gamelib_gog::playtime::
 * clear_stranded_lock` runs first inside it (`cargo test -p gamelib-gog` pins its warning line and its clean-boot silence), so the
 * one owner of the GOG playtime queue at boot is Rust. This file proves the TypeScript leg is off: a boot leaves a seeded lock
 * alone and logs no clear, and the bootstrap module no longer holds the helper.
 *
 * WHY A DEDICATED FILE: each case boots via `bootFresh()` in a fresh module registry (D-08); `bootstrap.test.ts` calls `init()`
 * long before any block added to it would run. NO per-suite `jest.mock('os', ...)`: containment is
 * `src/backend/jest.setupContainment.ts`'s, for the whole backend project.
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

const STRANDED_LOG_MESSAGE =
  '[bootstrap] Cleared a stranded GOG playtime sync lock left by an interrupted sync'

describe('92.1-10 -- the sidecar boot no longer touches the GOG playtime sync lock (Rust clears it)', () => {
  it('a boot leaves a seeded lock alone and logs no clear', () => {
    let freshQueue!: {
      has: (key: string) => boolean
      set: (key: string, value: unknown[]) => void
    }
    let logWarningSpy!: jest.SpyInstance
    const root = createTestStoreRoot()
    bootFresh({
      services: { storeRoot: root },
      before: () => {
        /* eslint-disable @typescript-eslint/no-require-imports */
        // The TS `gog_playtime_sync_queue` registration is deleted (92.1-16); the file is Rust's, so the lock is seeded through a
        // bare CacheStore over the same file.
        const CacheStore = require('../../cache').default
        freshQueue = new CacheStore('gog_playtime_sync_queue', undefined, {
          root,
          kind: 'user-state'
        })
        logWarningSpy = jest.spyOn(require('../../logger'), 'logWarning')
        /* eslint-enable @typescript-eslint/no-require-imports */
        freshQueue.set('lock', [])
        expect(freshQueue.has('lock')).toBe(true)
      }
    })

    // The TS boot step is gone: the lock is Rust's to clear, so it is still there after the TS boot.
    expect(freshQueue.has('lock')).toBe(true)
    expect(
      logWarningSpy.mock.calls.some(
        ([message]) => message === STRANDED_LOG_MESSAGE
      )
    ).toBe(false)
    logWarningSpy.mockRestore()
  })

  it('the bootstrap module no longer holds the clear, its boot step or the GOG queue store', () => {
    bootFresh()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const bootstrap = require('../bootstrap') as Record<string, unknown>
    expect(bootstrap.clearStrandedPlaytimeSyncLock).toBeUndefined()
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'bootstrap.ts'), 'utf8')
    )
    expect(source).not.toMatch(/clearStrandedPlaytimeSyncLock/)
    expect(source).not.toMatch(/'playtime-lock-clear'/)
    expect(source).not.toMatch(/playtimeSyncQueue/)
  })
})
