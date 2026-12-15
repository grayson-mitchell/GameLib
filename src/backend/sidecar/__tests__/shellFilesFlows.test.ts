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
 * Every registration this plan owns delegates to `backend/utils.ts` /
 * `backend/utils/filesystem`, both already inside the sidecar's import graph
 * (Phase 34.1) — so the same `jest.mock('os', ...)` homedir redirection,
 * `jest.mock('electron', ...)` shim routing (the production store runs
 * unmocked since quick 261121-pwt), and `jest.mock('../sidecarRpc', ...)` partial mock this suite's
 * analog uses are required here too, for the identical reason.
 *
 * Plan 02 extends this suite with `clearCache`/`clearAchievementCache`/
 * `resetHeroic` coverage. `clearCache`'s dialog reaches REAL i18next
 * translations — `jest.unmock('i18next')` below is load-bearing (see
 * `gameDetailsFlows.test.ts`'s own header for the documented incident this
 * pattern exists to avoid: a `jest.mock('i18next', ...)` block here would
 * make the resolved-title assertion pass whether or not `bootstrap.ts`'s
 * i18next init ever ran). `resetHeroic` ACTUALLY DELETES `configPath`/
 * `gamesConfigPath` — those paths come from the boot's own derivation over the
 * `jest.setupContainment.ts` redirect (HOME and the APPDATA/XDG_* variables all point into the
 * per-run disposable root), which is what keeps a suite that deletes files off the real profile.
 * (Until 66.4-20 a `pathShim` mock did this per suite; the shim is deleted.)
 */

// ── i18next -- DEFEAT Jest's project-wide automatic manual mock. Without
// this line `clearCache`'s dialog title would resolve to the automock's
// `t(key) => key` echo (the literal string 'box.cache-cleared.title'), which
// would make the "resolved English string" assertion below pass whether or
// not bootstrap.ts's real i18next init ever ran. `jest.unmock` restores
// default (real) module resolution — it does not substitute a replacement. ─
jest.unmock('i18next')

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
// regardless of the host OS running this test (mirrors appShellFlows.test.ts);
// isFlatpak: false makes isAccessibleWithinFlatpakSandbox's short-circuit
// return true unconditionally for checkDiskSpace's coverage below ──────────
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

// ── legendary stores mock — avoids a real disk-backed CacheStore
// construction (this repo's own "tests clobbering real store" precedent).
// `installStore`/`libraryStore` added alongside `gameInfoStore` for Plan
// 02's `clearCache` coverage — utils.ts's real `clearCache()` body calls
// `.clear()` on all three; without a mock, the missing two throw
// synchronously (caught by clearCache's own try/catch, but BEFORE
// `pushFrontendMessage('refreshLibrary')` ever runs) ────────────────────────
jest.mock('../../storeManagers/legendary/stores', () => {
  const stores = {
    gameInfoStore: { clear: jest.fn() },
    installStore: { clear: jest.fn() },
    libraryStore: { clear: jest.fn() }
  }
  return { createLegendaryStores: () => stores }
})

// ── backend/storeManagers mock — the boot's injected library managers come from this module, and
// `clearCache`'s `startLegendaryCleanup` fires `legendary cleanup` through the injected legendary
// manager. Without this stub that reaches the REAL legendary runner machinery (`launcher.ts`'s
// `callRunner`, an actual `child_process.spawn()`) ────────────────────────────────────────────
jest.mock('backend/storeManagers', () => {
  // `getListOfGames` is a plain function, not a jest.fn: resetMocks would wipe its return value, and
  // the safety guard (82-07) reads every manager's installed list for the known-installs check.
  const libraryManagerMap = {
    legendary: { runRunnerCommand: jest.fn(), getListOfGames: () => [] }
  }
  return {
    libraryManagerMap,
    // The boot builds its managers through this factory (66.1-23); it hands back the stub table.
    createStoreManagers: () => ({
      library: libraryManagerMap,
      launchHooks: {},
      autoUpdate: () => [],
      initAll: async () => [],
      launcher: {}
    })
  }
})

