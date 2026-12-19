/**
 * Behavioural coverage of the `refreshLibrary` dispatch against the production sidecar wiring
 * (90-18). The `launch` cases this file held went with the channel in 98.2-06: Play is a native
 * invoke of the Rust shell, held by `gamelib-app`'s `golden/launch` and `launch_native`'s tests.
 *
 * Drives the REAL sidecar RPC server in-process, exactly as `skeletonFlows.test.ts` does —
 * a real invoke frame written to stdin, real emitted frames read back — so this exercises
 * `handlers.ts`'s `registerSteamFlows()` registration and the real transport, not a
 * hand-built call to the handler.
 */
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'

// Per case (reset in freshRegistry): the boot is handed this root so the stores a case seeds
// and the boot's own stores share one file-cell table, as the old module-level registry did.
let testRoot = createTestStoreRoot()
import { createMockSteamUser } from 'backend/testUtils/testSteamUser'

// ── os — same disposable-homedir redirect as skeletonFlows.test.ts. Without it this suite
// would reach the developer's real `~/Library/Application Support/GameLib` store files. ──
jest.mock('os', () => {
  const actual = jest.requireActual('os')
  const path = jest.requireActual('path')
  return {
    ...actual,
    homedir: () =>
      path.join(actual.tmpdir(), `gamelib-steamflows-test-home-${process.pid}`)
  }
})

// ── electron / electron-store — route Jest's own module resolution at the real sidecar
// shims, same as skeletonFlows.test.ts (see that file's header for the full reasoning). ──
// ── axios — the boot wires the real online monitor, which would otherwise make a live
// network call from this suite. Same stub as skeletonFlows.test.ts. ──────────────────────
jest.mock('axios', () => {
  const mockInstance = {
    get: jest.fn(() => Promise.resolve({ data: {} })),
    head: jest.fn(() => Promise.resolve({ status: 200 }))
  }
  return {
    __esModule: true,
    default: {
      head: jest.fn(() => Promise.resolve({ status: 200 })),
      create: jest.fn(() => mockInstance)
    }
  }
})

// ── backend/utils mock — no real on-disk Steam install to scan in CI. ────────────────────
jest.mock('backend/utils', () => ({
  getSteamLibraries: jest.fn(),
  getFileSize: jest.fn()
}))

// ── backend/constants/environment mock — pins the host facts regardless of the OS running
// this test. ──────────────────────────────────────────────────────────────────────────────
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true
}))

