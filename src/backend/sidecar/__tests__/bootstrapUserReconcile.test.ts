/**
 * Sidecar boot-time Epic/GOG user reconciliation (todo 2026-09-06, quick-260908-fre).
 *
 * `reconcileStoreUsersWhenOnline()` (`../bootstrap`) restores the boot-time side effect deleted
 * with `src/backend/main.ts` in commit `5643c7583` ("feat(35-14)!: delete the Electron entry
 * points") -- see the exported function's own doc comment in `bootstrap.ts` for the full
 * provenance, the ported-source excerpt, and the design rationale (D1-D6) this suite proves.
 *
 * WHY A DEDICATED FILE, and not an addition to `bootstrapWirings.test.ts`. Verified at planning
 * time: `bootstrapWirings.test.ts` calls `init()` at ~L320, long before any new describe block
 * appended to it would run -- the module-scope `storeUserReconcileInitialized` guard would
 * already be consumed by that first call, so a wiring test placed there could only ever measure
 * a no-op. This is the exact reasoning `playtimeLockBootClear.test.ts`'s own docstring records
 * for its own existence, and this file follows its shape: a virgin file gets a virgin module
 * registry and a virgin guard flag for free, with zero module tricks.
 *
 * 91.1-12 (D-24): the Epic half asks Rust (`legendary_is_logged_in` through the `legendaryIsLoggedIn` shim) instead of reading
 * `user.json` itself, so every case controls that one answer: the boot's wiring proof answers the booted sidecar's `rustInvoke`
 * frame (`rustAnswers`), the direct calls hand the helper a `requestRustInvoke` mock. The helper's callback is async now, so each
 * case lets the pending microtasks and the frame round trip settle (`settle()`) before it asserts.
 *
 * G-91.1-3 (WR-02 of the 91.1 review) splits the callback into one guarded leg per store, and cases 10-12 prove that a failed Epic
 * question no longer skips the GOG refresh.
 *
 * NO per-suite `jest.mock('os', ...)`. Containment is structural: `src/backend/jest.config.js`
 * registers `setupFiles: ['<rootDir>/src/backend/jest.setupContainment.ts']` for the whole
 * `Backend` project, redirecting HOME/USERPROFILE/APPDATA/XDG_* before any test file's own
 * imports run -- and `jest.setupContainment.ts` SHADOWS any per-suite `os` mock this file might
 * otherwise declare (established fact 8 / the recorded `per-suite-jest-mock-os-is-inert` finding),
 * so declaring one here would be actively misleading, not merely redundant. This file never
 * references the `'node:os'` specifier anywhere, so `structuralContainment.test.ts`'s `node:os`
 * + `homedir`/`userInfo` gate (established fact 12) stays inert even though this suite mentions
 * `'userInfo'` (the configStore key) throughout.
 */

// ── electron / electron-store — route Jest's resolution at the REAL sidecar shims ──────────
// ── axios — never a real network call (initOnlineMonitor()'s pingSites() runs during init()) ─
jest.mock('axios', () => ({
  __esModule: true,
  default: {
    head: jest.fn(() => Promise.resolve({ status: 200 })),
    get: jest.fn(),
    create: jest.fn(() => ({ get: jest.fn(), head: jest.fn() }))
  }
}))

// ── online_monitor — invoke runOnceWhenOnline's callback INLINE so every assertion below is
//    synchronous (case 6 excepted, which awaits one microtask flush). This is the standard
//    pattern across the sidecar suites (see this repo's other *Flows.test.ts files driving
//    fetchLastestReleases the same way). `initOnlineMonitor` is stubbed to a no-op so init()'s
//    own real listener registration never runs against the mocked emitter shape; `isOnline` is
//    forced `true` for parity with "invoke inline" even though nothing here reads it directly.

// ── Imports (after mocks) ────────────────────────────────────────────────────
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { LogPrefix } from '../../logger'
import { bootFresh } from './helpers/sidecarHarness'
import { createStoreRegistry } from 'backend/stores/storeRegistry'
import { RUST_LEGENDARY_IS_LOGGED_IN } from 'common/types/sidecarTransport'

const EXPECTED_LOG_MESSAGE = 'User Not Found, removing it from Store'
const EXPECTED_LOG_OPTIONS = {
  prefix: LogPrefix.Backend,
  forceLog: true
}

interface World {
  GOGUser: typeof import('../../storeManagers/gog/user').GOGUser
  configStore: ReturnType<
    typeof import('../../constants/key_value_stores').createKvsStores
  >['configStore']
  loggerModule: typeof import('../../logger')
  /** The transport the direct calls hand the helper: arm its answer per case. */
  requestRustInvoke: jest.Mock
  reconcileStoreUsersWhenOnline: () => void
}
let lastWorld: World | undefined

