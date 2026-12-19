/**
 * End-to-end wiring test for the sidecar's curated shell/files/diagnostics
 * channels (Phase 34.3 Plan 01 — REQ-34.3-01/REQ-34.3-02/REQ-34.3-13).
 *
 * Drives the REAL sidecar RPC server in-process (`appShellFlows.test.ts`'s
 * own real-shim black-box pattern — the shims under test are the actual
 * platform/index.ts and store_backend.ts modules, unmocked) against injected
 * `stream.PassThrough` pairs. The harness below (mock preamble, `startSidecar`/
 * `writeSend`/`writeInvoke`/`flush`) is copied from `appShellFlows.test.ts`
 * rather than invented fresh, since that suite already proves this exact mock
 * stack lets the WHOLE `handlers.ts` module graph (which now also calls this
 * plan's own `registerShellFilesFlows()`) load and run safely.
 *
 * Every registration this plan owns delegates to `backend/utils.ts`,
 * already inside the sidecar's import graph
 * (Phase 34.1) — so the same `jest.mock('os', ...)` homedir redirection,
 * `jest.mock('electron', ...)` shim routing (the production store runs
 * unmocked since quick 261121-pwt), and `jest.mock('../sidecarRpc', ...)` partial mock this suite's
 * analog uses are required here too, for the identical reason.
 *
 * Plan 02 extends this suite with `resetHeroic` coverage (`clearCache` went to Rust with Phase 98.2 plan 98.2-23; its order of work
 * is pinned by `gamelib-app`'s `golden_clear_cache.rs`). `resetHeroic` ACTUALLY DELETES `configPath`/
 * `gamesConfigPath` — those paths come from the boot's own derivation over the
 * `jest.setupContainment.ts` redirect (HOME and the APPDATA/XDG_* variables all point into the
 * per-run disposable root), which is what keeps a suite that deletes files off the real profile.
 * (Until 66.4-20 a `pathShim` mock did this per suite; the shim is deleted.)
 */

import { createTestStoreRoot } from '../../testUtils/testStoreRoot'

// Per case (reset in freshRegistry): the boot is handed this root so the stores a case seeds
// and the boot's own stores share one file-cell table, as the old module-level registry did.
let testRoot = createTestStoreRoot()
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import { tmpdir } from 'os'

// ── os — GAP FIX precedent: redirect homedir() to a disposable per-process
// tmp directory so this suite can never touch a developer's real config
// directory ──────────────────────────────────────────────────────────────
jest.mock('os', () => {
  const actual = jest.requireActual('os')
  const path = jest.requireActual('path')
  return {
    ...actual,
    homedir: () =>
      path.join(
        actual.tmpdir(),
        `gamelib-shellfilesflows-test-home-${process.pid}`
      )
  }
})

// ── electron / electron-store — route Jest's own module resolution at the
// REAL sidecar shims (see module docstring above) ───────────────────────────
// ── sidecarRpc — PARTIAL mock: real startRpcServer/pushFrontendMessage/
// requestOpenExternal, scriptable requestRustInvoke only ────────────────────
jest.mock('../sidecarRpc', () => {
  const actual = jest.requireActual('../sidecarRpc')
  const requestRustInvoke = jest.fn()
  return {
    ...actual,
    requestRustInvoke,
    // The boot builds its transport through createSidecarRpc; hand it the scriptable fn.
    createSidecarRpc: (deps: unknown) => ({
      ...actual.createSidecarRpc(deps),
      requestRustInvoke
    })
  }
})

// ── axios — bootstrap's init() wires the real initOnlineMonitor(), which
// immediately calls the real pingSites(), a live axios.head() against
// github/epic/gog/cloudflare. Mocked so this suite never makes a real
// network call (mirrors appShellFlows.test.ts) ──────────────────────────────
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

// ── backend/constants/environment mock — pins a deterministic branch
// regardless of the host OS running this test (mirrors appShellFlows.test.ts) ─
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true,
  isSteamDeckGameMode: false,
  isFlatpak: false
}))