// ── SteamUser mock — mirrors skeletonFlows.test.ts / library.test.ts's LIB-01
// convention; automocked, no factory. ──────────────────────────────────────────────────────
// The boot builds its session shim through createSteamSessionShim; hand it the suite's one jest-fn double (66.3-16).
// `mock`-prefixed so the hoisted factory may reference it; it is initialised before the first require.
const mockSteamUser = createMockSteamUser()
jest.mock('../../storeManagers/steam/session/sessionShim', () => ({
  createSteamSessionShim: () => mockSteamUser
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────────────────
import { bootFresh, writeInvoke } from './helpers/sidecarHarness'

// D-08: every case boots the sidecar once, in a fresh module registry. Module
// handles the cases configure or inspect are rebound from that registry in
// freshRegistry() (run before each case, ahead of any mock configuration), and
// boot() then boots without a second reset.
let getSteamLibraries: typeof import('backend/utils').getSteamLibraries

function freshRegistry(): void {
  jest.resetModules()
  testRoot = createTestStoreRoot()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  ;({ getSteamLibraries } = require('backend/utils'))
  /* eslint-enable @typescript-eslint/no-require-imports */
}

/** Waits a couple of microtask/macrotask turns for async invoke handlers to resolve. */
async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

// 90-18 (D-10, Pitfall 2, T-90-55, T-d61-03): the refreshLibrary dispatch ARMS the Steam trigger in Rust and awaits the
// arm before the fan-out, so the one-shot grant it arms exists before the Rust Refresh it triggers starts. Which runner
// may arm, and which origin grants a logon, is Rust's (`golden/trigger`); what is pinned here is that EVERY dispatch
// shape reaches the arm, with the renderer's raw values, and that no manager's refresh() starts before it settles.
describe('sidecar Steam flows — refreshLibrary arms the trigger before the fan-out (90-18)', () => {
  type Arm = { runner: unknown; origin: unknown }
  let arms: Arm[]
  /** Settles every arm still pending, in the order they were sent. */
  let settleArms: () => void

  /** A boot whose auth-trigger slot sends its `steamsvc_note_*` calls to a recorder that settles only on demand. */
  function bootArming() {
    arms = []
    const pending: Array<() => void> = []
    settleArms = () => {
      for (const settle of pending.splice(0)) settle()
    }
    const { createTestSteamSession } =
      // eslint-disable-next-line @typescript-eslint/no-require-imports
      require('backend/testUtils/testSteamSession') as typeof import('backend/testUtils/testSteamSession')
    const session = createTestSteamSession({
      requestRustInvoke: ((channel: string, args: unknown[]) => {
        if (channel === 'steamsvc_note_refresh_trigger') {
          arms.push(args[0] as Arm)
          return new Promise((resolve) => pending.push(() => resolve({})))
        }
        return Promise.resolve({})
      }) as never
    })
    return bootFresh({
      reuseRegistry: true,
      services: { storeRoot: testRoot, steamSession: session }
    })
  }

  beforeEach(() => {
    freshRegistry()
    jest.mocked(getSteamLibraries).mockResolvedValue([])
  })

  afterEach(() => {
    jest.restoreAllMocks()
  })

  it.each([
    {
      label: 'a Steam runner and a deliberate origin',
      args: ['steam', 'action-icons-refresh-button'],
      sent: { runner: 'steam', origin: 'action-icons-refresh-button' }
    },
    {
      label: 'all runners',
      args: ['all', 'login-success'],
      sent: { runner: 'all', origin: 'login-success' }
    },
    {
      label: 'no runner, the mount-time call as a Tauri transport sends it',
      args: [null],
      sent: { runner: null, origin: null }
    },
    {
      label: 'a named non-Steam runner (Rust arms nothing for it)',
      args: ['gog', 'login-success'],
      sent: { runner: 'gog', origin: 'login-success' }
    },
    {
      label: 'a named runner and no origin',
      args: ['legendary'],
      sent: { runner: 'legendary', origin: null }
    }
  ])(
    'a dispatch with $label sends one arm, and no manager refreshes before it settles',
    async ({ args, sent }) => {
      const { input, frames, services } = bootArming()
      const spies = Object.values(services.managers.library).map((manager) =>
        jest
          .spyOn(manager, 'refresh')
          .mockResolvedValue({ stdout: '', stderr: '' })
      )

      writeInvoke(input, 'arm-1', 'refreshLibrary', args)
      await flush()

      expect(arms).toEqual([sent])
      spies.forEach((spy) => expect(spy).not.toHaveBeenCalled())
      expect(frames.find((f) => f.id === 'arm-1')).toBeUndefined()

      settleArms()
      await flush()

      expect(spies.filter((spy) => spy.mock.calls.length > 0)).toHaveLength(
        args[0] === null || args[0] === 'all' ? spies.length : 1
      )
      expect(frames.find((f) => f.id === 'arm-1')).toMatchObject({
        id: 'arm-1',
        ok: true
      })
    }
  )

  it('an arm that fails never fails the refresh: the managers still run', async () => {
    arms = []
    const { createTestSteamSession } =
      // eslint-disable-next-line @typescript-eslint/no-require-imports
      require('backend/testUtils/testSteamSession') as typeof import('backend/testUtils/testSteamSession')
    const session = createTestSteamSession({
      requestRustInvoke: (() =>
        Promise.reject(new Error('arm refused'))) as never
    })
    const { input, frames, services } = bootFresh({
      reuseRegistry: true,
      services: { storeRoot: testRoot, steamSession: session }
    })
    const spy = jest
      .spyOn(services.managers.library.gog, 'refresh')
      .mockResolvedValue({ stdout: '', stderr: '' })

    writeInvoke(input, 'arm-fail-1', 'refreshLibrary', ['gog'])
    await flush()

    expect(spy).toHaveBeenCalledTimes(1)
    expect(frames.find((f) => f.id === 'arm-fail-1')).toMatchObject({
      id: 'arm-fail-1',
      ok: true
    })
  })
})
