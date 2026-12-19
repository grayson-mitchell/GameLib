/**
 * End-to-end wiring test for the sidecar's curated install-slice channels
 * (Phase 30 Plan 02 — Task 3).
 *
 * Drives the REAL sidecar RPC server in-process (bootstrap.test.ts's
 * real-shim black-box pattern — the shims under test are the actual
 * platform/index.ts and store_backend.ts modules, unmocked) against injected
 * `stream.PassThrough` pairs, mirroring `steamAuthFlows.test.ts`'s own shape.
 *
 * **GAP FIX precedent (2026-07-22, see skeletonFlows.test.ts's own header):**
 * this suite's config directory is NOT the real OS config directory. The
 * `jest.mock('os', ...)` below overrides `homedir()` to a disposable
 * per-process tmp directory so the real platformApi/store_backend CODE runs
 * (preserving this suite's fidelity), while the location it reads/writes can
 * never be the developer's real config directory.
 *
 * `jest.mock('electron', ...)` below points Jest's OWN module resolution at
 * platform/index.ts directly — see skeletonFlows.test.ts's header for why this
 * is necessary. `backend/store_backend` is not mocked (quick 261121-pwt): the
 * production conf-backed store runs.
 *
 * Mocked only at the DEEPEST boundary this plan's own module docstring names:
 *   - `storeManagers/steam/router/steamRouter` (the `SteamRouterGame` class, 90.2-24) — a factory mock
 *     whose `install`/`update`/`getGameInfo` are plain jest.fn()s
 *     exposed on the mocked constructor's own `__mocks` property (avoids the
 *     babel-jest-hoist "mock"-prefix TDZ hazard of referencing outer consts
 *     from inside a `jest.mock()` factory). This is what keeps a real
 *     `install` invoke from ever reaching the real depot-download
 *     orchestrator, PICS, or the filesystem — proving the WIRING, not the
 *     depot mechanics (already covered by
 *     `storeManagers/steam/__tests__/games.test.ts`).
 *   - `backend/utils`'s `getSteamLibraries` (no real on-disk Steam install
 *     to scan in CI) — every OTHER export (notably `sendGameStatusUpdate`,
 *     the D-06 push this suite asserts on) is preserved via
 *     `jest.requireActual` so the real push path runs unmodified.
 *   - `backend/constants/environment` (pins a deterministic branch regardless
 *     of host OS, mirrors skeletonFlows.test.ts/steamAuthFlows.test.ts).
 *   - `backend/config` (`GlobalConfig.get`) — mirrors
 *     `nativeInstallSetting.test.ts`'s own mock strategy: a real
 *     `the global config` call writes a fresh `config.json` to disk via
 *     `graceful-fs`, which needs its parent directory to already exist (real
 *     Electron creates it at app-start via `makeSureFoldersExist`, a
 *     concern this narrow wiring suite has no reason to reproduce). A plain
 *     `{ getSettings: () => settings }` stub avoids that disk dependency
 *     while still exercising the real `isSteamNativeInstallEnabled()` and
 *     `checkGameUpdates()` bodies.
 *
 * Every other module in the registration/transport/store path
 * (`installFlowRegistration.ts`, `handlers.ts`, `sidecarRpc.ts`,
 * `bootstrap.ts`, `platform/index.ts`, `store_backend.ts`,
 * `backend/utils/checkGameUpdates.ts`,
 * `backend/storeManagers` incl. all six library managers,
 * `storeManagers/steam/installLocation.ts`,
 * `storeManagers/steam/nativeInstallSetting.ts`) runs for real, unmodified.
 */

// ── os — GAP FIX precedent: redirect homedir() to a disposable per-process
// tmp directory so this suite can never touch a developer's real config
// directory (GlobalConfig/store_backend both resolve their on-disk path from
// homedir()) ──────────────────────────────────────────────────────────────
jest.mock('os', () => {
  const actual = jest.requireActual('os')
  const path = jest.requireActual('path')
  return {
    ...actual,
    homedir: () =>
      path.join(
        actual.tmpdir(),
        `gamelib-installflows-test-home-${process.pid}`
      )
  }
})

// ── electron / electron-store — route Jest's own module resolution at the
// REAL sidecar shims (see module docstring above) ───────────────────────────
// ── axios — fix/steam-native-install-stability (33-05 live-gate gap): the boot now wires
// the REAL `initOnlineMonitor()` (backend/online_monitor.ts), which -- now that the real
// platformApi's `net.isOnline()` returns `true` (mocked above) -- immediately calls the real
// `pingSites()`, a live `axios.head()` against github/epic/gog/cloudflare. Mocked so this suite
// (which drives the real, unmocked RPC/handler graph, including the real `backend/utils` below)
// never makes a real network call; `.create` is also stubbed for `backend/utils.ts`'s
// module-scope `axiosClient` singleton (real here, per the `jest.requireActual` below).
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

