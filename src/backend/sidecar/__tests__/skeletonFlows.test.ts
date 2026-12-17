/**
 * End-to-end flow integration test for the sidecar's curated Steam channels
 * (Phase 27 Plan 04 — Task 2).
 *
 * Drives the REAL sidecar RPC server in-process (bootstrap.test.ts's
 * real-shim black-box pattern — the shims under test are the actual
 * platform/index.ts and store_backend.ts modules, unmocked) against injected
 * `stream.PassThrough` pairs.
 *
 * **GAP FIX (2026-07-22):** this suite's config directory is NOT the real OS
 * config directory. Test 4 below writes fixture data (including a fake
 * refreshToken) through the real configStore/store_backend module instance, and a
 * previous incident (see `electronUntouched.test.ts`'s header) proved that
 * doing so against a developer's REAL
 * `~/Library/Application Support/GameLib/` is an active data-loss hazard. The
 * `jest.mock('os', ...)` below overrides `homedir()` to a disposable
 * per-process tmp directory so the real platformApi/store_backend CODE runs
 * (preserving this suite's fidelity), while the location it reads/writes can
 * never be the developer's real config directory.
 *
 * `jest.mock('electron', ...)` below points Jest's OWN module resolution at
 * platform/index.ts directly. `backend/store_backend` is not mocked (quick
 * 261121-pwt): the production conf-backed store runs. This is necessary, not
 * incidental: `src/backend/__mocks__/
 * electron.ts` and `.../electron-store.ts` are Jest manual mocks for
 * node_modules packages, which Jest auto-applies to EVERY backend test —
 * BEFORE Node's `Module._load` (which bootstrap.ts's own hook patches) is
 * ever consulted, since Jest implements its own module registry for
 * `import ... from 'electron'`. Left unmocked, every real flow handler
 * would run against those generic fixtures instead of THIS plan's actual
 * sidecar transport (no `shell` export at all in the adjacent manual mock,
 * and a differently-rooted `app.getPath`), so neither the
 * `shell.openExternal` -> `openExternal` RPC frame bridge nor the
 * `BrowserWindow.webContents.send` -> `pushGameToLibrary` notification
 * bridge — the exact seams this test exists to prove — would ever be
 * exercised. `jest.requireActual` resolves the SAME singleton module
 * instance `bootstrap.ts`/`sidecarRpc.ts` bind their transport onto, so this
 * is the real platformApi (over the production store), wired through Jest's mock system
 * instead of the production `Module._load` hook (which only takes effect in
 * the real bundled `build/main/sidecar.js` process, outside Jest).
 *
 * Only steam-user's network surface (`SteamUser.ensureConnected`/
 * `getClient`, mirroring library.test.ts's own LIB-01 convention) and
 * `backend/utils`'s `getSteamLibraries` (no real on-disk Steam install in
 * CI) are stubbed; `backend/constants/environment` is pinned to
 * `isMac:false` so `SteamGame.launch()`'s bottle-eligibility/metadata-fetch
 * branches (mac-only) never fire, keeping this test on the native
 * steam:// action-flow branch without a real network call to the Steam
 * store API. Every other module in the read/action flow paths (library.ts,
 * games.ts, stores.ts, backend/ipc.ts, main_window.ts,
 * platform/index.ts, sidecarRpc.ts, bootstrap.ts, steamFlowRegistration.ts,
 * handlers.ts) runs for real, unmodified.
 *
 * Assertions are made only on the observable RPC frames (SidecarRpcResponse
 * / SidecarNotification / the openExternal SidecarRpcRequest) — never on
 * internals — per the plan's own acceptance criteria.
 */
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'

// Per case (reset in freshRegistry): the boot is handed this root so the stores a case seeds
// and the boot's own stores share one file-cell table, as the old module-level registry did.
let testRoot = createTestStoreRoot()
import { createMockSteamUser } from 'backend/testUtils/testSteamUser'