/** Lets the async callback (the shim call, then its continuation) and the booted sidecar's frame round trip run. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn++) {
    await new Promise(setImmediate)
  }
}

/* eslint-disable @typescript-eslint/no-require-imports */
/**
 * Boots once (D-08) in a fresh module registry and returns THAT registry's modules: the mocks,
 * stores and logger a top-level import would hold belong to the registry that was reset away.
 * `resetMocks: true` strips every `jest.fn` implementation, so the inline-invoke behaviour is
 * re-armed in `before` on the fresh registry's own mock. `seed` runs in `before` as well, ahead
 * of the boot's own reconciliation pass. `epicLoggedIn` is what the booted sidecar's
 * `legendary_is_logged_in` frame is answered with; it defaults to signed in, so the boot's own (now asynchronous) pass leaves alone
 * what a direct-call case seeds afterwards.
 */
async function bootedWorld(opts?: {
  epicLoggedIn?: boolean
  seed?: (w: {
    configStore: ReturnType<
      typeof import('../../constants/key_value_stores').createKvsStores
    >['configStore']
  }) => void
}): Promise<World> {
  let GOGUser!: typeof import('../../storeManagers/gog/user').GOGUser
  let configStore!: ReturnType<
    typeof import('../../constants/key_value_stores').createKvsStores
  >['configStore']
  let loggerModule!: typeof import('../../logger')
  // The boot is handed this root so the store this case seeds and the boot's own share one cell.
  const root = createTestStoreRoot()
  bootFresh({
    services: { storeRoot: root },
    rustAnswers: {
      [RUST_LEGENDARY_IS_LOGGED_IN]: () => opts?.epicLoggedIn ?? true
    },
    before: () => {
      // Load bootstrap first so the module graph resolves in its natural order (requiring the
      // online_monitor mock first hits a circular import and drops its re-exports).
      require('../bootstrap')
      GOGUser = require('../../storeManagers/gog/user').GOGUser
      configStore = require('../../constants/key_value_stores').createKvsStores(
        { registry: createStoreRegistry(), root }
      ).configStore
      loggerModule = require('../../logger')
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      opts?.seed?.({ configStore })
    }
  })
  // The boot's own reconciliation pass is asynchronous now (a frame round trip): let it finish before the case acts.
  await settle()
  const requestRustInvoke = jest.fn()
  lastWorld = {
    GOGUser,
    configStore,
    loggerModule,
    requestRustInvoke,
    // The helper takes its stores as a dep (66.1-04); pass the same configStore the suite seeds.
    reconcileStoreUsersWhenOnline: () =>
      (
        require('../bootstrap') as {
          reconcileStoreUsersWhenOnline: (deps: {
            kvs: { configStore: unknown }
            onlineMonitor: { runOnceWhenOnline: (cb: () => unknown) => void }
            requestRustInvoke: jest.Mock
          }) => void
        }
      ).reconcileStoreUsersWhenOnline({
        kvs: { configStore },
        onlineMonitor: { runOnceWhenOnline: (cb) => cb() },
        requestRustInvoke
      })
  }
  return lastWorld
}
/* eslint-enable @typescript-eslint/no-require-imports */

const STALE_USER = {
  account_id: 'stale',
  displayName: 'Stale',
  user: 'stale-user'
}