// ── backend/utils — preserve every real export (notably sendGameStatusUpdate,
// the D-06 push this suite asserts on) except getSteamLibraries, which would
// otherwise scan a real on-disk Steam install in CI. getGame stays real:
// getGame(id, runner) just delegates to the already-mocked SteamGame instance
// below (libraryManagerMap[runner].getGame(id)) ─────────────────────────────
//
// Phase 56 plan 30: `jest.requireActual('backend/utils')` loads the real utils
// module, which transitively requires `backend/utils` AGAIN (via
// `utils/helperBinaries` and `storeManagers/gog/presence`, the latter added
// by the gog presence boot wiring) while this factory is still running. Jest
// has not cached the mock yet, so it re-runs the factory and hands those
// importers (notably `steam/installLocation`) a DIFFERENT `jest.fn()` than the
// one this file imports -- Test 1b then arranged `mockResolvedValue` on one
// instance while the handler called the other (returned undefined, `.map` of
// undefined). Pinning the stub to one shared instance per test file makes
// every factory run return the same function.
type SharedUtilsStubs = { getSteamLibraries: jest.Mock }
jest.mock('backend/utils', () => {
  const holder = globalThis as unknown as {
    __installFlowsUtils?: SharedUtilsStubs
  }
  holder.__installFlowsUtils ??= {
    getSteamLibraries: jest.fn()
  }
  return {
    ...jest.requireActual('backend/utils'),
    ...holder.__installFlowsUtils
  }
})

// ── backend/constants/environment mock — pins a deterministic branch
// regardless of the host OS running this test (mirrors skeletonFlows.test.ts /
// steamAuthFlows.test.ts) ────────────────────────────────────────────────────
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true
}))

// ── backend/config mock — mirrors nativeInstallSetting.test.ts's own
// strategy: avoid a real on-disk config.json write while still exercising
// the real isSteamNativeInstallEnabled()/checkGameUpdates() bodies against a
// controllable settings object ───────────────────────────────────────────────
jest.mock('backend/config', () => {
  // The factory the boot's 'config' step would call; its return value is the settings object
  // each test points it at.
  const createGlobalConfig = jest.fn()
  return { createGlobalConfig }
})

// 90.2-22: listSteamLibraryTargets, getSteamInstallAppTargets and getSteamDeleteRoute went native (the Rust
// `steamlaunch` slice), so the eligibility-verdict, InstallApp-setting, bridge-bottle and install-root seams they
// read are no longer mocked here; their cases moved to `steamlaunch_dispatch.rs`'s handler tests.

// ── SteamGame — the deepest boundary this plan's install/updateGame
// channels touch. Mocked so a real `install` invoke never reaches the real
// depot-download orchestrator, PICS, or the filesystem. Mock fns are exposed
// on the mocked constructor's own `__mocks` property rather than referenced
// via outer `const`s, to avoid the babel-jest-hoist "mock"-prefix TDZ hazard. ─
// Plan 34.6-06 (REQ-34.6-04): moveInstall added to the same __mocks factory
// shape — the deepest boundary that channel touches, mirroring
// install/update/getGameInfo exactly.
// 90.2-24: `LibraryManager.getGame` answers the Steam router (`SteamRouterGame`), so the router is the boundary mocked.
jest.mock('../../storeManagers/steam/router/steamRouter', () => {
  const install = jest.fn()
  const update = jest.fn()
  const getGameInfo = jest.fn()
  const moveInstall = jest.fn()
  const ctor = jest.fn().mockImplementation(() => ({
    install,
    update,
    getGameInfo,
    moveInstall
  }))
  ;(ctor as unknown as { __mocks: Record<string, jest.Mock> }).__mocks = {
    install,
    update,
    getGameInfo,
    moveInstall
  }
  return { __esModule: true, SteamRouterGame: ctor }
})