// ── backend/config mock — avoid a real on-disk config.json write while
// still letting registerAppShellFlows()'s own module-scope syncTrayIcon()
// (scheduled via setImmediate at handlers.ts import time) resolve safely ────
jest.mock('backend/config', () => {
  // The factory the boot's 'config' step would call; its return value is the settings object
  // each test points it at.
  const createGlobalConfig = jest.fn()
  return { createGlobalConfig }
})

// ── backend/storeManagers mock — the boot's injected library managers come from this module; a stub keeps the real runner machinery out ─
jest.mock('backend/storeManagers', () => {
  // `getListOfGames` is a plain function, not a jest.fn: resetMocks would wipe its return value, and
  // the safety guard (82-07) reads every manager's installed list for the known-installs check.
  const libraryManagerMap = {
    legendary: { getListOfGames: () => [] }
  }
  return {
    libraryManagerMap,
    // The boot builds its managers through this factory (66.1-23); it hands back the stub table.
    createStoreManagers: () => ({
      library: libraryManagerMap,
      initAll: async () => [],
      launcher: {}
    })
  }
})

// ── Imports (after mocks) ────────────────────────────────────────────────────
import {
  bootFresh,
  writeSend,
  handlerRegistry,
  listenerRegistry
} from './helpers/sidecarHarness'
import { RUST_APP_RELAUNCH } from 'common/types/sidecarTransport'
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'
import { fakeSafetyRustInvoke } from 'backend/testUtils/fakeSafetyRust'

// The config paths a boot derives for the jest-contained HOME (`jest.setupContainment`).
const { appFolder, configPath, gamesConfigPath } = createContainedHomeAppPaths()

// D-08: every case boots the sidecar once, in a fresh module registry. Module
// handles the cases configure or inspect are rebound from that registry in
// freshRegistry() (run before each case, ahead of any mock configuration), and
// boot() then boots without a second reset.
let mockedGlobalConfigGet: jest.Mock
let mockRequestRustInvoke: jest.Mock

function freshRegistry(): void {
  jest.resetModules()
  testRoot = createTestStoreRoot()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  const { createGlobalConfig } = require('backend/config')
  const { requestRustInvoke } = require('../sidecarRpc')
  /* eslint-enable @typescript-eslint/no-require-imports */
  mockedGlobalConfigGet = createGlobalConfig as jest.Mock
  mockRequestRustInvoke = requestRustInvoke as jest.Mock
}

const boot = () =>
  bootFresh({
    reuseRegistry: true,
    services: { storeRoot: testRoot },
    // The registration reads these from the boot's paths (66.4-16); the per-process tmp home.
    // appFolder is the reset's trust root, so it must be the folder the two paths live in.
    context: { paths: { appFolder, configPath, gamesConfigPath } }
  })

/** Points the mocked createGlobalConfig() at a fresh settings object. */
function mockAppSettings(partial: Record<string, unknown>) {
  const setSetting = jest.fn()
  mockedGlobalConfigGet.mockReturnValue({
    getSettings: () => partial,
    setSetting,
    set: jest.fn(),
    flush: jest.fn()
  })
  return { setSetting }
}

/** Waits a couple of microtask/macrotask turns for async invoke handlers to resolve. */
async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

let warnSpy: jest.SpyInstance