describe('todo 2026-09-06 -- sidecar boot restores Epic/GOG user reconciliation', () => {
  // WIRING PROOF, deliberately the FIRST test in this file that calls `init()`: this is the
  // test that proves `reconcileStoreUsersWhenOnline` is actually CALLED from `init()`, not
  // merely present as an exported, uncalled function.
  it('wiring proof: one boot reconciles a logged-out Epic user and logs it', async () => {
    let logInfoSpy!: jest.SpyInstance
    const { configStore } = await bootedWorld({
      epicLoggedIn: false,
      seed: ({ configStore: store }) => {
        store.set('userInfo', STALE_USER)
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        logInfoSpy = jest.spyOn(require('../../logger'), 'logInfo')
      }
    })
    await settle()

    expect(configStore.has('userInfo')).toBe(false)
    expect(logInfoSpy).toHaveBeenCalledWith(
      EXPECTED_LOG_MESSAGE,
      EXPECTED_LOG_OPTIONS
    )
  })

  describe('reconcileStoreUsersWhenOnline() -- called directly', () => {
    afterEach(() => {
      lastWorld?.configStore.delete('userInfo')
    })

    it('case 2 -- Epic logged OUT: seeded userInfo is deleted, exact log call made, Rust asked with no arguments', async () => {
      const {
        GOGUser,
        configStore,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockResolvedValue(false)
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      configStore.set('userInfo', STALE_USER)
      const logInfoSpy = jest.spyOn(loggerModule, 'logInfo')

      reconcileStoreUsersWhenOnline()
      await settle()

      expect(requestRustInvoke).toHaveBeenCalledTimes(1)
      expect(requestRustInvoke).toHaveBeenCalledWith(
        RUST_LEGENDARY_IS_LOGGED_IN,
        []
      )
      expect(configStore.has('userInfo')).toBe(false)
      // Assert the options object, not just the message -- `forceLog` is the receipt D5 exists
      // to protect, and a message-only assertion would pass with it silently dropped.
      const matchingCalls = logInfoSpy.mock.calls.filter(
        ([message, options]) =>
          message === EXPECTED_LOG_MESSAGE &&
          JSON.stringify(options) === JSON.stringify(EXPECTED_LOG_OPTIONS)
      )
      expect(matchingCalls).toHaveLength(1)
    })

    it('case 3 -- Epic logged IN: seeded userInfo SURVIVES, no such log call made', async () => {
      const {
        GOGUser,
        configStore,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockResolvedValue(true)
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      configStore.set('userInfo', {
        account_id: 'live',
        displayName: 'Live',
        user: 'live-user'
      })
      const logInfoSpy = jest.spyOn(loggerModule, 'logInfo')

      reconcileStoreUsersWhenOnline()
      await settle()

      expect(configStore.get_nodefault('userInfo')).toEqual({
        account_id: 'live',
        displayName: 'Live',
        user: 'live-user'
      })
      expect(
        logInfoSpy.mock.calls.some(
          ([message]) => message === EXPECTED_LOG_MESSAGE
        )
      ).toBe(false)
    })

    it('case 4 -- GOG logged IN: getUserDetails() called exactly once', async () => {
      const { GOGUser, requestRustInvoke, reconcileStoreUsersWhenOnline } =
        await bootedWorld()
      requestRustInvoke.mockResolvedValue(true)
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(true)
      const gogGetUserDetailsSpy = jest
        .spyOn(GOGUser, 'getUserDetails')
        .mockResolvedValue(undefined)

      reconcileStoreUsersWhenOnline()
      // Flush the microtask the floated .catch() attaches to, so the spy's call is settled
      // before the test body returns.
      await settle()

      expect(gogGetUserDetailsSpy).toHaveBeenCalledTimes(1)
    })

    it('case 5 -- GOG logged OUT: getUserDetails() NOT called', async () => {
      const { GOGUser, requestRustInvoke, reconcileStoreUsersWhenOnline } =
        await bootedWorld()
      requestRustInvoke.mockResolvedValue(true)
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      const gogGetUserDetailsSpy = jest.spyOn(GOGUser, 'getUserDetails')

      reconcileStoreUsersWhenOnline()
      await settle()

      expect(gogGetUserDetailsSpy).not.toHaveBeenCalled()
    })

    it('case 6 -- never-fails-boot (async arm): a rejected getUserDetails() is caught and warned', async () => {
      const {
        GOGUser,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockResolvedValue(true)
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(true)
      jest
        .spyOn(GOGUser, 'getUserDetails')
        .mockRejectedValue(new Error('gogdl auth failed'))
      const logWarningSpy = jest.spyOn(loggerModule, 'logWarning')

      expect(() => reconcileStoreUsersWhenOnline()).not.toThrow()
      // This is what proves D4's `.catch` exists: without it, this rejection would surface as
      // an unhandled rejection instead of a caught, logged warning.
      await settle()

      expect(
        logWarningSpy.mock.calls.some(([message]) =>
          String(message).includes('reconcileStoreUsersWhenOnline')
        )
      ).toBe(true)
    })

    it('case 7 -- never-fails-boot (Epic arm): a rejected shim call is caught and warned, and the stored account is left alone', async () => {
      const {
        GOGUser,
        configStore,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockRejectedValue(
        new Error('legendary_is_logged_in:not-ready')
      )
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      configStore.set('userInfo', STALE_USER)
      const logWarningSpy = jest.spyOn(loggerModule, 'logWarning')

      expect(() => reconcileStoreUsersWhenOnline()).not.toThrow()
      await settle()

      expect(
        logWarningSpy.mock.calls.some(([message]) =>
          String(message).includes('reconcileStoreUsersWhenOnline')
        )
      ).toBe(true)
      // A failed question is not "signed out": the account stays until the lazy `getUserInfo` delete corrects it.
      expect(configStore.get_nodefault('userInfo')).toEqual(STALE_USER)
    })

    it('case 8 -- never-fails-boot (sync arm): a transport that throws on the call is caught and warned', async () => {
      const {
        GOGUser,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      // With `runOnceWhenOnline` mocked to invoke its callback INLINE (the preamble above), the
      // outer try/catch around the `runOnceWhenOnline(...)` registration call would also cover a
      // synchronous throw -- but the callback is async now, so a throw inside it becomes a
      // rejection of the discarded promise and only the callback's OWN try/catch keeps it from
      // escaping. Case 6 isolates the deferred (offline) timing; this one proves the throw is
      // caught and logged rather than left as an unhandled rejection.
      requestRustInvoke.mockImplementation(() => {
        throw new Error('transport closed')
      })
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      const logWarningSpy = jest.spyOn(loggerModule, 'logWarning')

      expect(() => reconcileStoreUsersWhenOnline()).not.toThrow()
      await settle()

      expect(
        logWarningSpy.mock.calls.some(([message]) =>
          String(message).includes('reconcileStoreUsersWhenOnline')
        )
      ).toBe(true)
    })

    it('case 9 -- a malformed answer is not "signed out": userInfo SURVIVES and no removal is logged', async () => {
      const {
        GOGUser,
        configStore,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockResolvedValue({ unexpected: true })
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(false)
      configStore.set('userInfo', STALE_USER)
      const logInfoSpy = jest.spyOn(loggerModule, 'logInfo')

      reconcileStoreUsersWhenOnline()
      await settle()

      expect(configStore.get_nodefault('userInfo')).toEqual(STALE_USER)
      expect(
        logInfoSpy.mock.calls.some(
          ([message]) => message === EXPECTED_LOG_MESSAGE
        )
      ).toBe(false)
    })

    it('case 10 -- a rejected Epic check still runs the GOG refresh, and the stored Epic account is left alone (G-91.1-3)', async () => {
      const {
        GOGUser,
        configStore,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockRejectedValue(
        new Error('legendary_is_logged_in:not-ready')
      )
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(true)
      const gogGetUserDetailsSpy = jest
        .spyOn(GOGUser, 'getUserDetails')
        .mockResolvedValue(undefined)
      configStore.set('userInfo', STALE_USER)
      const logWarningSpy = jest.spyOn(loggerModule, 'logWarning')

      expect(() => reconcileStoreUsersWhenOnline()).not.toThrow()
      await settle()

      expect(gogGetUserDetailsSpy).toHaveBeenCalledTimes(1)
      expect(
        logWarningSpy.mock.calls.some(([message]) =>
          String(message).includes(
            'reconcileStoreUsersWhenOnline: Epic signed-in check failed'
          )
        )
      ).toBe(true)
      expect(configStore.get_nodefault('userInfo')).toEqual(STALE_USER)
    })

    it('case 11 -- a transport that throws on the Epic call does not skip the GOG refresh (G-91.1-3)', async () => {
      const { GOGUser, requestRustInvoke, reconcileStoreUsersWhenOnline } =
        await bootedWorld()
      requestRustInvoke.mockImplementation(() => {
        throw new Error('transport closed')
      })
      jest.spyOn(GOGUser, 'isLoggedIn').mockReturnValue(true)
      const gogGetUserDetailsSpy = jest
        .spyOn(GOGUser, 'getUserDetails')
        .mockResolvedValue(undefined)

      expect(() => reconcileStoreUsersWhenOnline()).not.toThrow()
      await settle()

      expect(gogGetUserDetailsSpy).toHaveBeenCalledTimes(1)
    })

    it('case 12 -- a throw in the GOG leg is caught and warned, and the Epic leg still ran (G-91.1-3)', async () => {
      const {
        GOGUser,
        configStore,
        loggerModule,
        requestRustInvoke,
        reconcileStoreUsersWhenOnline
      } = await bootedWorld()
      requestRustInvoke.mockResolvedValue(false)
      jest.spyOn(GOGUser, 'isLoggedIn').mockImplementation(() => {
        throw new Error('gog config unreadable')
      })
      configStore.set('userInfo', STALE_USER)
      const logInfoSpy = jest.spyOn(loggerModule, 'logInfo')
      const logWarningSpy = jest.spyOn(loggerModule, 'logWarning')

      expect(() => reconcileStoreUsersWhenOnline()).not.toThrow()
      await settle()

      expect(
        logWarningSpy.mock.calls.some(([message]) =>
          String(message).includes(
            'reconcileStoreUsersWhenOnline: GOG check failed'
          )
        )
      ).toBe(true)
      expect(configStore.has('userInfo')).toBe(false)
      expect(
        logInfoSpy.mock.calls.some(
          ([message]) => message === EXPECTED_LOG_MESSAGE
        )
      ).toBe(true)
    })
  })
})