// ── os — GAP FIX (2026-07-22): Test 4 below writes fixture data (including a
// fake refreshToken) through the real, unmocked configStore/store_backend module
// instance to prove the snapshot handler filters it out. That module resolves
// its on-disk path from `homedir()` (process/appPaths -> resolveAppDataDir), and on
// darwin there is no HOME/XDG_CONFIG_HOME override — left unmocked, this would
// write directly into the developer's REAL
// `~/Library/Application Support/GameLib/steam_store/config.json`, the exact
// file a previous version of `electronUntouched.test.ts` destroyed (see that
// file's header). Overriding `homedir()` to a disposable per-process tmp
// directory keeps the real platformApi/store_backend code paths under test (the
// whole point of this suite) while making it structurally impossible for any
// test in this file to touch real user data.
jest.mock('os', () => {
  const actual = jest.requireActual('os')
  const path = jest.requireActual('path')
  return {
    ...actual,
    homedir: () =>
      path.join(
        actual.tmpdir(),
        `gamelib-skeletonflows-test-home-${process.pid}`
      )
  }
})

// ── electron / electron-store — route Jest's own module resolution at the
// REAL sidecar shims (see module docstring above) ───────────────────────────
// ── axios — fix/steam-native-install-stability (33-05 live-gate gap): `init()` now wires
// the REAL `initOnlineMonitor()` (backend/online_monitor.ts), which -- now that the real
// platformApi's `net.isOnline()` returns `true` (mocked above) -- immediately calls the real
// `pingSites()`, a live `axios.head()` against github/epic/gog/cloudflare. Mocked so this suite
// (which drives the real, unmocked RPC/handler graph) never makes a real network call; `.create`
// is also stubbed for `backend/utils.ts`'s module-scope `axiosClient` singleton.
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

// ── backend/utils mock — no real on-disk Steam install to scan in CI ────────
jest.mock('backend/utils', () => ({
  getSteamLibraries: jest.fn(),
  getFileSize: jest.fn()
}))

// ── backend/constants/environment mock — pins the native (non-bottle,
// non-mac-metadata-fetch) branch deterministically regardless of the host
// OS running this test ───────────────────────────────────────────────────────
// The runtime `process.platform` pin below is also needed: since 721c2fa01 `shell.openExternal`
// calls `shouldOpenInBackground(process.platform, ...)` at call time, so on a Mac the
// `isMac:false` mock alone still spawns a real detached `/usr/bin/open -g steam://...`
// and never writes the `openExternal` frame.
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true
}))

// ── SteamUser mock — controls ensureConnected()/getClient() (mirrors
// library.test.ts's LIB-01 convention); automocked, no factory ──────────────
// The boot builds its session shim through createSteamSessionShim; hand it the suite's one jest-fn double (66.3-16).
// `mock`-prefixed so the hoisted factory may reference it; it is initialised before the first require.
const mockSteamUser = createMockSteamUser()
jest.mock('../../storeManagers/steam/session/sessionShim', () => ({
  createSteamSessionShim: () => mockSteamUser
}))

// ── Anonymous PICS client mock (Phase 54) — refresh() captures platforms on
// the anonymous steam-user client first; automocked so no test opens a real
// CM connection. Resolves null below, so capture falls back to the held
// (mocked) client. ─────────────────────────────────────────────────────────

// ── Imports (after mocks) ────────────────────────────────────────────────────
import { bootFresh, writeInvoke } from './helpers/sidecarHarness'

// D-08: every case boots the sidecar once, in a fresh module registry. Module
// handles the cases configure or inspect are rebound from that registry in
// freshRegistry() (run before each case, ahead of any mock configuration), and
// boot() then boots without a second reset.
let createTestSteamSession: typeof import('backend/testUtils/testSteamSession').createTestSteamSession
let getSteamLibraries: typeof import('backend/utils').getSteamLibraries