// ── backend/dialog/dialog mock — narrow override, real module spread
// (mirrors gameDetailsFlows.test.ts's own `notify` boundary choice).
// `showDialogBoxModalAuto` is a bare `jest.fn()` here — this project's jest
// config sets `resetMocks: true` (`src/backend/jest.config.js`), which wipes
// ANY implementation set inside a `jest.mock(...)` factory before EVERY
// test. Baking the real implementation in here would silently no-op after
// the very first test runs. The REAL default implementation is
// (re-)installed in the cache/reset describe block's own `beforeEach` below,
// AFTER jest's automatic reset — the only place it survives. A single test
// can still override it for one call via `mockImplementationOnce` to inject
// a synthetic dialog failure, without touching `backend/ipc.ts`'s own
// `sendFrontendMessage`, which structurally cannot throw (see `dialog.ts`'s
// own two-branch body) ──────────────────────────────────────────────────────
jest.mock('../../dialog/dialog', () => ({
  ...jest.requireActual('../../dialog/dialog'),
  showDialogBoxModalAuto: jest.fn()
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────
import {
  Frame,
  bootFresh,
  writeInvoke,
  writeSend,
  handlerRegistry,
  listenerRegistry
} from './helpers/sidecarHarness'
import {
  RUST_SHELL_OPEN_PATH,
  RUST_SHELL_SHOW_ITEM_IN_FOLDER,
  RUST_APP_RELAUNCH,
  RUST_LEGENDARY_CLEANUP,
  RUST_GOG_ACHIEVEMENTS_CLEAR,
  RUST_GOG_CLEAR_CACHE,
  RUST_LEGENDARY_CLEAR_CACHE,
  RUST_INVOKE_CHANNELS
} from 'common/types/sidecarTransport'
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'
import {
  epicLoginUrl,
  kofiPage,
  wineprefixFAQ,
  sidInfoUrl
} from '../../constants/urls'
import { fakeSafetyRustInvoke } from 'backend/testUtils/fakeSafetyRust'
import { createTestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'

// The config paths a boot derives for the jest-contained HOME (`jest.setupContainment`).
const { appFolder, configPath, gamesConfigPath } = createContainedHomeAppPaths()

// D-08: every case boots the sidecar once, in a fresh module registry. Module
// handles the cases configure or inspect are rebound from that registry in
// freshRegistry() (run before each case, ahead of any mock configuration), and
// boot() then boots without a second reset.
let showDialogBoxModalAuto: typeof import('../../dialog/dialog').showDialogBoxModalAuto
let mockedGlobalConfigGet: jest.Mock
let mockRequestRustInvoke: jest.Mock

function freshRegistry(): void {
  jest.resetModules()
  testRoot = createTestStoreRoot()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  const { createGlobalConfig } = require('backend/config')
  const { requestRustInvoke } = require('../sidecarRpc')
  ;({ showDialogBoxModalAuto } = require('../../dialog/dialog'))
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
// openFolder awaits real fs calls (threadpool), which outlast three setImmediate turns.
async function flushFs(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 150))
}

async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

/**
 * Polls `frames` until a response with the given `id` appears, or `timeoutMs`
 * elapses. `flush()`'s fixed 3-tick wait is sufficient for handlers that only
 * chain Promise microtasks, but `checkDiskSpace`/`getShellPath` reach real
 * async I/O (a dynamic `import()` of `./unix`/`./windows`, and a real
 * `child_process.exec()` respectively) that can outlast 3 `setImmediate`
 * ticks — this uses real `setTimeout` polling regardless of whether the
 * calling test has fake timers active elsewhere in this file.
 */
async function waitForResponse(
  frames: Frame[],
  id: string,
  timeoutMs = 5000
): Promise<Frame | undefined> {
  const start = Date.now()
  for (;;) {
    const found = frames.find((f) => f.id === id)
    if (found || Date.now() - start >= timeoutMs) {
      return found
    }
    await new Promise((resolve) => setTimeout(resolve, 20))
  }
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

  // ── REQ-34.3-01: the 4 constant URL openers going straight to
  // shell.openExternal path (all pushed as an 'openExternal' frame, the
  // same parity path appShellFlows.test.ts's own openers assert against) ────

  const CONSTANT_OPENERS: Array<[channel: string, urlFragment: string]> = [
    ['openLoginPage', 'epiclogin'],
    ['openKofiPage', 'ko-fi.com'],
    ['openWinePrefixFAQ', 'winehq.org'],
    ['openSidInfoPage', 'Epic-Alternative-Login']
  ]

  for (const [channel, fragment] of CONSTANT_OPENERS) {
    it(`REQ-34.3-01 ${channel} (send) reaches shell.openExternal with its constant URL`, async () => {
      const { input, frames } = boot()
      writeSend(input, `${channel}-1`, channel, [])
      await flush()

      const pushed = frames.find((f) => f.kind === 'openExternal') as
        | { args?: unknown[] }
        | undefined
      expect(pushed).toBeDefined()
      expect((pushed?.args as unknown[])?.[0]).toContain(fragment)
    })
  }

  // Sanity: the constant URLs themselves are the ones actually imported (not
  // a copy-pasted literal) — a self-test proving the fragment table above
  // isn't accidentally decoupled from the real constants module.
  it('REQ-34.3-01 sanity: the constant-opener fragment table matches the real constants/urls.ts values', () => {
    const REAL_VALUES: Record<string, string> = {
      openLoginPage: epicLoginUrl,
      openKofiPage: kofiPage,
      openWinePrefixFAQ: wineprefixFAQ,
      openSidInfoPage: sidInfoUrl
    }
    for (const [channel, fragment] of CONSTANT_OPENERS) {
      expect(REAL_VALUES[channel]).toContain(fragment)
    }
  })

  // ── REQ-34.3-01: openFolder — forward args[0] verbatim (`openExternalUrl` is native since
  // Phase 83 plan 06: the Rust router's tests cover its validation) ──

  it('openFolder (send) opens an existing directory via shell.openPath', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'gamelib-open-folder-'))
    const { input } = boot()
    writeSend(input, 'open-folder-1', 'openFolder', [dir])
    await flushFs()
    expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_SHELL_OPEN_PATH, [
      dir
    ])
    rmSync(dir, { recursive: true, force: true })
  })

  it('openFolder (send) reveals an existing file instead of opening it', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'gamelib-open-folder-'))
    const file = join(dir, 'a.txt')
    writeFileSync(file, 'x')
    const { input } = boot()
    writeSend(input, 'open-folder-2', 'openFolder', [file])
    await flushFs()
    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_SHELL_SHOW_ITEM_IN_FOLDER,
      [file]
    )
    expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
      RUST_SHELL_OPEN_PATH,
      expect.anything()
    )
    rmSync(dir, { recursive: true, force: true })
  })

  it('openFolder (send) rejects a relative path with no platform call', async () => {
    const { input, frames } = boot()
    // The boot's own steamcm_configure and boot restore (Phase 79) are not handler calls.
    await flush()
    mockRequestRustInvoke.mockClear()
    writeSend(input, 'open-folder-3', 'openFolder', ['relative/dir'])
    await flushFs()
    expect(mockRequestRustInvoke).not.toHaveBeenCalled()
    expect(frames.find((f) => f.kind === 'openExternal')).toBeUndefined()
  })

  // ── REQ-34.3-01: showConfigFileInFolder — the two-branch body, reaching
  // shell.openPath -> RUST_SHELL_OPEN_PATH (configPath/gamesConfigPath are
  // filesystem paths, not http URLs,
  // branch, not openExternal) ───────────────────────────────────────────────

  it("REQ-34.3-01 showConfigFileInFolder('default') reveals configPath", async () => {
    const { input } = boot()
    writeSend(input, 'config-default-1', 'showConfigFileInFolder', ['default'])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_SHELL_SHOW_ITEM_IN_FOLDER,
      [configPath]
    )
  })

  it('REQ-34.3-01 showConfigFileInFolder(appName) reveals GamesConfig/<appName>.json', async () => {
    const { input } = boot()
    writeSend(input, 'config-app-1', 'showConfigFileInFolder', ['my-test-app'])
    await flush()

    const expectedPath = join(gamesConfigPath, 'my-test-app.json')
    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_SHELL_SHOW_ITEM_IN_FOLDER,
      [expectedPath]
    )
    expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
      RUST_SHELL_OPEN_PATH,
      expect.anything()
    )
  })

  it('showConfigFileInFolder rejects a traversing appName', async () => {
    const { input } = boot()
    // The boot's own steamcm_configure and boot restore (Phase 79) are not handler calls.
    await flush()
    mockRequestRustInvoke.mockClear()
    writeSend(input, 'config-app-2', 'showConfigFileInFolder', ['../evil'])
    await flush()
    expect(mockRequestRustInvoke).not.toHaveBeenCalled()
  })

  // ── REQ-34.3-01: showItemInFolder — SYNCHRONOUS body, guarded by
  // existsSync (utils.ts:478-489); reaches shell.showItemInFolder ->
  // RUST_SHELL_SHOW_ITEM_IN_FOLDER for a path that actually exists ──────────

  it('REQ-34.3-01 showItemInFolder (send) reaches shell.showItemInFolder -> RUST_SHELL_SHOW_ITEM_IN_FOLDER for an existing path', async () => {
    const tempFile = join(
      tmpdir(),
      `gamelib-shellfilesflows-test-item-${process.pid}.txt`
    )
    writeFileSync(tempFile, 'x')

    const { input } = boot()
    writeSend(input, 'show-item-1', 'showItemInFolder', [tempFile])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_SHELL_SHOW_ITEM_IN_FOLDER,
      [tempFile]
    )

    rmSync(tempFile, { force: true })
  })

  // ── REQ-34.3-02: checkDiskSpace ────────────────────────────────────────────

  it('REQ-34.3-02 checkDiskSpace (invoke) resolves real disk info for a valid path', async () => {
    const { input, frames } = bootFresh({
      reuseRegistry: true,
      context: {
        // getDiskInfo probes per platform: `df` on linux/darwin, a PowerShell CIM query on win32.
        // Script the probe the host actually runs; the assertions below are the same on both.
        script:
          process.platform === 'win32'
            ? [
                {
                  cmd: 'powershell',
                  argv: [
                    'Get-CimInstance',
                    '-Class',
                    'Win32_LogicalDisk',
                    '-Property',
                    'Caption,FreeSpace,Size',
                    '|',
                    'Select-Object',
                    'Caption,FreeSpace,Size',
                    '|',
                    'ConvertTo-Json',
                    '-Compress'
                  ],
                  result: {
                    stdout: JSON.stringify({
                      Caption: tmpdir().slice(0, 2),
                      FreeSpace: 10240,
                      Size: 102400
                    })
                  }
                }
              ]
            : [
                {
                  cmd: 'df',
                  argv: ['-P', '-k', tmpdir()],
                  result: {
                    stdout:
                      'Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk1 100 90 10 90% /'
                  }
                }
              ]
      }
    })
    writeInvoke(input, 'disk-1', 'checkDiskSpace', [tmpdir()])
    await waitForResponse(frames, 'disk-1')

    const response = frames.find((f) => f.id === 'disk-1') as
      | {
          ok: boolean
          result?: {
            free: number
            diskSize: number
            validPath: boolean
            validFlatpakPath: boolean
            message: string
          }
        }
      | undefined
    expect(response?.ok).toBe(true)
    expect(typeof response?.result?.free).toBe('number')
    expect(typeof response?.result?.diskSize).toBe('number')
    expect(typeof response?.result?.validPath).toBe('boolean')
    expect(typeof response?.result?.validFlatpakPath).toBe('boolean')
    expect(response?.result?.message).toMatch(/\d.*\/.*\d/)
  })

  it('REQ-34.3-02 checkDiskSpace (invoke) rejects an invalid path, proving Path.parse validation still runs', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'disk-invalid-1', 'checkDiskSpace', [''])
    await flush()

    const response = frames.find((f) => f.id === 'disk-invalid-1') as
      | { ok: boolean; error?: string }
      | undefined
    expect(response?.ok).toBe(false)
    expect(response?.error).toBeDefined()
  })

  // ── REQ-34.3-02: pathExists ────────────────────────────────────────────────

  it('REQ-34.3-02 pathExists (invoke) resolves true for an existing file', async () => {
    const tempFile = join(
      tmpdir(),
      `gamelib-shellfilesflows-test-exists-${process.pid}.txt`
    )
    writeFileSync(tempFile, 'x')

    const { input, frames } = boot()
    writeInvoke(input, 'exists-1', 'pathExists', [tempFile])
    await flush()

    const response = frames.find((f) => f.id === 'exists-1') as
      | { ok: boolean; result?: unknown }
      | undefined
    expect(response?.ok).toBe(true)
    expect(response?.result).toBe(true)

    rmSync(tempFile, { force: true })
  })

  it('REQ-34.3-02 pathExists (invoke) resolves false for a non-existent path', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'exists-2', 'pathExists', [
      join(tmpdir(), `gamelib-shellfilesflows-does-not-exist-${process.pid}`)
    ])
    await flush()

    const response = frames.find((f) => f.id === 'exists-2') as
      | { ok: boolean; result?: unknown }
      | undefined
    expect(response?.ok).toBe(true)
    expect(response?.result).toBe(false)
  })

  // ── REQ-34.3-02: getShellPath ──────────────────────────────────────────────

  it('REQ-34.3-02 getShellPath (invoke) resolves a non-empty string', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'shellpath-1', 'getShellPath', ['hello'])
    await waitForResponse(frames, 'shellpath-1')

    const response = frames.find((f) => f.id === 'shellpath-1') as
      | { ok: boolean; result?: unknown }
      | undefined
    expect(response?.ok).toBe(true)
    expect(typeof response?.result).toBe('string')
    expect((response?.result as string).length).toBeGreaterThan(0)
  })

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

  // ── REQ-34.3-05 / REQ-34.3-06 cache and reset channels (Phase 34.3 Plan 02) ─

  describe('REQ-34.3-05 / REQ-34.3-06 cache and reset channels', () => {
    // (Re-)install the REAL implementation after jest's own `resetMocks: true`
    // (`src/backend/jest.config.js`) wipes whatever the mock factory set at
    // module-load time, before EVERY test — see the mock's own docstring
    // above. Without this, `showDialogBoxModalAuto` silently no-ops
    // (returns `undefined`, never pushes a `showDialog` frame) in every test
    // in this block except the one that sets its own `mockImplementationOnce`.
    beforeEach(() => {
      jest
        .mocked(showDialogBoxModalAuto)
        .mockImplementation(
          jest.requireActual('../../dialog/dialog').showDialogBoxModalAuto
        )
    })

    it('REQ-34.3-05 clearCache(showDialog=false) pushes refreshLibrary but NOT showDialog', async () => {
      const { input, frames } = boot()
      writeSend(input, 'clear-cache-false-1', 'clearCache', [false])
      await flush()

      const refreshFrame = frames.find(
        (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
      )
      expect(refreshFrame).toBeDefined()

      const dialogFrame = frames.find(
        (f) => f.kind === 'frontendMessage' && f.channel === 'showDialog'
      )
      expect(dialogFrame).toBeUndefined()

      // The Epic cache clear and `legendary cleanup` are Rust's (91.2-10): one rustInvoke call each, and the TS legendary runner is
      // not reached.
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(
        RUST_LEGENDARY_CLEAR_CACHE,
        ['all']
      )
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(
        RUST_LEGENDARY_CLEANUP,
        []
      )
      // eslint-disable-next-line @typescript-eslint/no-require-imports
      const { libraryManagerMap } = require('backend/storeManagers') as {
        libraryManagerMap: { legendary: { runRunnerCommand: jest.Mock } }
      }
      expect(
        libraryManagerMap.legendary.runRunnerCommand
      ).not.toHaveBeenCalled()
    })

    it('REQ-34.3-06 clearCache(showDialog=true) pushes BOTH refreshLibrary and showDialog, with a RESOLVED title (not the raw i18next key)', async () => {
      const { input, frames } = boot()
      writeSend(input, 'clear-cache-true-1', 'clearCache', [true])
      await flush()

      const refreshFrame = frames.find(
        (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
      )
      expect(refreshFrame).toBeDefined()

      const dialogFrame = frames.find(
        (f) => f.kind === 'frontendMessage' && f.channel === 'showDialog'
      ) as { args?: unknown[] } | undefined
      expect(dialogFrame).toBeDefined()
      const [title] = dialogFrame?.args as unknown[]
      // The requirement is that the title is a RESOLVED human string, never
      // the raw i18next key. Which resolved string it is depends on whether
      // i18next found `public/locales/en/translation.json` in this run:
      //   - locales loaded    -> 'Cache cleared' (the real translation)
      //   - locales not found -> 'Cache Cleared' (t()'s inline fallback arg)
      // Under jest `app.getAppPath()` resolves to `process.cwd()` (this jest
      // project's root, `src/backend`) rather than the repo root that
      // `public/locales/en/` actually lives under, so which branch wins is
      // environment-dependent (publicdir-getapppath-chunking gotcha family —
      // the packaged-build half of this path is a named deferred-UAT item,
      // not provable here). Asserting either exact casing makes this test
      // flake, so assert the invariant instead.
      //
      // This still doubles as a live check that bootstrap.ts's real
      // i18next.init() ran (not the project-wide automock's literal
      // `t(key) => key` echo): with i18next mocked, `title` would resolve to
      // the raw key `box.cache-cleared.title` and both assertions below fail.
      expect(title).not.toBe('box.cache-cleared.title')
      expect(['Cache cleared', 'Cache Cleared']).toContain(title)
    })

    it('REQ-34.3-06 clearCache never crashes the sidecar when the dialog path throws — logs and completes the send dispatch', async () => {
      jest.mocked(showDialogBoxModalAuto).mockImplementationOnce(() => {
        throw new Error('synthetic dialog failure')
      })

      const { input, frames } = boot()
      writeSend(input, 'clear-cache-throw-1', 'clearCache', [true])
      await flush()

      // The send dispatch completed (no uncaught exception escaped and
      // killed the process — if it had, this test itself would never reach
      // this assertion).
      const refreshFrame = frames.find(
        (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
      )
      expect(refreshFrame).toBeDefined()

      expect(warnSpy).toHaveBeenCalled()
      const warned = warnSpy.mock.calls.some(([first]) =>
        String(first).includes('clearCache')
      )
      expect(warned).toBe(true)
    })

    it('WR-31 clearCache pushes refreshLibrary only after the Rust Epic clear has settled', async () => {
      let release: () => void = () => undefined
      mockRequestRustInvoke.mockImplementation((channel: string) =>
        channel === RUST_LEGENDARY_CLEAR_CACHE
          ? new Promise<void>((resolve) => {
              release = resolve
            })
          : Promise.resolve(undefined)
      )
      const { input, frames } = boot()
      const refreshFrames = () =>
        frames.filter(
          (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
        )

      writeSend(input, 'clear-cache-held-1', 'clearCache', [false])
      await flush()
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(
        RUST_LEGENDARY_CLEAR_CACHE,
        ['all']
      )
      expect(refreshFrames()).toHaveLength(0)

      release()
      await flush()
      expect(refreshFrames()).toHaveLength(1)
    })

    it('WR-31 clearCache pushes refreshLibrary only after the Rust GOG clear has settled (92.1-14)', async () => {
      let release: () => void = () => undefined
      mockRequestRustInvoke.mockImplementation((channel: string) =>
        channel === RUST_GOG_CLEAR_CACHE
          ? new Promise<void>((resolve) => {
              release = resolve
            })
          : Promise.resolve(undefined)
      )
      const { input, frames } = boot()
      const refreshFrames = () =>
        frames.filter(
          (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
        )

      writeSend(input, 'clear-cache-gog-held-1', 'clearCache', [false])
      await flush()
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_GOG_CLEAR_CACHE, [
        { keepInstalled: false }
      ])
      expect(refreshFrames()).toHaveLength(0)

      release()
      await flush()
      expect(refreshFrames()).toHaveLength(1)
    })

    it('WR-31 a rejected Epic clear still pushes refreshLibrary once (the warning is asserted in clearCacheWiki.test.ts)', async () => {
      mockRequestRustInvoke.mockImplementation((channel: string) =>
        channel === RUST_LEGENDARY_CLEAR_CACHE
          ? Promise.reject(new Error('synthetic epic clear failure'))
          : Promise.resolve(undefined)
      )
      const { input, frames } = boot()

      writeSend(input, 'clear-cache-rejected-1', 'clearCache', [false])
      await flush()

      expect(
        frames.filter(
          (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
        )
      ).toHaveLength(1)
    })

    // debug/gog-offline-empties-cache.md: the renderer sends `clearCache(false, true)` on every
    // version change. Offline, the refresh that follows cannot repopulate, so clearing then left
    // the GOG library empty (gog_library.json 10 games -> 66 B). The version-change clear now
    // waits for a connection; the clear a user asks for does not.
    describe('version-change clear waits for a connection (debug/gog-offline-empties-cache.md)', () => {
      const bootWithMonitor = (
        monitor: ReturnType<typeof createTestOnlineMonitor>
      ) =>
        bootFresh({
          reuseRegistry: true,
          services: { storeRoot: testRoot, onlineMonitor: monitor },
          context: { paths: { appFolder, configPath, gamesConfigPath } }
        })

      // The GOG caches are Rust's (92.1-14): a clear is the `gog_clear_cache` call the shell receives.
      const gogClears = () =>
        mockRequestRustInvoke.mock.calls.filter(
          ([channel]) => channel === RUST_GOG_CLEAR_CACHE
        )

      const refreshFrames = (frames: Frame[]) =>
        frames.filter(
          (f) => f.kind === 'frontendMessage' && f.channel === 'refreshLibrary'
        )

      it('offline: sends no GOG clear and pushes no refresh', async () => {
        const monitor = createTestOnlineMonitor({ online: false })
        const { input, frames } = bootWithMonitor(monitor)

        writeSend(input, 'clear-version-offline-1', 'clearCache', [false, true])
        await flush()

        expect(gogClears()).toHaveLength(0)
        expect(refreshFrames(frames)).toHaveLength(0)
      })

      it('offline: clears and refreshes once the connection returns', async () => {
        const monitor = createTestOnlineMonitor({ online: false })
        const { input, frames } = bootWithMonitor(monitor)

        writeSend(input, 'clear-version-offline-2', 'clearCache', [false, true])
        await flush()
        monitor.setOnline(true)
        await flush()

        expect(gogClears()).toEqual([
          [RUST_GOG_CLEAR_CACHE, [{ keepInstalled: false }]]
        ])
        expect(refreshFrames(frames)).toHaveLength(1)
      })

      it('online: clears and refreshes at once, as before', async () => {
        const monitor = createTestOnlineMonitor({ online: true })
        const { input, frames } = bootWithMonitor(monitor)

        writeSend(input, 'clear-version-online-1', 'clearCache', [false, true])
        await flush()

        expect(gogClears()).toEqual([
          [RUST_GOG_CLEAR_CACHE, [{ keepInstalled: false }]]
        ])
        expect(refreshFrames(frames)).toHaveLength(1)
      })

      it('a clear the user asks for still happens offline', async () => {
        const monitor = createTestOnlineMonitor({ online: false })
        const { input, frames } = bootWithMonitor(monitor)

        writeSend(input, 'clear-user-offline-1', 'clearCache', [false])
        await flush()

        expect(gogClears()).toEqual([
          [RUST_GOG_CLEAR_CACHE, [{ keepInstalled: false }]]
        ])
        expect(refreshFrames(frames)).toHaveLength(1)
      })
    })

    it('REQ-34.3-06 clearAchievementCache (send) sends the Rust GOG achievements clear for the appName (92.1-14)', async () => {
      const appName = `gamelib-shellfilesflows-achv-test-${process.pid}`
      mockRequestRustInvoke.mockResolvedValue(null)

      const { input } = boot()
      writeSend(input, 'clear-achv-1', 'clearAchievementCache', [appName])
      await flush()

      expect(mockRequestRustInvoke).toHaveBeenCalledWith(
        RUST_GOG_ACHIEVEMENTS_CLEAR,
        [appName]
      )
    })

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
    openFolder: 'send',
    openLoginPage: 'send',
    openKofiPage: 'send',
    openWinePrefixFAQ: 'send',
    openSidInfoPage: 'send',
    showConfigFileInFolder: 'send',
    showItemInFolder: 'send',
    clearCache: 'send',
    clearAchievementCache: 'send',
    resetHeroic: 'send',
    checkDiskSpace: 'invoke',
    getShellPath: 'invoke',
    pathExists: 'invoke'
  }

  it("REQ-34.3-01/REQ-34.3-02/REQ-34.3-05/REQ-34.3-06 send-vs-handle contract: every one of this module's 13 channels is registered with the kind that matches main.ts", () => {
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
    expect(Object.keys(CHANNEL_KINDS)).toHaveLength(13)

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

  // ── Zero-new-Rust-arms guard — every requestRustInvoke channel this
  // plan's flows use is a member of the existing RUST_INVOKE_CHANNELS set ────

  it("REQ-34.3-01 zero new Rust arms: showConfigFileInFolder's/showItemInFolder's requestRustInvoke channels are members of the existing RUST_INVOKE_CHANNELS set", async () => {
    const { input } = boot()
    const tempFile = join(
      tmpdir(),
      `gamelib-shellfilesflows-test-zeronewarms-${process.pid}.txt`
    )
    writeFileSync(tempFile, 'x')

    writeSend(input, 'zero-arms-config', 'showConfigFileInFolder', ['default'])
    writeSend(input, 'zero-arms-item', 'showItemInFolder', [tempFile])
    await flush()

    expect(mockRequestRustInvoke.mock.calls.length).toBeGreaterThan(0)
    for (const [channel] of mockRequestRustInvoke.mock.calls) {
      expect(
        (RUST_INVOKE_CHANNELS as readonly string[]).includes(channel)
      ).toBe(true)
    }

    rmSync(tempFile, { force: true })
  })
})