describe('sidecar shell/files/diagnostics flows (Phase 34.3 Plan 01 — REQ-34.3-01/REQ-34.3-02)', () => {
  beforeEach(() => {
    freshRegistry()
    mockAppSettings({})
    mockRequestRustInvoke.mockReset().mockResolvedValue(undefined)
    warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
  })

  afterEach(() => {
    warnSpy.mockRestore()
  })

  // Phase 98 (98-05): the four fixed-page openers (`openLoginPage`, `openKofiPage`, `openWinePrefixFAQ`, `openSidInfoPage`) are native
  // `app-shell` sends of the Rust router; their URLs are pinned in `app_shell_native.rs`.

  // Phase 98 (98-08): `openFolder` and `showItemInFolder` are native `app-shell` sends of the Rust router; the open policy and the
  // reveal-only-if-it-exists rule are `gamelib_app::files` (goldens) and `files_native` (Rust tests).

  // Phase 98 (98-08): `checkDiskSpace` is a native `app-shell` invoke of the Rust router (`files_native::check_disk_space`); its disk
  // parsing, the writability test and the reply are `gamelib_app::files`, pinned to goldens recorded from the TypeScript.

  // Phase 98 (98-08): `pathExists` is a native `app-shell` invoke of the Rust router (`files_native::path_exists`).

  // Phase 98 Plan 05 (D-10): `getShellPath` is deleted.

  it('removeFolder is no longer a registered channel: a send deletes nothing (Phase 72 D-09)', async () => {
    const parentDir = mkdtempSync(
      join(tmpdir(), 'gamelib-shellfilesflows-remove-gone-')
    )
    mkdirSync(join(parentDir, 'victim'))

    const { input } = boot()
    writeSend(input, 'remove-gone', 'removeFolder', [[parentDir, 'victim']])
    await flush()

    expect(existsSync(join(parentDir, 'victim'))).toBe(true)
    rmSync(parentDir, { recursive: true, force: true })
  })

  // ── REQ-34.3-05 the reset channel (Phase 34.3 Plan 02) ─

  describe('REQ-34.3-05 the reset channel', () => {
    describe('resetHeroic (send) — real deletion behind a 1s setTimeout', () => {
      beforeEach(() => {
        jest.useFakeTimers({
          doNotFake: ['nextTick', 'setImmediate', 'queueMicrotask']
        })
      })

      afterEach(() => {
        jest.useRealTimers()
      })

      it('REQ-34.3-05 resetHeroic deletes configPath and gamesConfigPath, then requests a relaunch after 1s', async () => {
        // Containment safety: confirm these test-mocked paths resolve inside
        // the disposable per-process tmp home (the `os`/`pathShim` mocks
        // above) BEFORE creating or deleting anything — resetHeroic actually
        // deletes these paths for real.
        const realTmpDir = tmpdir()
        expect(configPath.startsWith(realTmpDir)).toBe(true)
        expect(gamesConfigPath.startsWith(realTmpDir)).toBe(true)

        // Phase 82 (D-11): the delete goes through the Rust guard; answer it with the fake.
        mockRequestRustInvoke.mockImplementation(
          fakeSafetyRustInvoke({ base: () => Promise.resolve(undefined) })
            .requestRustInvoke
        )

        mkdirSync(dirname(configPath), { recursive: true })
        writeFileSync(configPath, '{}')
        mkdirSync(gamesConfigPath, { recursive: true })
        expect(existsSync(configPath)).toBe(true)
        expect(existsSync(gamesConfigPath)).toBe(true)

        const { input } = boot()
        writeSend(input, 'reset-heroic-1', 'resetHeroic', [])
        await flush()

        // Deletion happens synchronously, before the 1s relaunch/quit timer.
        expect(existsSync(configPath)).toBe(false)
        expect(existsSync(gamesConfigPath)).toBe(false)
        expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
          RUST_APP_RELAUNCH,
          []
        )

        jest.advanceTimersByTime(1000)
        await flush()

        // Note: this deliberately does NOT assert the absence of an
        // app_exit frame — that ordering guard is plan 34.3-05's
        // lifecycleStub.test.ts coverage.
        expect(mockRequestRustInvoke).toHaveBeenCalledWith(
          RUST_APP_RELAUNCH,
          []
        )
      })

      // D-12: an injected rejection of the safety check refuses the reset, deletes nothing,
      // tells the user and never relaunches or quits.
      it('rejects: a failed safety check keeps both targets, reports a reset notice and never relaunches', async () => {
        mockRequestRustInvoke.mockImplementation(
          fakeSafetyRustInvoke({
            rejectCheck: true,
            base: () => Promise.resolve(undefined)
          }).requestRustInvoke
        )
        mkdirSync(dirname(configPath), { recursive: true })
        writeFileSync(configPath, '{}')
        mkdirSync(gamesConfigPath, { recursive: true })

        const { input, frames } = boot()
        writeSend(input, 'reset-heroic-2', 'resetHeroic', [])
        await flush()
        jest.advanceTimersByTime(5000)
        await flush()

        expect(existsSync(configPath)).toBe(true)
        expect(existsSync(gamesConfigPath)).toBe(true)
        expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
          RUST_APP_RELAUNCH,
          []
        )
        const notices = frames.filter(
          (f) =>
            f.kind === 'frontendMessage' && f.channel === 'removalRefusedNotice'
        )
        expect(notices).toHaveLength(1)
        expect(JSON.stringify(notices[0])).toContain('"kind":"reset"')
        expect(JSON.stringify(notices[0])).toContain('"outcome":"refused"')
        expect(JSON.stringify(notices[0])).toContain(
          '"reason":"rust-invoke-failed"'
        )
        // Not a single delete was requested.
        const channels = mockRequestRustInvoke.mock.calls.map((c) => c[0])
        expect(channels).not.toContain('safety_remove_tree')
        // A refused reset is retryable: clicking again gives the same verdict.
        writeSend(input, 'reset-heroic-3', 'resetHeroic', [])
        await flush()
        expect(existsSync(configPath)).toBe(true)
        expect(
          frames.filter(
            (f) =>
              f.kind === 'frontendMessage' &&
              f.channel === 'removalRefusedNotice'
          )
        ).toHaveLength(2)
      })
    })
  })

  // ── Send-vs-handle registration-kind contract (Phase 31 Pitfall 2 /
  // T-34.3-04): the only automated defence against the silent-failure class
  // — derived from a literal table, not from the module under test ──────────

  const CHANNEL_KINDS: Record<string, 'send' | 'invoke'> = {
    resetHeroic: 'send'
  }

  it("REQ-34.3-01/REQ-34.3-02/REQ-34.3-05/REQ-34.3-06 send-vs-handle contract: every one of this module's 1 channel is registered with the kind that matches main.ts", () => {
    boot()

    // Phase 72 D-09: the renderer removeFolder channel is gone.
    expect(listenerRegistry.get('removeFolder')?.length ?? 0).toBe(0)
    expect(handlerRegistry.has('removeFolder')).toBe(false)
    // quick 261115-tk8: the dead Heroic-era link channels are gone.
    for (const removed of [
      'openSupportPage',
      'openWeblate',
      'openDiscordLink',
      'openGithubSponsorsPage',
      'openWikiLink'
    ]) {
      expect(listenerRegistry.get(removed)?.length ?? 0).toBe(0)
      expect(handlerRegistry.has(removed)).toBe(false)
    }
    // Phase 98 (98-05): the four fixed-page openers are native `app-shell` sends of the Rust router.
    for (const moved of [
      'openLoginPage',
      'openKofiPage',
      'openWinePrefixFAQ',
      'openSidInfoPage',
      // Phase 98.2 (98.2-04): a native `gog` send of the Rust router.
      'clearAchievementCache',
      // Phase 98.2 (98.2-23): a native `app-shell` send of the Rust router.
      'clearCache'
    ]) {
      expect(listenerRegistry.get(moved)?.length ?? 0).toBe(0)
      expect(handlerRegistry.has(moved)).toBe(false)
    }
    // Phase 98 (98-08): the files family's reveal and open sends and `pathExists` are native `app-shell` channels of the Rust router.
    for (const moved of [
      'openFolder',
      'showConfigFileInFolder',
      'showItemInFolder',
      'pathExists',
      'checkDiskSpace'
    ]) {
      expect(listenerRegistry.get(moved)?.length ?? 0).toBe(0)
      expect(handlerRegistry.has(moved)).toBe(false)
    }
    // 9 -> 8 at Phase 98 Plan 05: `getShellPath` is deleted; 8 -> 3 at 98-08; 3 -> 2 at 98.2-04: `clearAchievementCache`; 2 -> 1 at
    // 98.2-23: `clearCache`.
    expect(Object.keys(CHANNEL_KINDS)).toHaveLength(1)

    for (const [channel, kind] of Object.entries(CHANNEL_KINDS)) {
      if (kind === 'send') {
        expect(listenerRegistry.get(channel)?.length ?? 0).toBeGreaterThan(0)
        expect(handlerRegistry.has(channel)).toBe(false)
      } else {
        expect(handlerRegistry.has(channel)).toBe(true)
        expect(listenerRegistry.get(channel)?.length ?? 0).toBe(0)
      }
    }
  })
})