function freshRegistry(): void {
  jest.resetModules()
  testRoot = createTestStoreRoot()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  ;({ createTestSteamSession } = require('backend/testUtils/testSteamSession'))
  ;({ getSteamLibraries } = require('backend/utils'))
  /* eslint-enable @typescript-eslint/no-require-imports */
}

// The anonymous CM client is the inert fake (resolves null, no CM connection). The Steam auth trigger is the test
// session's (its `steamsvc_note_*` calls answer `{}`): the boot's own trigger shim sends them over the real transport,
// where nothing answers, and the refreshLibrary dispatch awaits the arm (90-18). Test 1 boots the real one.
const boot = () =>
  bootFresh({
    reuseRegistry: true,
    services: {
      storeRoot: testRoot,
      steamSession: createTestSteamSession()
    }
  })

/** The boot with the production auth-trigger shim, whose `steamsvc_note_*` calls are frames the test answers. */
const bootRealTrigger = () =>
  bootFresh({
    reuseRegistry: true,
    services: {
      storeRoot: testRoot
    }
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

describe('sidecar Steam skeleton flows (read + action, end to end)', () => {
  beforeEach(() => {
    freshRegistry()
    // resetMocks:true (shared root config) wipes automock/factory
    // implementations before every test — re-establish the defaults every
    // test relies on.
    jest.mocked(getSteamLibraries).mockResolvedValue([])
  })

  // Test 1 (read flow): a `refreshLibrary` invoke arms the Steam trigger in Rust, and only then does the Steam Refresh
  // run, as ONE `steamsvc_refresh` call (90-18, D-10, P-02). The sidecar no longer reads the owned set, applies it or
  // pushes games itself: the Refresh, the library apply and the status frames are Rust's.
  //
  // GAP CYCLE 4 (34.5-33): an empty args array means "all", so every OTHER manager in `libraryManagerMap`
  // (gog/legendary/nile/sideload) also has its real `refresh()` invoked here, unmocked. That is safe and fast: each
  // self-gates on `isLoggedIn()`/`existsSync()` checks against this suite's disposable tmp home directory (see the
  // module docstring's `os` mock) and returns near-instantly with no games and no network call.
  it('Test 1 (read flow): refreshLibrary awaits the trigger arm, then the Steam Refresh is one steamsvc_refresh call and the sidecar applies nothing itself', async () => {
    const { input, frames } = bootRealTrigger()
    // A DELIBERATE origin, the shape a real Refresh-button click sends; an empty args array would be an unattended
    // startup call, which Rust defers (golden/trigger).
    writeInvoke(input, 'read-1', 'refreshLibrary', [
      undefined,
      'action-icons-refresh-button'
    ])
    await flush()

    const rustFrame = (channel: string) =>
      frames.find(
        (frame) => frame.kind === 'rustInvoke' && frame.channel === channel
      )
    const answer = (id: unknown, result: unknown) =>
      input.write(`${JSON.stringify({ id, ok: true, result })}\n`)

    // The arm is sent with the renderer's origin and the `null` the wire carries for an absent runner, and the
    // Refresh does not start before Rust has answered it.
    const arm = rustFrame('steamsvc_note_refresh_trigger')
    expect(arm?.args).toEqual([
      { runner: null, origin: 'action-icons-refresh-button' }
    ])
    expect(rustFrame('steamsvc_refresh')).toBeUndefined()
    answer(arm?.id, {})
    await flush()

    const refreshCall = rustFrame('steamsvc_refresh')
    expect(refreshCall).toBeDefined()
    expect(refreshCall?.args).toEqual([
      {
        roots: { steamRoot: expect.any(String), bottleSteamappsRoot: null },
        inFlight: []
      }
    ])
    answer(refreshCall?.id, {
      exec: { stdout: '1 games synced', stderr: '' }
    })
    // 91.2-11: the Epic manager is the Rust router, so its refresh is one Rust call too (empty args), answered with the empty run.
    const epicRefresh = rustFrame('legendary_refresh')
    expect(epicRefresh?.args).toEqual([])
    answer(epicRefresh?.id, { stdout: '', stderr: '' })
    await flush()
    // 92.1-10: the GOG manager is the Rust router too, so its refresh is one Rust call (empty args), answered with the empty run.
    const gogRefresh = rustFrame('gog_refresh')
    expect(gogRefresh?.args).toEqual([])
    answer(gogRefresh?.id, { stdout: '', stderr: '' })
    await flush()
    // 92.3-12: so is the Amazon manager (the thin router over Rust): its refresh is one Rust call, answered with the empty run.
    const nileRefresh = rustFrame('nile_refresh')
    expect(nileRefresh?.args).toEqual([])
    answer(nileRefresh?.id, { stdout: '', stderr: '' })
    await flush()

    // Nothing the TypeScript Refresh did is left: no CM refresh, no owner apply, no game push from the sidecar.
    for (const gone of [
      'steamcm_refresh',
      'steamlib_apply_refresh',
      'steamcm_session_acquire'
    ]) {
      expect(rustFrame(gone)).toBeUndefined()
    }
    expect(
      frames.some(
        (frame) =>
          frame.kind === 'frontendMessage' &&
          frame.channel === 'pushGameToLibrary'
      )
    ).toBe(false)
    expect(frames.find((frame) => frame.id === 'read-1')).toMatchObject({
      id: 'read-1',
      ok: true
    })
  })

  /** Answers each `steamlaunch_play` rustInvoke frame with `reply` (the Rust Play, 90.2-24); returns those frames. */
  function answerSteamPlay(
    input: import('stream').PassThrough,
    frames: Array<Record<string, unknown>>,
    reply: { ok: true; result: unknown } | { ok: false; error: string }
  ): Array<Record<string, unknown>> {
    const calls = frames.filter(
      (frame) =>
        frame.kind === 'rustInvoke' && frame.channel === 'steamlaunch_play'
    )
    for (const call of calls)
      input.write(`${JSON.stringify({ id: call.id, ...reply })}\n`)
    return calls
  }

  /** Answers each `steamlaunch_route` read with `reply` (97.3-02: the router's update gate asks whether the Play takes the
   *  bridge before it runs); returns those frames. */
  function answerSteamRoute(
    input: import('stream').PassThrough,
    frames: Array<Record<string, unknown>>,
    reply: { ok: true; result: boolean } | { ok: false; error: string }
  ): Array<Record<string, unknown>> {
    const calls = frames.filter(
      (frame) =>
        frame.kind === 'rustInvoke' && frame.channel === 'steamlaunch_route'
    )
    for (const call of calls)
      input.write(`${JSON.stringify({ id: call.id, ...reply })}\n`)
    return calls
  }

  // Test 2 (action flow): dispatching a `launch` invoke frame for a numeric-appId steam game is one Rust Play with
  // that appId (90.2-24). Rust builds and opens the steam://rungameid/<id> URL itself (the Rust launch golden set holds
  // it), so the sidecar emits no openExternal frame of its own, and a launched Play answers done.
  it('Test 2 (action flow): launch invoke for a numeric appId is one Rust Play with that appId, answering done', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'launch-1', 'launch', [
      { appName: '999002', runner: 'steam' }
    ])
    await flush()
    // 97.3-02: the route is read first; a Play that does not take the bridge skips the update gate.
    expect(
      answerSteamRoute(input, frames, {
        ok: true,
        result: false
      }).map((frame) => frame.args)
    ).toEqual([[{ appId: '999002', op: 'bridge-launch' }]])
    await flush()
    const calls = answerSteamPlay(input, frames, { ok: true, result: true })
    await flush()

    expect(calls.map((frame) => frame.args)).toEqual([[{ appId: '999002' }]])
    expect(
      frames.find((frame) => frame.kind === 'openExternal')
    ).toBeUndefined()
    expect(frames.find((frame) => frame.id === 'launch-1')).toMatchObject({
      id: 'launch-1',
      ok: true,
      result: { status: 'done' }
    })
  })

  // Test 3 (guard): a non-numeric appId opens nothing (T-03-01, T-90.2-55): Rust's Play refuses it at its u32 parse,
  // and the refusal reaches the renderer as the error status, not a rejected invoke.
  it('Test 3 (guard): launch invoke for a non-numeric appId opens nothing and answers the error status', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'launch-2', 'launch', [
      { appName: '../../etc/passwd', runner: 'steam' }
    ])
    await flush()
    // 97.3-02: Rust's route read refuses the appId too; the pre-step answers 'launch' on any failure, so Play still runs.
    answerSteamRoute(input, frames, {
      ok: false,
      error: 'steamlaunch_route: appId is not a u32'
    })
    await flush()
    answerSteamPlay(input, frames, {
      ok: false,
      error: 'steamlaunch_play: appId is not a u32'
    })
    await flush()

    expect(
      frames.find((frame) => frame.kind === 'openExternal')
    ).toBeUndefined()
    expect(frames.find((frame) => frame.id === 'launch-2')).toMatchObject({
      id: 'launch-2',
      ok: true,
      result: { status: 'error' }
    })
  })

  // Test 4 (snapshot) and the Phase 29 Plan 06 storeSet/storeDelete/storeNew cases drove the
  // sidecar's store read and write handlers. Since 85-16/85-17 the renderer's store channels are
  // native Rust channels and since 85-21 (D-03) the sidecar keeps no fallback handler; the snapshot
  // filter (no refreshToken), the write guards, the cache-store writes and the storeNew refusals are
  // `cargo test --bin gamelib-shell store_native`.

  describe('refreshLibrary runner dispatch (gap cycle 4)', () => {
    afterEach(() => {
      jest.restoreAllMocks()
    })

    it("invoking refreshLibrary with ['gog'] calls the gog manager's refresh() and does NOT call the steam manager's refresh()", async () => {
      // The managers are built by the boot (66.1-23): boot first, then spy on its table.
      const { input, frames, services } = boot()
      const libraryManagerMap = services.managers.library
      const gogSpy = jest
        .spyOn(libraryManagerMap.gog, 'refresh')
        .mockResolvedValue({ stdout: '', stderr: '' })
      const steamSpy = jest
        .spyOn(libraryManagerMap.steam, 'refresh')
        .mockResolvedValue({ stdout: '', stderr: '' })

      writeInvoke(input, 'gog-refresh-1', 'refreshLibrary', ['gog'])
      await flush()

      expect(gogSpy).toHaveBeenCalledTimes(1)
      expect(steamSpy).not.toHaveBeenCalled()

      const response = frames.find((frame) => frame.id === 'gog-refresh-1')
      expect(response).toMatchObject({ id: 'gog-refresh-1', ok: true })
    })

    it("invoking refreshLibrary with ['all'] calls every manager's refresh()", async () => {
      // The managers are built by the boot (66.1-23): boot first, then spy on its table.
      const { input, frames, services } = boot()
      const libraryManagerMap = services.managers.library
      const spies = Object.entries(libraryManagerMap).map(([, manager]) =>
        jest
          .spyOn(manager, 'refresh')
          .mockResolvedValue({ stdout: '', stderr: '' })
      )

      writeInvoke(input, 'all-refresh-1', 'refreshLibrary', ['all'])
      await flush()

      spies.forEach((spy) => expect(spy).toHaveBeenCalledTimes(1))

      const response = frames.find((frame) => frame.id === 'all-refresh-1')
      expect(response).toMatchObject({ id: 'all-refresh-1', ok: true })
    })

    // LIVE REGRESSION (2026-08-01, follow-up to 34.5-33): a live `pnpm tauri:dev`
    // session proved the mount-time "refresh everything" call
    // (`window.api.refreshLibrary(undefined)`, GlobalState.tsx) arrives at this
    // handler as `rawRunner === null`, never `undefined` — Tauri's RPC args cross
    // the wire JSON-encoded, and `JSON.stringify([undefined])` produces `[null]`.
    // Every OTHER test in this describe block invokes with `['gog']`/`['all']`/an
    // unknown-string element, or (Test 1, above this block) an EMPTY args array —
    // none of those exercise a literal `null` element, which is exactly why a
    // 3546-green suite missed this. Dispatching with `[null]` here reproduces the
    // real transport shape byte for byte.
    it("invoking refreshLibrary with [null] (the JSON-transport shape of the frontend's mount-time undefined call) calls every manager's refresh(), the same as ['all']", async () => {
      // The managers are built by the boot (66.1-23): boot first, then spy on its table.
      const { input, frames, services } = boot()
      const libraryManagerMap = services.managers.library
      const spies = Object.entries(libraryManagerMap).map(([, manager]) =>
        jest
          .spyOn(manager, 'refresh')
          .mockResolvedValue({ stdout: '', stderr: '' })
      )

      writeInvoke(input, 'null-refresh-1', 'refreshLibrary', [null])
      await flush()

      spies.forEach((spy) => expect(spy).toHaveBeenCalledTimes(1))

      const response = frames.find((frame) => frame.id === 'null-refresh-1')
      expect(response).toMatchObject({ id: 'null-refresh-1', ok: true })
    })

    it('an unknown runner is rejected value-free at the schema boundary, and calls no manager’s refresh()', async () => {
      // The managers are built by the boot (66.1-23): boot first, then spy on its table.
      const { input, frames, services } = boot()
      const libraryManagerMap = services.managers.library
      const spies = Object.values(libraryManagerMap).map((manager) =>
        jest
          .spyOn(manager, 'refresh')
          .mockResolvedValue({ stdout: '', stderr: '' })
      )

      writeInvoke(input, 'unknown-refresh-1', 'refreshLibrary', [
        'not-a-real-runner'
      ])
      await flush()

      spies.forEach((spy) => expect(spy).not.toHaveBeenCalled())

      const response = frames.find(
        (frame) => frame.id === 'unknown-refresh-1'
      ) as { id: string; ok: boolean; error?: string } | undefined
      expect(response?.ok).toBe(false)
      // Phase 67: the schema rejects it at the boundary, and a rejection is value-free
      // (it never echoes the offending argument).
      expect(response?.error).toEqual(expect.stringContaining('refreshLibrary'))
      expect(response?.error).not.toContain('not-a-real-runner')
    })

    it('in the all-branch, one manager rejecting does not reject the handler and the other managers still ran', async () => {
      // The managers are built by the boot (66.1-23): boot first, then spy on its table.
      const { input, frames, services } = boot()
      const libraryManagerMap = services.managers.library
      const rejectingSpy = jest
        .spyOn(libraryManagerMap.gog, 'refresh')
        .mockRejectedValue(new Error('gog refresh boom'))
      const otherSpies = Object.entries(libraryManagerMap)
        .filter(([runner]) => runner !== 'gog')
        .map(([, manager]) =>
          jest
            .spyOn(manager, 'refresh')
            .mockResolvedValue({ stdout: '', stderr: '' })
        )

      writeInvoke(input, 'all-refresh-partial-fail-1', 'refreshLibrary', [
        'all'
      ])
      await flush()

      expect(rejectingSpy).toHaveBeenCalledTimes(1)
      otherSpies.forEach((spy) => expect(spy).toHaveBeenCalledTimes(1))

      const response = frames.find(
        (frame) => frame.id === 'all-refresh-partial-fail-1'
      )
      expect(response).toMatchObject({
        id: 'all-refresh-partial-fail-1',
        ok: true
      })
    })
  })
})
