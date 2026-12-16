/**
 * Behavioural dispatch coverage for `handleLaunch` against the production sidecar wiring
 * (Phase 34.5 gap cycle 6, plan 34.5-46).
 *
 * `skeletonFlows.test.ts` is this cycle's Steam-side regression detector and stays
 * untouched — its Test 2/Test 3 `launch` coverage both pass `runner: 'steam'`, so a
 * runner-blind handler and a runner-aware one are indistinguishable to them. This file
 * exists for the coverage hole that shape leaves: a NON-steam runner's dispatch, and the
 * unknown-runner fail-closed guard.
 *
 * Drives the REAL sidecar RPC server in-process, exactly as `skeletonFlows.test.ts` does —
 * a real invoke frame written to stdin, real emitted frames read back — so this exercises
 * `handlers.ts`'s `registerSteamFlows()` registration and the real transport, not a
 * hand-built call to `handleLaunch` (a test reconstructing the call site is a replica and
 * drifts silently; this phase has an in-cycle precedent in plan 34.5-45's
 * `shortcutsFlows.test.ts` finding, where a mock asserted the defect as correct).
 *
 * `backend/storeManagers` and `storeManagers/steam/games` are DELIBERATELY left unmocked —
 * mocking either would erase the very dispatch this test exists to observe. Only
 * `backend/launchrust/launcher`'s `launchEventCallback` is mocked, to keep the assertion about
 * DISPATCH (was the right function called, with the right runner) rather than about a real
 * non-Steam launch succeeding end to end.
 */
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'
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

// ── backend/constants/environment mock — pins the native (non-bottle) Steam branch
// deterministically regardless of the host OS running this test. ─────────────────────────
// The runtime `process.platform` pin below is also needed: since 721c2fa01 `shell.openExternal`
// calls `shouldOpenInBackground(process.platform, ...)` at call time, so on a Mac the
// `isMac:false` mock alone still spawns a real detached `/usr/bin/open -g steam://...`
// and never writes the `openExternal` frame.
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