// ── backend/dialog/dialog mock narrow override, real module (mirrors
// shellFilesFlows.test.ts's own boundary choice) — `showDialogBoxModalAuto`
// bare `jest.fn()` here (Plan 34.6-06's error-branch/D-15-adjacent assertion
// needs to observe the call, not exercise the real sendFrontendMessage/
// platformApi fallback chain, which shellFilesFlows.test.ts/wineToolsFlows
// .test.ts already cover).
//
// 260905-mv5 (site 2): `notify` is a bare `jest.fn()` too, so a case can
// observe the OS notification it is handed. ─────────────────────────────────
jest.mock('../../dialog/dialog', () => ({
  ...jest.requireActual('../../dialog/dialog'),
  showDialogBoxModalAuto: jest
    .requireActual('backend/testUtils/propsOnlyMock')
    .propsOnly(jest.fn()),
  notify: jest
    .requireActual('backend/testUtils/propsOnlyMock')
    .propsOnly(jest.fn())
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  bootFresh,
  writeInvoke,
  handlerRegistry,
  listenerRegistry
} from './helpers/sidecarHarness'
import { UNPORTED_CHANNEL_MARKER } from 'common/types/sidecarTransport'
import type { AppSettings } from 'common/types'

// D-08: every case boots the sidecar once, in a fresh module registry. Module
// handles the cases configure or inspect are rebound from that registry in
// freshRegistry() (run before each case, ahead of any mock configuration), and
// boot() then boots without a second reset.
let i18next: typeof import('i18next').default
let getSteamLibraries: typeof import('backend/utils').getSteamLibraries
let createGlobalConfig: typeof import('backend/config').createGlobalConfig
// One boot-owned Steam session cluster per case (D-05, D-66.3-13); the boot is handed it as a prebuilt service.
let steamSession: import('backend/services/types').SteamSessionServices
let SteamGame: typeof import('../../storeManagers/steam/router/steamRouter').SteamRouterGame
let showDialogBoxModalAuto: typeof import('../../dialog/dialog').showDialogBoxModalAuto
let notify: typeof import('../../dialog/dialog').notify
let loggerModule: typeof import('../../logger')
let mockedGlobalConfigGet: jest.Mock
let mockedShowDialogBoxModalAuto: jest.Mock
let mockedNotify: jest.Mock
let steamGameMocks: MockedSteamGame['__mocks']

function freshRegistry(): void {
  jest.resetModules()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  i18next = require('i18next').default ?? require('i18next')
  ;({ getSteamLibraries } = require('backend/utils'))
  ;({ createGlobalConfig } = require('backend/config'))
  steamSession = (
    require('backend/testUtils/testSteamSession') as typeof import('backend/testUtils/testSteamSession')
  ).createTestSteamSession()
  SteamGame =
    require('../../storeManagers/steam/router/steamRouter').SteamRouterGame
  ;({ showDialogBoxModalAuto, notify } = require('../../dialog/dialog'))
  loggerModule = require('../../logger')
  /* eslint-enable @typescript-eslint/no-require-imports */
  mockedGlobalConfigGet = createGlobalConfig as jest.Mock
  mockedShowDialogBoxModalAuto = showDialogBoxModalAuto as jest.Mock
  mockedNotify = notify as jest.Mock
  steamGameMocks = (SteamGame as unknown as MockedSteamGame).__mocks
}

/**
 * The Steam manager's update listing is a Rust detection pass (`steaminstall_detect_updates`), answered with no
 * states. 90.2-22: the library-targets channels went native, so no case here asks `steaminstall_library_targets`;
 * it is still answered (with none) so a stray ask resolves rather than hangs.
 */
const boot = () =>
  bootFresh({
    reuseRegistry: true,
    services: { steamSession },
    rustAnswers: {
      steaminstall_library_targets: () => [],
      steaminstall_detect_updates: () => [],
      // 91.2-11: the Epic manager is the Rust router, so its update listing is one Rust call, answered with none.
      legendary_list_updateable: () => [],
      // 92.1-10: the GOG manager is the Rust router too, so its update listing is one Rust call, answered with none.
      gog_list_updateable: () => [],
      // 92.3-12: the Amazon manager is the thin router over Rust too, so its update listing is one Rust call, answered with none.
      nile_list_updates: () => []
    }
  })

// Plan 34.6-19 (REQ-34.6-05): the fork's own installFlows catalog strings,
// read from the REAL public/locales/en/gamelib.json (four levels up from
// this __tests__ directory to the repo root, mirroring
// gamelibNamespaceLoad.test.ts's own REPO_ROOT computation) rather than
// hardcoded here, so the assertions below cannot drift from the catalog.
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const GAMELIB_CATALOG = JSON.parse(
  readFileSync(
    join(REPO_ROOT, 'public', 'locales', 'en', 'gamelib.json'),
    'utf-8'
  )
) as { installFlows: Record<string, string> }

/** Points the mocked createGlobalConfig() at a fresh settings object (mirrors
 *  nativeInstallSetting.test.ts's own helper). */
function mockSettings(partial: Partial<AppSettings>) {
  mockedGlobalConfigGet.mockReturnValue({
    getSettings: () => partial as AppSettings
  })
}

type MockedSteamGame = {
  __mocks: {
    install: jest.Mock
    update: jest.Mock
    getGameInfo: jest.Mock
    moveInstall: jest.Mock
  }
}

/** Waits a couple of microtask/macrotask turns for async invoke handlers to resolve. */
async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

describe('sidecar install-slice flows (Phase 30 Plan 02)', () => {
  beforeEach(() => {
    freshRegistry()
    // resetMocks:true (shared root config) wipes automock implementations
    // before every test — re-establish the defaults every test relies on.
    jest.mocked(getSteamLibraries).mockResolvedValue([])
    steamGameMocks.install.mockReset().mockResolvedValue({ status: 'done' })
    steamGameMocks.update
      .mockReset()
      .mockResolvedValue({ status: 'error', error: 'not implemented' })
    steamGameMocks.getGameInfo
      .mockReset()
      .mockReturnValue({ title: 'Install Flows Test Game' })
    // Plan 34.6-06 default: moveInstall succeeds.
    steamGameMocks.moveInstall.mockReset().mockResolvedValue({ status: 'done' })
    mockedShowDialogBoxModalAuto.mockReset()
    mockedNotify.mockReset()
    // resetMocks:true wipes the mocked constructor's own mockImplementation
    // too (not just steamGameMocks.*'s), so it must be re-established here —
    // otherwise `new SteamGame(appName)` returns a bare `{}` with none of the
    // steamGameMocks.* methods attached.
    ;(SteamGame as unknown as jest.Mock).mockImplementation(() => ({
      install: steamGameMocks.install,
      update: steamGameMocks.update,
      getGameInfo: steamGameMocks.getGameInfo,
      moveInstall: steamGameMocks.moveInstall
    }))
    // Opt-in setting defaults to false (D-13 safety valve). autoUpdateGames is
    // pinned false here (its factory default is true) so D-12's checkGameUpdates,
    // which only calls autoUpdate() when this is truthy, never queues downloads. defaultInstallPath is set here purely as a realistic
    // suite-wide settings default -- gap plan 34.6-18 (34.6-VERIFICATION.md
    // CR-01) removed it as a containment root for moveInstall; the handler
    // no longer validates any path against it.
    mockSettings({
      enableSteamNativeInstall: false,
      autoUpdateGames: false,
      defaultInstallPath: '/home/deck/Games'
    })
  })

  // 90.2-22: Test 1 / 1b, 90.1-25 and the quick 261030-o77, 261106-s3n and 261105-upw cases moved to the Rust handler
  // tests in `steamlaunch_dispatch.rs` with their channels (the `steamlaunch` slice); the sidecar registers none of
  // them now.
  it.each([
    'listSteamLibraryTargets',
    'getSteamInstallAppTargets',
    'getSteamDeleteRoute'
  ])(
    '90.2-22: %s driven as an invoke is an unported channel, never a handler',
    async (channel) => {
      const { input, frames } = boot()
      writeInvoke(input, 'native-only-1', channel, ['570'])
      await flush()

      const response = frames.find((frame) => frame.id === 'native-only-1') as
        | { ok?: boolean; error?: string }
        | undefined
      expect(response?.ok).toBe(false)
      expect(response?.error ?? '').toContain(UNPORTED_CHANNEL_MARKER)
    }
  )

  // `install` and `updateGame` are native invokes of the Rust `downloads` slice (93-17): their
  // validation and enqueue are tested in `downloads_dispatch.rs`. `uninstall` is native since 98.2-11
  // (`uninstall_native.rs` and the `golden_uninstall` cases of `gamelib-app`), and `importGame` since 98.2-13
  // (`import_native.rs` and the `golden_import` cases).
  it('93-17, 98.2-11, 98.2-13: install, updateGame, uninstall and importGame are not registered on the sidecar', () => {
    boot()
    for (const channel of [
      'install',
      'updateGame',
      'uninstall',
      'importGame'
    ]) {
      expect(handlerRegistry.has(channel)).toBe(false)
      expect(listenerRegistry.has(channel)).toBe(false)
    }
  })

  // Test 5: checkGameUpdates resolves a string[] across all runners (D-12,
  // all runners) — a happy-path wiring assertion only. The per-runner
  // isolation property this comment used to claim is proven by the WR-05
  // test immediately below, not here: nothing in this test's mocked
  // environment throws, so it would pass with or without that guard.
  it('Test 5: checkGameUpdates resolves a string[] without rejecting', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'updates-1', 'checkGameUpdates', [])
    await flush()

    const response = frames.find((frame) => frame.id === 'updates-1') as
      | { ok: boolean; result: unknown }
      | undefined
    expect(response?.ok).toBe(true)
    expect(Array.isArray(response?.result)).toBe(true)
  })

  // WR-05: Test 5 above documents per-runner isolation but cannot prove it —
  // nothing in the mocked environment happens to throw, so it passes either
  // way. This one actually makes one manager reject and asserts the other
  // runners' already-collected results still come back.
  it('WR-05: one runner rejecting must not discard the other runners’ update results', async () => {
    // The managers are built by the boot now (66.1-23): boot first, then spy on its table.
    const { input, frames, services } = boot()
    const libraryManagerMap = services.managers.library
    const runners = Object.keys(
      libraryManagerMap
    ) as (keyof typeof libraryManagerMap)[]
    const failingRunner = runners[0]

    const spies = runners.map((runner) =>
      jest
        .spyOn(libraryManagerMap[runner], 'listUpdateableGames')
        .mockImplementation(async () => {
          if (runner === failingRunner) {
            throw new Error(`${runner} CLI/credentials absent`)
          }
          return [`${runner}-updateable`]
        })
    )

    try {
      writeInvoke(input, 'updates-isolation-1', 'checkGameUpdates', [])
      await flush()

      const response = frames.find(
        (frame) => frame.id === 'updates-isolation-1'
      ) as { ok: boolean; result?: unknown } | undefined

      // The whole call must NOT reject just because one manager did.
      expect(response?.ok).toBe(true)
      expect(response?.result).toEqual(
        runners
          .filter((runner) => runner !== failingRunner)
          .map((runner) => `${runner}-updateable`)
      )
    } finally {
      spies.forEach((spy) => spy.mockRestore())
    }
  })

  // Test 6 (Invariant B guard): a deliberately-unported DownloadDialog channel
  // still rejects carrying UNPORTED_CHANNEL_MARKER, and the RPC loop keeps
  // serving afterward (health still resolves).
  //
  // UPDATED (Phase 32 Plan 01): `getDMQueueInformation` — this test's
  // original example channel — is no longer a sidecar channel at all (it is
  // native since 93-17). `checkDiskSpace`
  // substitutes here as a channel this plan does not touch and that stays
  // genuinely unported (mirrors `settingsFlows.test.ts`'s own canonical
  // Invariant B example), so this test keeps proving the invariant rather
  // than asserting something Phase 32 deliberately made false.
  //
  // UPDATED AGAIN (Phase 34.3 Plan 01): `checkDiskSpace` is ALSO no longer
  // unported — it is now registered for real by `shellFilesFlowRegistration.ts`
  // (REQ-34.3-02, `shellFilesFlows.test.ts` covers its ported behavior).
  // `getLegendaryVersion` substituted here as a channel that plan did not
  // touch and that stayed genuinely unported until Phase 34.5.
  //
  // UPDATED AGAIN (Phase 34.5 Plan 07, REQ-34.5-06): `getLegendaryVersion` is
  // ALSO no longer unported — it is now registered for real by
  // `runnerMiscFlowRegistration.ts` (`runnerMiscFlows.test.ts` covers its
  // ported registration kind). `winetricksInstall` substitutes here as a
  // channel D-03 permanently DEFERS to Phase 34.6, so this test will not
  // need a further substitution once plan 34.5-12 lands.
  it('Test 6 (Invariant B guard): winetricksInstall (deliberately unported, deferred to Phase 34.6) still rejects non-fatally, and the RPC loop keeps serving', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'disk-space-1', 'winetricksInstall', [])
    await flush()

    const diskSpaceResponse = frames.find(
      (frame) => frame.id === 'disk-space-1'
    ) as { ok: boolean; error?: string } | undefined
    expect(diskSpaceResponse?.ok).toBe(false)
    expect(diskSpaceResponse?.error).toContain(UNPORTED_CHANNEL_MARKER)

    writeInvoke(input, 'health-after-queue', 'health', [])
    await flush()
    const healthResponse = frames.find(
      (frame) => frame.id === 'health-after-queue'
    )
    expect(healthResponse).toMatchObject({
      id: 'health-after-queue',
      ok: true,
      result: 'ok'
    })
  })

  // ── Plan 34.6-06 (REQ-34.6-04/REQ-34.6-13, D-02) ──────────────────────────
  // moveInstall ported byte-equivalently from main.ts:1112-1158.
  // HARDENED by plan 34.6-11 (REQ-34.6-05, T-34.5-C6-49-03): it validated
  // its renderer-supplied `path` via `rendererPathGuard.assertContainedPath`
  // against GlobalConfig's own `defaultInstallPath`. Gap plan 34.6-18
  // (`34.6-VERIFICATION.md` CR-01) REMOVED that containment root -- it was
  // circular (renderer-writable via `setSetting`) and rejected the
  // cross-drive move the feature exists to perform --
  // and replaced it with `rendererPathGuard.assertPlausibleAbsolutePath`, a
  // shape/plausibility-only check with no root. The two pass-through tests
  // below were RETARGETED (plan 34.6-11) from a `..`-bearing tricky path to a
  // legitimate, apostrophe-and-space-bearing path (originally chosen to sit
  // inside the now-removed `defaultInstallPath` root; now just a realistic
  // fixture path) -- retargeting (not deleting) them is the visible record
  // of that.

  it('T-34.6 registration-kind: moveInstall is invoke-kind (handlerRegistry), never listener-kind (listenerRegistry)', () => {
    boot()
    expect(handlerRegistry.has('moveInstall')).toBe(true)
    expect(listenerRegistry.has('moveInstall')).toBe(false)
  })

  // RETARGETED (plan 34.6-11, REQ-34.6-05): was "D-02: moveInstall forwards a
  // '..'-containing, space-containing path... unchanged" -- that input would
  // have correctly failed `assertPlausibleAbsolutePath`'s `..`-segment check
  // (proven by the REJECT test below) had it kept the `..`, so it can no
  // longer prove pass-through. This is now the ALLOW-direction proof: a
  // legitimate, plausible absolute path containing an apostrophe and a
  // space must still arrive at SteamGame.moveInstall() by STRICT EQUALITY,
  // unchanged -- the shape guard is a gate, not a rewrite.
  it('moveInstall forwards a legitimate apostrophe-and-space-containing absolute path to SteamGame.moveInstall() unchanged', async () => {
    const { input, frames } = boot()
    const legitimatePath = "/home/deck/Games/Sid Meier's Civilization V/save"
    writeInvoke(input, 'move-passthrough-1', 'moveInstall', [
      { appName: '999001', path: legitimatePath, runner: 'steam' }
    ])
    await flush()

    expect(steamGameMocks.moveInstall).toHaveBeenCalledTimes(1)
    // Identity/strict-equality, not just deep-equality -- proves the handler
    // forwards the SAME value rather than normalising/reshaping it first
    // (assertPlausibleAbsolutePath is used purely as a gate and returns
    // void; the handler forwards the ORIGINAL renderer-supplied string,
    // never a resolved/rewritten substitute).
    expect(steamGameMocks.moveInstall.mock.calls[0][0]).toBe(legitimatePath)

    const response = frames.find((f) => f.id === 'move-passthrough-1')
    expect(response).toMatchObject({ id: 'move-passthrough-1', ok: true })
  })

  // NEW (gap plan 34.6-18, REQ-34.6-05, 34.6-VERIFICATION.md CR-01): the
  // PRIMARY real-world use case -- a cross-drive move to a destination
  // OUTSIDE the mocked defaultInstallPath ('/home/deck/Games'). Before this
  // plan's source change, this specimen was rejected by
  // assertContainedPath's containment against defaultInstallPath -- RED-proven
  // in evidence/34.6-18-RED-crossroot.txt.
  it('moveInstall forwards an absolute destination OUTSIDE the configured defaultInstallPath to SteamGame.moveInstall() unchanged (cross-drive move, CR-01)', async () => {
    const { input, frames } = boot()
    const crossRootPath = '/Volumes/External SSD/GameLib Games/Civ V'
    writeInvoke(input, 'move-crossroot-1', 'moveInstall', [
      { appName: '999001', path: crossRootPath, runner: 'steam' }
    ])
    await flush()

    expect(steamGameMocks.moveInstall).toHaveBeenCalledTimes(1)
    expect(steamGameMocks.moveInstall.mock.calls[0][0]).toBe(crossRootPath)

    const response = frames.find((f) => f.id === 'move-crossroot-1')
    expect(response).toMatchObject({ id: 'move-crossroot-1', ok: true })
  })

  // NEW (gap plan 34.6-18, T-34.6-47): a channel-level REJECT for an
  // absolute path that DOES carry a `..` segment -- proves the new shape
  // guard still rejects traversal even though containment against
  // defaultInstallPath is gone.
  it('moveInstall rejects an absolute path containing a ".." segment, and SteamGame.moveInstall is never reached', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'move-reject-traversal-1', 'moveInstall', [
      {
        appName: '999001',
        path: '/Volumes/Ext/../../etc/passwd',
        runner: 'steam'
      }
    ])
    await flush()

    expect(steamGameMocks.moveInstall).not.toHaveBeenCalled()

    const response = frames.find((f) => f.id === 'move-reject-traversal-1') as
      | { ok: boolean; error?: string }
      | undefined
    expect(response?.ok).toBe(false)
  })

  // NEW (plan 34.6-11, REQ-34.6-05, T-34.5-C6-49-03; retained by gap plan
  // 34.6-18): the REJECT direction -- a RELATIVE path must never reach
  // SteamGame at all. Originally this specimen was rejected by
  // `assertContainedPath`'s containment check; it is now rejected earlier,
  // by `assertPlausibleAbsolutePath`'s "not absolute" check (it would also
  // fail the `..`-segment check if it ever got that far). RED-proven
  // originally by temporarily commenting out the containment call
  // (restore via `cp`, never `git checkout --`); the shape guard's own
  // REJECT coverage is RED-proven separately in
  // evidence/34.6-18-RED-crossroot.txt's sibling ACCEPT-direction proof.
  it('moveInstall rejects a relative (non-absolute) path, and SteamGame.moveInstall is never reached (T-34.5-C6-49-03)', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'move-reject-1', 'moveInstall', [
      { appName: '999001', path: '../../etc/passwd', runner: 'steam' }
    ])
    await flush()

    expect(steamGameMocks.moveInstall).not.toHaveBeenCalled()

    const response = frames.find((f) => f.id === 'move-reject-1') as
      | { ok: boolean; error?: string }
      | undefined
    expect(response?.ok).toBe(false)
  })

  // NEW (plan 34.6-11, T-34.6-31): a rejected moveInstall must still emit the
  // terminal "done" status so the renderer never wedges in "moving" -- and,
  // since `assertPlausibleAbsolutePath` runs BEFORE the "moving" push,
  // "moving" itself must never be emitted for a rejected request.
  it('a rejected moveInstall still emits the terminal gameStatusUpdate "done" (never wedges in "moving")', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'move-reject-status-1', 'moveInstall', [
      { appName: '999001', path: '../../etc/passwd', runner: 'steam' }
    ])
    await flush()

    const statuses = frames
      .filter(
        (f) => f.kind === 'frontendMessage' && f.channel === 'gameStatusUpdate'
      )
      .map((f) => ((f.args as unknown[])?.[0] as { status?: string })?.status)
    expect(statuses).toEqual(['done'])
  })

  // NEW (plan 34.6-11): the rejected path itself must never appear in a log
  // message (this is a public fork whose users paste logs) -- proves the
  // redacted logError call, not merely that SOME error was logged.
  it('a rejected moveInstall never logs the rejected path itself', async () => {
    const logErrorSpy = jest.spyOn(loggerModule, 'logError')
    const escapingPath = '../../etc/shadow'

    const { input } = boot()
    writeInvoke(input, 'move-reject-nolog-1', 'moveInstall', [
      { appName: '999001', path: escapingPath, runner: 'steam' }
    ])
    await flush()

    const loggedSomethingContainingPath = logErrorSpy.mock.calls.some((call) =>
      call.some((arg) => typeof arg === 'string' && arg.includes(escapingPath))
    )
    expect(loggedSomethingContainingPath).toBe(false)
    logErrorSpy.mockRestore()
  })

  it('moveInstall emits gameStatusUpdate "moving" before the move and "done" after, on the success branch', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'move-status-1', 'moveInstall', [
      { appName: '999001', path: '/home/deck/Games/dest', runner: 'steam' }
    ])
    await flush()

    const statuses = frames
      .filter(
        (f) => f.kind === 'frontendMessage' && f.channel === 'gameStatusUpdate'
      )
      .map((f) => ((f.args as unknown[])?.[0] as { status?: string })?.status)
    expect(statuses).toEqual(['moving', 'done'])
  })

  it('moveInstall calls showDialogBoxModalAuto on the error branch, and STILL emits the trailing "done" status', async () => {
    steamGameMocks.moveInstall.mockResolvedValue({
      status: 'error',
      error: 'disk full'
    })

    const { input, frames } = boot()
    writeInvoke(input, 'move-error-1', 'moveInstall', [
      { appName: '999001', path: '/home/deck/Games/dest', runner: 'steam' }
    ])
    await flush()

    expect(mockedShowDialogBoxModalAuto).toHaveBeenCalledTimes(1)

    const statuses = frames
      .filter(
        (f) => f.kind === 'frontendMessage' && f.channel === 'gameStatusUpdate'
      )
      .map((f) => ((f.args as unknown[])?.[0] as { status?: string })?.status)
    expect(statuses).toEqual(['moving', 'done'])
  })

  // NEW (Plan 34.6-19, REQ-34.6-05, gap on 34.6-VERIFICATION.md): the
  // rejection was previously silent to the user -- a terminal "done" status
  // with no path-specific message, so the UI just does nothing. This test
  // proves a user-visible, localisable dialog now fires, and that it does
  // not regress T-34.6-32 (rejected path absent from the message) or
  // T-34.6-31 (terminal status still exactly ['done']).
  it('a rejected moveInstall shows a localisable dialog naming the rejection, without leaking the rejected path (Plan 34.6-19 DIALOG-MOVE-01)', async () => {
    const escapingPath = '../../etc/passwd'
    // This suite's project-wide i18next manual mock (`src/backend/__mocks__/i18next.ts`,
    // `t: (key) => key`) echoes the KEY back and ignores the inline default -- so the
    // resolved `title`/`message` values BELOW are the raw namespaced keys, not the catalog
    // text. Spying on `t` additionally captures the inline-default ARGUMENT passed at each
    // call site, which is where the catalog<->default agreement (T-34.6-52) is actually
    // provable under this mock. Real namespace RESOLUTION against the live catalog is
    // proven separately by gamelibNamespaceLoad.test.ts's default-free assertion against a
    // real, unmocked i18next instance -- this test proves the WIRING (right keys, right
    // defaults, right call shape), not resolution.
    const tSpy = jest.spyOn(i18next, 't')
    const { input, frames } = boot()
    writeInvoke(input, 'move-reject-dialog-1', 'moveInstall', [
      { appName: '999001', path: escapingPath, runner: 'steam' }
    ])
    await flush()

    expect(mockedShowDialogBoxModalAuto).toHaveBeenCalledTimes(1)
    const call = mockedShowDialogBoxModalAuto.mock.calls[0][0] as {
      type: string
      title: string
      message: string
    }
    expect(call.type).toBe('ERROR')
    expect(call.title).toBe('gamelib:installFlows.pathRejectedTitle')
    expect(call.message).toBe('gamelib:installFlows.pathRejectedBodyMove')
    expect(call.title).not.toContain(escapingPath)
    expect(call.message).not.toContain(escapingPath)

    const titleCall = tSpy.mock.calls.find(
      (c) => c[0] === 'gamelib:installFlows.pathRejectedTitle'
    )
    const messageCall = tSpy.mock.calls.find(
      (c) => c[0] === 'gamelib:installFlows.pathRejectedBodyMove'
    )
    expect(titleCall?.[1]).toBe(GAMELIB_CATALOG.installFlows.pathRejectedTitle)
    expect(messageCall?.[1]).toBe(
      GAMELIB_CATALOG.installFlows.pathRejectedBodyMove
    )

    // T-34.6-31: the added dialog must not perturb the terminal-status
    // contract -- still exactly ['done'], never wedged in 'moving'.
    const statuses = frames
      .filter(
        (f) => f.kind === 'frontendMessage' && f.channel === 'gameStatusUpdate'
      )
      .map((f) => ((f.args as unknown[])?.[0] as { status?: string })?.status)
    expect(statuses).toEqual(['done'])

    // Restore -- this suite's `resetMocks: true` resets a spy's
    // IMPLEMENTATION (not just its call history) between tests, which would
    // otherwise leave `i18next.t` returning `undefined` for every later
    // test in this file (mirrors the `logErrorSpy.mockRestore()` pattern
    // already used above in this file).
    tSpy.mockRestore()
  })

  // T-34.6-52: catalog value and t() inline default must agree, in both
  // directions -- a matching default is exactly what makes a future rename
  // a silent no-op when the key already exists, so this check must run
  // against the live source, not an assumption.
  it('the rejection-dialog catalog values agree verbatim with their inline t() defaults in installFlowRegistration.ts (Plan 34.6-19, T-34.6-52)', () => {
    const source = readFileSync(
      join(__dirname, '..', 'installFlowRegistration.ts'),
      'utf-8'
    )
    expect(source).toContain(GAMELIB_CATALOG.installFlows.pathRejectedTitle)
    expect(source).toContain(GAMELIB_CATALOG.installFlows.pathRejectedBodyMove)
  })
})