// ── backend/launchrust/launcher mock (88.3-17: the launcher module moved there in 88.3-16) — the ONLY store-manager-adjacent mock in this file. Isolates
// the assertion to DISPATCH (was launchEventCallback called, with runner='gog') rather than
// a real GOG launch succeeding — a real launch would need a real install path, wine
// version, etc. that this test has no business constructing.
const launchEventCallbackMock = jest.fn()
jest.mock('../../launchrust/launcher', () => ({
  // The boot builds the launcher through createLauncher (66.1-23); the mock hands back only the
  // member this file asserts on.
  // `requestRustInvoke` is the one real member: the Steam launch dispatch reads it from the launcher
  // (86-09), so the recent-games shim reaches the booted transport and Test D can see its frame.
  createLauncher: (deps: { requestRustInvoke: unknown }) => ({
    launchEventCallback: (...args: unknown[]) =>
      launchEventCallbackMock(...args),
    requestRustInvoke: deps.requestRustInvoke
  })
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────────────────
import { bootFresh, writeInvoke } from './helpers/sidecarHarness'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_INFO_RECENT_ADD,
  RUST_MAIN_WINDOW_HIDE,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_ROUTE
} from 'common/types/sidecarTransport'

// D-08: every case boots the sidecar once, in a fresh module registry. Module
// handles the cases configure or inspect are rebound from that registry in
// freshRegistry() (run before each case, ahead of any mock configuration), and
// boot() then boots without a second reset.
let getSteamLibraries: typeof import('backend/utils').getSteamLibraries
// The library the sidecar reads is the booted state's mirror (89-20): a session handed to the boot, seeded through the handle.
let steamSession: import('backend/services/types').SteamSessionServices
let steamLibrary: import('backend/testUtils/steamLibrarySeed').SteamLibraryTestHandle
let createGlobalConfig: typeof import('backend/config').createGlobalConfig

function freshRegistry(): void {
  jest.resetModules()
  testRoot = createTestStoreRoot()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  ;({ getSteamLibraries } = require('backend/utils'))
  steamSession = (
    require('backend/testUtils/testSteamSession') as typeof import('backend/testUtils/testSteamSession')
  ).createTestSteamSession()
  steamLibrary = (
    require('backend/testUtils/steamLibrarySeed') as typeof import('backend/testUtils/steamLibrarySeed')
  ).steamLibraryTestHandle(steamSession.libraryState)
  ;({ createGlobalConfig } = require('backend/config'))
  /* eslint-enable @typescript-eslint/no-require-imports */
}

const boot = () =>
  bootFresh({
    reuseRegistry: true,
    services: { storeRoot: testRoot, steamSession }
  })

/** Waits a couple of microtask/macrotask turns for async invoke handlers to resolve. */
async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

// Pin the native Linux branch of shell.openExternal regardless of host OS (see the
// environment mock above): restored afterAll, same idiom as openExternalBackground.test.ts.
const realPlatform = process.platform
beforeAll(() => {
  Object.defineProperty(process, 'platform', { value: 'linux' })
})
afterAll(() => {
  Object.defineProperty(process, 'platform', { value: realPlatform })
})

describe('sidecar Steam flows — runner-aware launch dispatch (gap cycle 6, plan 34.5-46)', () => {
  beforeEach(() => {
    freshRegistry()
    jest.mocked(getSteamLibraries).mockResolvedValue([])
    launchEventCallbackMock.mockReset()
    launchEventCallbackMock.mockResolvedValue({ status: 'done' })
    // Same reasoning for the library cache Test D seeds: cleared here so no other test in this
    // file (run before or after it) can observe a leaked '999003' library entry.
    steamLibrary.clear()
  })

  // Test A (the defect, RED before Task 1's fix): a launch invoke for runner='gog'
  // produces ZERO openExternal frames whose URL is steam://. Against the pre-fix handler
  // (`new SteamGame(appName)` unconditionally) this test FAILS because
  // steam://rungameid/... is emitted — that failure is the point of it; see the SUMMARY
  // for the verbatim RED output captured at authoring time.
  it("Test A: a launch invoke for runner='gog' dispatches to launchEventCallback with runner='gog' and emits no steam:// openExternal frame", async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'launch-gog-1', 'launch', [
      { appName: '1207659037', runner: 'gog' }
    ])
    await flush()

    // Asserted FIRST and deliberately: against the pre-fix handler this is the assertion
    // that fails, and its failure output names the actual steam:// URL that was wrongly
    // emitted for a GOG title — the decisive RED evidence, not merely "dispatch didn't
    // happen".
    const openExternal = frames.filter(
      (frame) =>
        frame.kind === 'openExternal' &&
        typeof (frame.args as unknown[] | undefined)?.[0] === 'string' &&
        ((frame.args as unknown[])[0] as string).startsWith('steam://')
    )
    expect(openExternal).toHaveLength(0)

    expect(launchEventCallbackMock).toHaveBeenCalledTimes(1)
    expect(launchEventCallbackMock).toHaveBeenCalledWith(
      expect.objectContaining({ runner: 'gog', appName: '1207659037' })
    )

    const response = frames.find((frame) => frame.id === 'launch-gog-1')
    expect(response).toMatchObject({
      id: 'launch-gog-1',
      ok: true,
      result: { status: 'done' }
    })
  })

  // Test B (the guard): an unrecognised runner — absent, and each of a prototype-chain
  // name — is rejected at the Phase 67 schema boundary (ok: false), emits no openExternal frame, and calls no
  // manager/launchEventCallback at all.
  describe('Test B: unknown-runner guard', () => {
    const badRunners: Array<{ label: string; runner: unknown }> = [
      { label: 'absent', runner: undefined },
      { label: "'STEAM' (wrong case)", runner: 'STEAM' },
      { label: "'constructor'", runner: 'constructor' }
    ]

    it.each(badRunners)(
      'runner=$label is rejected by the channel schema, emits no openExternal frame, and calls no manager',
      async ({ runner, label }) => {
        const { input, frames } = boot()
        const args: Record<string, unknown> = { appName: 'some-app-id' }
        if (runner !== undefined) {
          args.runner = runner
        }
        writeInvoke(input, `launch-bad-${label}`, 'launch', [args])
        await flush()

        expect(launchEventCallbackMock).not.toHaveBeenCalled()

        const openExternal = frames.find(
          (frame) => frame.kind === 'openExternal'
        )
        expect(openExternal).toBeUndefined()

        const response = frames.find(
          (frame) => frame.id === `launch-bad-${label}`
        )
        expect(response).toMatchObject({
          id: `launch-bad-${label}`,
          ok: false
        })
      }
    )
  })

  /** Answers each `channel` rustInvoke frame with `answer` (Rust's steamlaunch ops, 90.2-24); returns those frames. */
  function answerRust(
    input: import('stream').PassThrough,
    frames: Array<Record<string, unknown>>,
    channel: string,
    answer: unknown
  ): Array<Record<string, unknown>> {
    const calls = frames.filter(
      (frame) => frame.kind === 'rustInvoke' && frame.channel === channel
    )
    for (const call of calls) {
      input.write(
        `${JSON.stringify({ id: call.id, ok: true, result: answer })}\n`
      )
    }
    return calls
  }
  const answerSteamPlay = (
    input: import('stream').PassThrough,
    frames: Array<Record<string, unknown>>,
    answer: unknown
  ) => answerRust(input, frames, RUST_STEAMLAUNCH_PLAY, answer)
  // 97.3-02: the router's prepareBridgeLaunch reads the route before Play; a native route skips the bridge update gate.
  const answerNativeRoute = (
    input: import('stream').PassThrough,
    frames: Array<Record<string, unknown>>
  ) => answerRust(input, frames, RUST_STEAMLAUNCH_ROUTE, { kind: 'native' })

  // Test C (Steam parity, 90.2-24 SC3): a Steam launch invoke is the Steam router's Play, one `steamlaunch_play` call
  // with the appId. The steam:// URL, the flight and the watch are Rust's now (golden launch family), so the sidecar
  // opens nothing itself, and the launch answers done when Rust answers true.
  it("Test C: a launch invoke for runner='steam' is one steamlaunch_play call and responds done", async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'launch-steam-1', 'launch', [
      { appName: '999002', runner: 'steam' }
    ])
    await flush()
    expect(answerNativeRoute(input, frames).map((frame) => frame.args)).toEqual(
      [[{ appId: '999002', op: 'launch' }]]
    )
    await flush()
    const plays = answerSteamPlay(input, frames, true)
    await flush()

    expect(launchEventCallbackMock).not.toHaveBeenCalled()
    expect(plays.map((frame) => frame.args)).toEqual([[{ appId: '999002' }]])
    expect(
      frames.find((frame) => frame.kind === 'openExternal')
    ).toBeUndefined()

    const response = frames.find((frame) => frame.id === 'launch-steam-1')
    expect(response).toMatchObject({
      id: 'launch-steam-1',
      ok: true,
      result: { status: 'done' }
    })
  })

  // Test D (Phase 35 plan 20, D-35-19-06, live-gate criterion 6; 90.2-24): a Steam launch records exactly one
  // recent-games entry. Rust's Play writes it for every launch it answers itself (`play.rs` `add_recent`), so the
  // sidecar must add none of its own: a second write here is the double entry this guards. The TS bridge branch's one
  // write (a launch inside an adopted flight) is the router test's (`steamRouter.test.ts`).
  it("Test D: a Steam launch Rust answered adds no recent-games entry of the sidecar's own (Rust's Play writes the one)", async () => {
    steamLibrary.set('999003', {
      app_name: '999003',
      title: 'Test D Steam Game',
      runner: 'steam',
      is_installed: true
    } as SteamGameInfo)

    const { input, frames } = boot()
    writeInvoke(input, 'launch-steam-recent-1', 'launch', [
      { appName: '999003', runner: 'steam' }
    ])
    await flush()
    expect(answerNativeRoute(input, frames)).toHaveLength(1)
    await flush()
    expect(answerSteamPlay(input, frames, true)).toHaveLength(1)
    await flush()

    const response = frames.find(
      (frame) => frame.id === 'launch-steam-recent-1'
    )
    expect(response).toMatchObject({
      id: 'launch-steam-recent-1',
      ok: true,
      result: { status: 'done' }
    })
    const recentAdds = frames.filter(
      (frame) =>
        frame.kind === 'rustInvoke' && frame.channel === RUST_INFO_RECENT_ADD
    )
    expect(recentAdds).toHaveLength(0)
  })

  // Phase 81 D-05 / 90.2-24: the refused-restart notice's one-shot is the router's `launchWithoutSteam()`, one
  // `steamlaunch_launch_without_steam_once` call; the appId is still checked here first (T-81-23).
  it('steamLaunchWithoutSteamOnce is one Rust one-shot call with the appId, answering its boolean', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'once-1', 'steamLaunchWithoutSteamOnce', ['999004'])
    await flush()
    const calls = answerRust(
      input,
      frames,
      RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
      false
    )
    await flush()
    expect(calls.map((frame) => frame.args)).toEqual([[{ appId: '999004' }]])
    expect(frames.find((frame) => frame.id === 'once-1')).toMatchObject({
      ok: true,
      result: false
    })
  })

  it('steamLaunchWithoutSteamOnce refuses a non-numeric appId before any Rust call', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'once-bad', 'steamLaunchWithoutSteamOnce', ['../x'])
    await flush()
    expect(
      frames.filter(
        (frame) =>
          frame.kind === 'rustInvoke' &&
          frame.channel === RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE
      )
    ).toEqual([])
    // The channel schema refuses it at the boundary (the handler's own regex is the second check).
    expect(frames.find((frame) => frame.id === 'once-bad')).toMatchObject({
      ok: false
    })
  })

  // quick 261108-kpc: "Hide GameLib for every launch" must also cover in-app Steam launches,
  // which never pass through launcher.ts. isMac is mocked false here, so the tray gate applies.
  it.each([
    { minimizeOnLaunch: true, noTrayIcon: false, hides: true },
    { minimizeOnLaunch: true, noTrayIcon: true, hides: false },
    { minimizeOnLaunch: false, noTrayIcon: false, hides: false }
  ])(
    'in-app steam launch with $minimizeOnLaunch/$noTrayIcon hides=$hides',
    async ({ minimizeOnLaunch, noTrayIcon, hides }) => {
      // The boot's real global config, with only the two launch-hide settings overridden.
      const real = createGlobalConfig({
        requestRustInvoke: jest.fn(),
        root: createTestStoreRoot(),
        paths: createContainedHomeAppPaths()
      })
      const config = new Proxy(real, {
        get: (target, key) => {
          if (key === 'getSettings') {
            return () => ({
              ...target.getSettings(),
              minimizeOnLaunch,
              noTrayIcon
            })
          }
          const member = Reflect.get(target, key) as unknown
          return typeof member === 'function' ? member.bind(target) : member
        }
      })

      const { input, frames } = bootFresh({
        reuseRegistry: true,
        services: { storeRoot: testRoot, config, steamSession }
      })
      writeInvoke(input, 'launch-steam-hide', 'launch', [
        { appName: '999002', runner: 'steam' }
      ])
      await flush()

      const hideFrames = frames.filter(
        (frame) =>
          frame.kind === 'rustInvoke' && frame.channel === RUST_MAIN_WINDOW_HIDE
      )
      expect(hideFrames).toHaveLength(hides ? 1 : 0)
    }
  )
})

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
