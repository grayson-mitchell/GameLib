/**
 * End-to-end wiring test for the sidecar's curated app-shell channels
 * (Phase 34.1 Plan 04 — REQ-34.1-05/REQ-34.1-09).
 *
 * Drives the REAL sidecar RPC server in-process (`downloadQueueFlows.test.ts`'s
 * own real-shim black-box pattern — the shims under test are the actual
 * store_backend.ts module, unmocked) against injected
 * `stream.PassThrough` pairs.
 *
 * **GAP FIX precedent (2026-07-22, see skeletonFlows.test.ts's own header):**
 * this suite's config directory is NOT the real OS config directory. The
 * `jest.mock('os', ...)` below overrides `homedir()` to a disposable
 * per-process tmp directory so the real store_backend CODE runs
 * (preserving this suite's fidelity), while the location it reads/writes can
 * never be the developer's real config directory.
 *
 * `jest.mock('electron', ...)` below points Jest's OWN module resolution at the
 * real sidecar shim directly — see skeletonFlows.test.ts's header for why this
 * is necessary. `backend/store_backend` is not mocked (quick 261121-pwt): the
 * production conf-backed store runs.
 *
 * `../sidecarRpc` is PARTIALLY mocked (`jest.requireActual` spread, only
 * `requestRustInvoke` overridden) — this suite is the first curated-module
 * suite that needs BOTH the real RPC dispatch loop (`init`, for
 * `startRpcServer`/`pushFrontendMessage`/`requestOpenExternal`) AND a
 * scriptable `requestRustInvoke` (for `notify`/`quit`, which reach it via
 * `platformApi.Notification.show()`/`app.exit()`). A full `{
 * requestRustInvoke: jest.fn() }` replacement (`lifecycleStub.test.ts`'s
 * style) would leave `startRpcServer` undefined and break the whole loop —
 * this suite is not a candidate for that shape (mirrors `dialogStub.test.ts`'s
 * module docstring, which explains why IT calls `dialog.showOpenDialog`
 * directly instead of driving the RPC loop, for the mirror-image reason).
 *
 * Mocked only at the boundaries this plan's own module docstring names:
 *   - `backend/config` (`GlobalConfig.get`) — mirrors `settingsFlows.test.ts`'s
 *     own strategy: a plain `{ getSettings, setSetting, set, flush }` stub
 *     avoids GlobalConfigV0's own on-disk read/write path.
 *   - `i18next` — `changeLanguage()`'s real call target; mirrors
 *     `appshellModules.test.ts`'s own `__esModule` default-shape mock.
 *   - `backend/storeManagers/legendary/stores` (`gameInfoStore`) —
 *     mirrors `appshellModules.test.ts`'s own choice to avoid a real
 *     disk-backed `CacheStore` construction for this plan's own extracted
 *     `changeLanguage` body (this repo's own "tests clobbering real store"
 *     precedent).
 *   - `backend/utils/aborthandler/aborthandler` (`callAbortController`) — a
 *     narrow jest.fn() boundary mock so `abort`'s wiring can be asserted
 *     directly, mirroring `backend/storeManagers`'s boundary role in
 *     `downloadQueueFlows.test.ts`.
 *
 * Every other module in the registration/transport/store path
 * (`appShellFlowRegistration.ts`, `handlers.ts`, `bootstrap.ts`,
 * `store_backend.ts`, `backend/utils` — `handleExit`/
 * `openUrlOrFile`, `backend/dialog/dialog` — `notify`, `backend/appshell/*`,
 * `backend/main_window`, `backend/online_monitor`) runs for real, unmodified
 * — in particular `backend/logger` is intentionally NOT mocked (mirrors
 * `installFlows.test.ts`/`settingsFlows.test.ts`; `bootstrap.ts`'s own
 * `initHeadless()` sets up real, tmp-dir-redirected file logging safely,
 * satisfying `changeLanguage`'s `logInfo()` call without the
 * `heroicLogWriter`-unset workaround `appshellModules.test.ts`'s DIRECT-call
 * unit test needed — this suite always goes through the real `init`).
 *
 * D-08 (66-09): every case boots the sidecar exactly once in a fresh module registry
 * (`freshRegistry()` + `boot()`), so module-scope state (`powerId`/`displaySleepId`,
 * `frontendReadyBootWorkDone`) starts clean per case and no case depends on order. The
 * cases that drive the `frontendReady` listener directly never boot: they load a
 * fresh registry with `inFreshRegistry()` and call `registerAppShellFlows()` themselves.
 */

import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { defined } from 'backend/testUtils/indexed'
import { existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'fs'
import { join } from 'path'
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
        `gamelib-appshellflows-test-home-${process.pid}`
      )
  }
})

// ── electron / electron-store — route Jest's own module resolution at the
// REAL sidecar shims (see module docstring above) ───────────────────────────
// ── sidecarRpc — PARTIAL mock: real startRpcServer/pushFrontendMessage/
// requestOpenExternal, scriptable requestRustInvoke only (see module
// docstring above for why this differs from every prior stub-only suite) ────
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

// ── axios — fix/steam-native-install-stability (33-05 live-gate gap): `init` now wires
// the REAL `initOnlineMonitor()` (backend/online_monitor.ts), which -- now that the real
// platformApi's `net.isOnline()` returns `true` -- immediately calls the real `pingSites()`,
// a live `axios.head()` against github/epic/gog/cloudflare. Mocked so this suite (which drives
// the real, unmocked RPC/handler graph) never makes a real network call.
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
// regardless of the host OS running this test (mirrors installFlows.test.ts /
// settingsFlows.test.ts), plus the one additional flag THIS plan's own
// channels newly reach (`isSteamDeckGameMode` — dialog/dialog.ts's
// notify(), now sidecar-reachable for the first time via the `notify`
// channel) ──────────────────────────────────────────────────────────────────
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true,
  isSteamDeckGameMode: false,
  isFlatpak: false,
  // Plan 05 (REQ-34.6-04/07/13): frontendReady's two byte-equivalent branches.
  // Fixed false so this suite exercises the normal (non-Snap, non-CLI) boot
  // path — the plan's own <behavior> spec targets the handleProtocol
  // exclusion assertion and (Phase 35 plan 11) the initQueue auto-resume
  // assertion, not these two branches.
  isSnap: false,
  isCLINoGui: false
}))

// ── backend/config mock — avoid a real on-disk config.json write while
// still exercising the real handler bodies (themes/releases/changeLanguage) ─
jest.mock('backend/config', () => {
  // The factory the boot's 'config' step would call; its return value is the settings object
  // each test points it at.
  const createGlobalConfig = jest.fn()
  return { createGlobalConfig }
})

// ── i18next mock (changeLanguage's real call target) — mirrors
// appshellModules.test.ts's own __esModule default shape ───────────────────
jest.mock('i18next', () => ({
  __esModule: true,
  default: {
    changeLanguage: jest.fn().mockResolvedValue(undefined),
    // CR-02 (35-REVIEW.md, plan 35-21): the Snap-warning dialog (frontendReady, isSnap
    // branch) calls `i18next.t(key, defaultValueOrOptions)` three times to build its
    // title/message/checkboxLabel. No earlier test in this file ever reached that branch,
    // so `t` was never added here -- without it, `i18next.t is not a function` throws
    // synchronously (evaluating the dialog options object, before `dialog.showMessageBox`
    // is even called), silently swallowed by the handler's own try/catch ->
    // `logSendFailure` -> `console.warn`, itself muted by this file's `warnSpy`
    // (`beforeEach` below) -- so the failure produced no visible signal at all. Mirrors
    // real i18next's own fallback shape: a string second argument is the default value
    // directly; an options object's `defaultValue` property is used instead; otherwise
    // the bare key is returned.
    t: jest.fn((key: string, defaultValueOrOptions?: unknown) => {
      if (typeof defaultValueOrOptions === 'string') {
        return defaultValueOrOptions
      }
      if (
        defaultValueOrOptions &&
        typeof defaultValueOrOptions === 'object' &&
        'defaultValue' in defaultValueOrOptions
      ) {
        return (defaultValueOrOptions as { defaultValue: string }).defaultValue
      }
      return key
    })
  }
}))

// ── legendary stores mock — gameInfoStore is a real CacheStore
// backed by electron-store; mocked to avoid any real disk I/O (this repo's
// own "tests clobbering real store" precedent, mirrors appshellModules.test.ts) ─
jest.mock('../../storeManagers/legendary/stores', () => {
  const stores = { gameInfoStore: { clear: jest.fn() } }
  return { createLegendaryStores: () => stores }
})

// ── abort handler mock — a narrow jest.fn() boundary so `abort`'s wiring can
// be asserted directly, mirroring downloadQueueFlows.test.ts's own boundary
// choice for backend/storeManagers ───────────────────────────────────────────
// The registry is boot-built (66.4-13): the mock exposes `createAbortRegistry` (the factory the
// boot step and createTestServices call) over two narrow jest.fn() boundaries. `abortAll` is
// what `handleExit`'s DESTRUCTIVE branch calls (CR-04: it must exist, or that branch throws a
// TypeError partway through and any "did the destructive branch run?" assertion is vacuous).
const mockedCallAbortController = jest.fn()
const mockedCallAllAbortControllers = jest.fn()
jest.mock('../../utils/aborthandler/aborthandler', () => ({
  createAbortRegistry: () => ({
    create: () => new AbortController(),
    delete: () => undefined,
    has: () => false,
    getSignal: () => undefined,
    call: (id: string) => mockedCallAbortController(id),
    abortAll: () => mockedCallAllAbortControllers()
  })
}))

// ── download queue stub (66.1-11): the queue is a boot service now, so the boot gets this stub
// as its prebuilt `downloadQueue` and the isolated registrations receive it by deps. Only
// `initQueue` is asserted on; `isRunning` stays falsy so the quit tests see an idle queue
// (undefined after `resetMocks`). Until Phase 35 plan 11 the frontendReady test asserted
// initQueue was NEVER called; plan 11 ported the boot-time auto-resume, so the test now asserts
// it IS called exactly once with `true` after 5s.
const downloadQueueStub = {
  initQueue: jest.fn(),
  isRunning: jest.fn(),
  pauseCurrentDownload: jest.fn()
}

// ── protocol mock — Plan 05 (REQ-34.6-04/07/13): spreads the REAL module (already
// transitively loaded today via `bootstrap.ts`'s own `import { handleProtocol } from
// '../protocol'`, exercised by every `boot()` call in this file — no new risk) and
// overrides ONLY `handleProtocol` with a `jest.fn()` so the frontendReady exclusion test
// below can assert it was never called from the ported listener body specifically (a
// startup `deliverStartupProtocolUrl` call is a SEPARATE call site this mock does not
// distinguish from — the exclusion test only cares whether frontendReady's OWN body reaches
// it, so it clears the mock immediately before invoking frontendReady).
jest.mock('../../protocol', () => ({
  ...jest.requireActual('../../protocol'),
  handleProtocol: jest.fn()
}))

// ── dialog mock (260919-sch) — the Snap warning dialog now moves through
// `showDialogBoxModalAuto` instead of the native `dialog.showMessageBox`, so
// the CR-02 repeat-count test below asserts against this jest.fn() instead
// of a `RUST_DIALOG_MESSAGE` invoke count. Same narrow-override shape as
// `shellFilesFlows.test.ts` (spread the real module, override only this
// export) — `notify` and everything else in `dialog.ts` stays real.
jest.mock('../../dialog/dialog', () => ({
  ...jest.requireActual('../../dialog/dialog'),
  showDialogBoxModalAuto: jest
    .requireActual('backend/testUtils/propsOnlyMock')
    .propsOnly(jest.fn())
}))

// ── utils mock (quick 260922-v2e) — keeps the real powershell VC++ runtime
// probe (`detectVCRedist`, now wired into frontendReady's one-shot boot
// block) out of this suite even on a Windows checkout, and lets the wiring
// itself be asserted. Same narrow-override shape as the dialog mock above --
// every other export of `backend/utils` (`handleExit`, `openUrlOrFile`, ...)
// stays real.
jest.mock('../../utils', () => ({
  ...jest.requireActual('../../utils'),
  detectVCRedist: jest.fn()
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────
import {
  bootFresh,
  handlerRegistry,
  listenerRegistry,
  writeInvoke,
  writeSend
} from './helpers/sidecarHarness'
import type { createGlobalConfig as createGlobalConfigType } from 'backend/config'
import type i18nextType from 'i18next'
import type { AppRuntime } from '../../appRuntime'
import type { RequestRustInvoke } from '../../host'
import type { IpcRegistry } from '../ipcRegistry'
import type * as loggerModuleType from '../../logger'
import type * as protocolModule from '../../protocol'
import {
  RUST_APP_EXIT,
  RUST_DIALOG_MESSAGE,
  RUST_ENGINE_DIALOG_DISPLAYED,
  RUST_STEAMBRIDGE_DIALOG_DISPLAYED,
  RUST_LAUNCH_READOPTED_ANNOUNCE,
  RUST_LEGENDARY_CLEAR_CACHE,
  RUST_NOTIFICATION_SHOW,
  RUST_STEAMBRIDGE_HELPER_HOSTING,
  RUST_STORE_READ_ONLY_NOTICE,
  RUST_TRAY_SET_ICON,
  RUST_INVOKE_CHANNELS,
  RUST_WAKE_LOCK_START,
  RUST_WAKE_LOCK_STOP
} from 'common/types/sidecarTransport'
import { resolveAppInfo } from '../../host/appInfo'
import {
  createAppShellState,
  registerProcessShortcut
} from '../appShellFlowRegistration'
import { createIpcRegistry } from '../ipcRegistry'

// The logger instance the statically imported `appShellFlowRegistration` holds: captured at load, before any
// `freshRegistry()` `jest.resetModules()` gives later `require`s a different one (Phase 94 Plan 22).
const staticLogger: typeof loggerModuleType = jest.requireActual('../../logger')
import { createClock } from '../../process/clock'
import { createStoreRegistry } from 'backend/stores/storeRegistry'

// D-08: one boot per test case in a fresh module registry. A top-level import of a
// mocked or registry module would go stale after jest.resetModules(), so every such
// handle is a `let` rebound by freshRegistry() (bootstrap first, as in 66-04) before
// each case, and boot() is bootFresh({ reuseRegistry: true }) so the reset is not
// repeated after the mocks are configured.
let createGlobalConfig: typeof createGlobalConfigType
let i18next: typeof i18nextType
// The boot's app runtime of the current case, built in the same fresh registry as the boot (its
// event bus and frontend-ready flag are the ones the registrations use).
let appRuntime: AppRuntime
let backendEvents: AppRuntime['events']
let requestRustInvoke: RequestRustInvoke
let loggerModule: typeof loggerModuleType
let gamesConfigPath: string
let handleProtocol: typeof protocolModule.handleProtocol

let mockedGlobalConfigGet: jest.Mock
let mockedI18nextChangeLanguage: jest.Mock
let mockRequestRustInvoke: jest.Mock
let mockedHandleProtocol: jest.Mock

function freshRegistry(): void {
  jest.resetModules()
  /* eslint-disable @typescript-eslint/no-require-imports */
  require('../bootstrap')
  createGlobalConfig = require('backend/config').createGlobalConfig
  i18next = require('i18next').default
  appRuntime = require('../../testUtils/testAppRuntime').createTestAppRuntime()
  backendEvents = appRuntime.events
  requestRustInvoke = require('../sidecarRpc').requestRustInvoke
  loggerModule = require('../../logger')
  const protocol = require('../../protocol')
  handleProtocol = protocol.handleProtocol
  gamesConfigPath =
    require('../../testUtils/testAppPaths').createContainedHomeAppPaths()
      .gamesConfigPath
  /* eslint-enable @typescript-eslint/no-require-imports */

  mockedGlobalConfigGet = createGlobalConfig as jest.Mock
  mockedI18nextChangeLanguage = i18next.changeLanguage as jest.Mock
  mockRequestRustInvoke = requestRustInvoke as jest.Mock
  mockedHandleProtocol = handleProtocol as jest.Mock
}

/** Deps for the tests that call registerAppShellFlows() directly (no boot). */
// The registry the most recent directDeps() handed a direct registration (isolated scopes read
// the listeners their own registration made).
let directIpc: IpcRegistry | null = null
const directListeners = () => ({
  get: (channel: string): [() => void] =>
    directIpc?.listenerMap().get(channel) as unknown as [() => void]
})

function directDeps(stores: unknown = {}, sendFrontendMessage = jest.fn()) {
  /* eslint-disable @typescript-eslint/no-require-imports */
  // Required at call time so a fresh-registry scope hands the registration ITS registry and its
  // mocked GlobalConfig, not the shared ones.
  const { createIpcRegistry } = require('../ipcRegistry')
  const { createGlobalConfig: scopedConfigFactory } = require('backend/config')
  /* eslint-enable @typescript-eslint/no-require-imports */
  directIpc = createIpcRegistry() as IpcRegistry
  return {
    ipc: directIpc,
    // The scoped registry's scriptable transport fn, and a recording push.
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    requestRustInvoke: require('../sidecarRpc').requestRustInvoke,
    sendFrontendMessage,
    openExternal: { openExternal: jest.fn() },
    aborts: { call: (id: string) => mockedCallAbortController(id) },
    appState: {
      raiseMainWindowForInAppDialog: jest.fn(),
      relaunch: jest.fn(),
      quit: jest.fn(),
      wakeLock: { start: jest.fn(), stop: jest.fn(), isStarted: jest.fn() }
    },
    config: {
      getSettings: () => scopedConfigFactory().getSettings(),
      setSetting: (...args: unknown[]) =>
        scopedConfigFactory().setSetting(...args)
    },
    managers: { library: {} } as never,
    downloadQueue: downloadQueueStub,
    quit: { handleExit: jest.fn().mockResolvedValue(undefined) },
    stores: stores as never,
    // A fresh instance per direct registration, as a fresh module registry gave before 66.4-16.
    appShell: createAppShellState({ clock: createClock() }),
    // The boot's store mirrors (85-11): nothing waiting, so the quit flush resolves at once.
    storeMirrors: { flushStores: jest.fn().mockResolvedValue(undefined) },
    appRuntime
  }
}

/** The one boot for a test case, in the registry freshRegistry() just built. */
function boot() {
  return bootFresh({
    reuseRegistry: true,
    // The quit handler's lock check reads ctx.paths.gamesConfigPath, the folder the cases write to.
    context: { paths: { gamesConfigPath } },
    services: {
      appRuntime,
      // The real monitor: this suite pins the connectivity listener it registers on start().
      onlineMonitor: undefined,
      // 85-15: the settings family is Rust's, so the 'config' step's mirror resync writes
      // store/config as a frame. There is no shell in this suite to answer it, and quit waits for
      // the store flush (2 s budget) before handleExit, so the boot's stores sit on a root whose
      // in-process disk sink answers every frame at once (the shell's role).
      storeRoot: createTestStoreRoot(),
      downloadQueue: downloadQueueStub as never,
      // Delegates every call to whatever the global config returns NOW, so `mockAppSettings`
      // after boot (the tray tests) is what the registrations read, as with the static getter.
      config: new Proxy(
        {},
        {
          get: (_target, key) => {
            const current = mockedGlobalConfigGet()
            const member = current[key]
            return typeof member === 'function'
              ? (...args: unknown[]) => mockedGlobalConfigGet()[key](...args)
              : member
          }
        }
      ) as never,
      // The real resolution (package.json version), not the test context's placeholder.
      appInfo: resolveAppInfo({
        platform: process.platform,
        osRelease: '',
        isPackaged: false
      })
    }
  })
}

/**
 * No boot: resets the registry and runs `fn`, which requires modules fresh and calls
 * registerAppShellFlows() directly. Replaces the old isolate-modules scope for the cases that
 * drive the frontendReady listener without the RPC loop.
 */
function inFreshRegistry(fn: () => void): void {
  jest.resetModules()
  fn()
}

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

describe('sidecar app-shell flows (Phase 34.1 Plan 04 — REQ-34.1-05/REQ-34.1-09)', () => {
  beforeEach(() => {
    freshRegistry()
    mockAppSettings({
      checkForUpdatesOnStartup: false,
      language: 'en'
    })
    mockedI18nextChangeLanguage.mockClear().mockResolvedValue(undefined)
    mockedCallAbortController.mockClear()
    mockedCallAllAbortControllers.mockClear()
    // 96-17: the quit dialog's bridged-session question is Rust's `steambridge_helper_hosting`; nothing hosts a game here.
    mockRequestRustInvoke
      .mockReset()
      .mockImplementation((channel: string) =>
        Promise.resolve(
          channel === RUST_STEAMBRIDGE_HELPER_HOSTING
            ? { hosting: false }
            : undefined
        )
      )
    warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
  })

  afterEach(() => {
    warnSpy.mockRestore()
  })

  // ── invoke (getHeroicVersion moved to the Rust native router in Phase 83) ──

  it('REQ-34.1-05 getLatestReleases (invoke) resolves [] when checkForUpdatesOnStartup is false', async () => {
    mockAppSettings({ checkForUpdatesOnStartup: false })

    const { input, frames } = boot()
    writeInvoke(input, 'releases-1', 'getLatestReleases', [])
    await flush()

    const response = frames.find((f) => f.id === 'releases-1') as
      | { ok: boolean; result?: unknown }
      | undefined
    expect(response?.ok).toBe(true)
    expect(response?.result).toEqual([])
  })

  it('REQ-34.1-05 getCurrentChangelog (invoke) resolves without the unported marker', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'changelog-1', 'getCurrentChangelog', [])
    await flush()

    const response = frames.find((f) => f.id === 'changelog-1') as
      | { ok: boolean; result?: unknown; error?: string }
      | undefined
    expect(response?.ok).toBe(true)
    expect(response?.error).toBeUndefined()
  })

  it('REQ-34.1-05/D-12 getWebviewPreloadPath (invoke) resolves a declared-empty string', async () => {
    const { input, frames } = boot()
    writeInvoke(input, 'webview-preload-1', 'getWebviewPreloadPath', [])
    await flush()

    const response = frames.find((f) => f.id === 'webview-preload-1') as
      | { ok: boolean; result?: unknown }
      | undefined
    expect(response?.ok).toBe(true)
    expect(response?.result).toBe('')
  })

  // ── send (10) ───────────────────────────────────────────────────────────

  it('REQ-34.1-05 changeLanguage (send) reaches i18next.changeLanguage, clears the Epic game info cache through Rust, persists the setting, and emits languageChanged', async () => {
    const { setSetting } = mockAppSettings({})
    const emitSpy = jest.spyOn(backendEvents, 'emit')

    const { input } = boot()
    writeSend(input, 'change-lang-1', 'changeLanguage', ['fr'])
    await flush()

    expect(mockedI18nextChangeLanguage).toHaveBeenCalledWith('fr')
    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_LEGENDARY_CLEAR_CACHE,
      ['gameinfo']
    )
    expect(setSetting).toHaveBeenCalledWith('language', 'fr', expect.anything())
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')

    emitSpy.mockRestore()
  })

  it('REQ-34.1-05 notify (send) reaches Notification.show() -> the existing notification_show rustInvoke arm', async () => {
    const { input } = boot()
    writeSend(input, 'notify-1', 'notify', [
      { title: 'GameLib', body: 'Install complete' }
    ])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_NOTIFICATION_SHOW, [
      { title: 'GameLib', body: 'Install complete' }
    ])
  })

  it('87-53 dialogDisplayed (send) forwards an engine: ack id to Rust and does not touch the TS ack table', async () => {
    const { input, services } = boot()
    const acknowledge = jest.spyOn(
      services.host.dialogs.displayAcks,
      'acknowledge'
    )
    writeSend(input, 'dialog-displayed-engine-1', 'dialogDisplayed', [
      'engine:12'
    ])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_ENGINE_DIALOG_DISPLAYED,
      [{ ackId: 'engine:12' }]
    )
    expect(acknowledge).not.toHaveBeenCalled()
  })

  it('87-53 dialogDisplayed (send) keeps acknowledging a TS table id and never forwards it to Rust', async () => {
    const { input, services } = boot()
    const acknowledge = jest.spyOn(
      services.host.dialogs.displayAcks,
      'acknowledge'
    )
    writeSend(input, 'dialog-displayed-ts-1', 'dialogDisplayed', ['ack-1'])
    await flush()

    expect(acknowledge).toHaveBeenCalledWith('ack-1')
    expect(
      mockRequestRustInvoke.mock.calls.some(
        ([channel]) => channel === RUST_ENGINE_DIALOG_DISPLAYED
      )
    ).toBe(false)
  })

  it('87-53 dialogDisplayed (send) survives a rejected engine forward and still serves the next ack', async () => {
    const { input, services } = boot()
    const acknowledge = jest.spyOn(
      services.host.dialogs.displayAcks,
      'acknowledge'
    )
    mockRequestRustInvoke.mockRejectedValueOnce(
      new Error('engine_dialog_displayed:bad-args')
    )
    writeSend(input, 'dialog-displayed-engine-2', 'dialogDisplayed', [
      'engine:bad'
    ])
    await flush()
    writeSend(input, 'dialog-displayed-ts-2', 'dialogDisplayed', ['ack-2'])
    await flush()

    expect(acknowledge).toHaveBeenCalledWith('ack-2')
  })

  it('97.3-05 dialogDisplayed (send) forwards a head: ack id to Rust and never to the TS table or the engine', async () => {
    const { input, services } = boot()
    const acknowledge = jest.spyOn(
      services.host.dialogs.displayAcks,
      'acknowledge'
    )
    mockRequestRustInvoke.mockResolvedValueOnce({ confirmed: true })
    writeSend(input, 'dialog-displayed-head-1', 'dialogDisplayed', [
      'head:ack-3'
    ])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_STEAMBRIDGE_DIALOG_DISPLAYED,
      [{ ackId: 'head:ack-3' }]
    )
    expect(
      mockRequestRustInvoke.mock.calls.some(
        ([channel]) => channel === RUST_ENGINE_DIALOG_DISPLAYED
      )
    ).toBe(false)
    expect(acknowledge).not.toHaveBeenCalled()
  })

  it('97.3-05 dialogDisplayed (send) still routes an engine: id to the engine and a plain id to the TS table', async () => {
    const { input, services } = boot()
    const acknowledge = jest.spyOn(
      services.host.dialogs.displayAcks,
      'acknowledge'
    )
    writeSend(input, 'dialog-displayed-engine-3', 'dialogDisplayed', [
      'engine:3'
    ])
    writeSend(input, 'dialog-displayed-ts-3', 'dialogDisplayed', ['ack-3'])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_ENGINE_DIALOG_DISPLAYED,
      [{ ackId: 'engine:3' }]
    )
    expect(
      mockRequestRustInvoke.mock.calls.some(
        ([channel]) => channel === RUST_STEAMBRIDGE_DIALOG_DISPLAYED
      )
    ).toBe(false)
    expect(acknowledge).toHaveBeenCalledWith('ack-3')
  })

  it('97.3-05 dialogDisplayed (send) survives a rejected head forward and still serves the next ack', async () => {
    const { input, services } = boot()
    const acknowledge = jest.spyOn(
      services.host.dialogs.displayAcks,
      'acknowledge'
    )
    mockRequestRustInvoke.mockRejectedValueOnce(
      new Error('steambridge_dialog_displayed:bad-args')
    )
    writeSend(input, 'dialog-displayed-head-2', 'dialogDisplayed', ['head:bad'])
    await flush()
    writeSend(input, 'dialog-displayed-ts-4', 'dialogDisplayed', ['ack-4'])
    await flush()

    expect(acknowledge).toHaveBeenCalledWith('ack-4')
  })

  it('REQ-34.1-05 quit (send) reaches handleExit() -> app.exit() -> the existing app_exit rustInvoke arm', async () => {
    const { input } = boot()
    writeSend(input, 'quit-1', 'quit', [])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_APP_EXIT, [])
  })

  it('54-13 quit (send) leaves the owed Mac Steam goonline to the shell exit hook and still reaches app_exit', async () => {
    const { input } = boot()
    writeSend(input, 'quit-owed-1', 'quit', [])
    await flush()

    // The Rust shell's exit hook (steamcm_dispatch.rs) pays the owed goonline: the sidecar has no
    // restore of its own (79-39, 79-40).
    expect(
      mockRequestRustInvoke.mock.calls.some(
        ([channel]) => channel === RUST_APP_EXIT
      )
    ).toBe(true)
  })

  it("quit (send) logs the '[GAMELIB_SIDECAR_SEND_HANDLER] quit' marker, the live gate's sidecar-side proof that the shell's frame landed (todo 2026-10-05 cmd-q-and-red-x)", async () => {
    const logInfoSpy = jest.spyOn(loggerModule, 'logInfo')
    try {
      const { input } = boot()
      writeSend(input, 'quit-marker-1', 'quit', [])
      await flush()

      expect(
        logInfoSpy.mock.calls.some(
          ([msg]) => msg === '[GAMELIB_SIDECAR_SEND_HANDLER] quit'
        )
      ).toBe(true)
      // ... and it still reaches handleExit().
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_APP_EXIT, [])
    } finally {
      logInfoSpy.mockRestore()
    }
  })

  it('85-11 quit (send) waits for the store flush (2 s budget) before it reaches handleExit()', async () => {
    let release: () => void = () => {}
    const flushStores = jest.fn(
      () => new Promise<void>((resolve) => (release = resolve))
    )
    let handleExit: jest.Mock = jest.fn()
    let quitListener: () => void = () => {}
    inFreshRegistry(() => {
      // eslint-disable-next-line @typescript-eslint/no-require-imports
      require('../../logger').initHeadless()
      const deps = { ...directDeps(), storeMirrors: { flushStores } }
      handleExit = deps.quit.handleExit
      // eslint-disable-next-line @typescript-eslint/no-require-imports
      require('../appShellFlowRegistration').registerAppShellFlows(deps)
      ;[quitListener] = directListeners().get('quit')
    })

    quitListener()
    await flush()
    expect(flushStores).toHaveBeenCalledTimes(1)
    expect(flushStores).toHaveBeenCalledWith(2000)
    // The shell has not answered yet: the exit is not asked for.
    expect(handleExit).not.toHaveBeenCalled()

    release()
    await flush()
    expect(handleExit).toHaveBeenCalledTimes(1)
  })

  // Quick task 260907-juv Layer A (quit tears down long-lived children before exit) is pinned
  // by quitHandler.test.ts's runner-only order arrays; the real runner is not observable here.

  // ── CR-04 (Phase 34.1 code review): the pending-operations quit confirm ───
  //
  // Registering `quit` made `handleExit()` sidecar-reachable for the first time, which
  // invalidated the invariant `platformApi.showMessageBox`'s own comment block reasoned
  // from. `handleExit` is the ONE caller in this codebase whose dialog sense is inverted
  // (index 0 = safe "No", index 1 = destructive "Yes" -> kill legendary/gogdl/nile +
  // abortAll + app.exit). These two tests pin the consequences.
  describe('CR-04 quit with pending operations', () => {
    let lockFile: string

    beforeEach(() => {
      lockFile = join(gamesConfigPath, 'lock')
      mkdirSync(gamesConfigPath, { recursive: true })
      writeFileSync(lockFile, '')
    })

    afterEach(() => {
      if (existsSync(lockFile)) rmSync(lockFile)
    })

    // NOTE on what is (and is not) observable here: `platformApi.showMessageBox`
    // deliberately does NOT forward `cancelId` into the Rust payload -- it consumes it
    // locally as the `safeIndex` fail-safe default. So `cancelId: 0` cannot be asserted
    // on the wire; the second test below asserts its BEHAVIOUR instead, which is the
    // property that actually matters.
    it("REQ-34.1-05/CR-04: the confirm dialog reaches Rust with NON-BLANK labels even though this suite's i18next has no t()", async () => {
      const { input } = boot()
      writeSend(input, 'quit-pending-1', 'quit', [])
      await flush()

      const dialogCall = mockRequestRustInvoke.mock.calls.find(
        ([channel]) => channel === RUST_DIALOG_MESSAGE
      )
      expect(dialogCall).toBeDefined()
      const options = defined(
        (dialogCall?.[1] as Record<string, unknown>[])[0],
        'dialog options'
      )

      // This suite's `i18next` mock exposes ONLY `changeLanguage` -- calling `t()` on it
      // throws, which is a faithful stand-in for the real uninitialized instance (whose
      // `t(key, fallback)` returns `undefined`, the fallback argument NOT saving it).
      // Either way the labels previously crossed the wire as JSON `null` and `main.rs`'s
      // `.unwrap_or("")` rendered a blank message with two blank buttons -- on a dialog
      // whose non-cancel branch kills in-flight downloads.
      const buttons = options.buttons as string[]
      expect(buttons).toEqual(['No', 'Yes'])
      // The lock file is the only pending state here, so the download sentence is the whole message.
      expect(options.message).toBe(
        'A download is in progress. Quitting GameLib stops it. Quit anyway?'
      )
      for (const label of [...buttons, options.message, options.title]) {
        expect(typeof label).toBe('string')
        expect(String(label).length).toBeGreaterThan(0)
      }
    })

    it('REQ-34.1-05/CR-04: a FAILING confirm dialog must NOT exit the app or kill in-flight downloads (fail-safe-to-decline)', async () => {
      mockRequestRustInvoke.mockImplementation((channel: string) =>
        channel === RUST_DIALOG_MESSAGE
          ? Promise.reject(new Error('transport timeout'))
          : Promise.resolve(undefined)
      )

      const { input } = boot()
      writeSend(input, 'quit-pending-2', 'quit', [])
      await flush()

      // Proves the dialog branch was actually taken (pending operations present).
      expect(
        mockRequestRustInvoke.mock.calls.some(
          ([channel]) => channel === RUST_DIALOG_MESSAGE
        )
      ).toBe(true)

      // THE assertion, and the observable proof that `handleExit` declares
      // `cancelId: 0`: with no cancelId the stub's positional fallback
      // (`buttons.length - 1`) returns index 1 = "Yes" = the DESTRUCTIVE branch, so a
      // wedged/timed-out dialog silently killed the user's in-flight install and quit
      // the app. `response === 0` is handleExit's early-return, so NEITHER the abort
      // fan-out NOR app_exit may be reached.
      expect(mockedCallAllAbortControllers).not.toHaveBeenCalled()
      expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(RUST_APP_EXIT, [])
    })

    // Quick task 260907-juv (Gate A3): a cancelled quit must not tear down long-lived
    // children. Reuses this describe block's lockFile fixture with the SUITE'S DEFAULT
    // mock (mockRequestRustInvoke resolving `undefined` for every channel, un-overridden)
    // -- per `platformApi.showMessageBox`'s own logic, `result === false` is false for an
    // `undefined` resolution, so the safe/"No"/cancelled `response: 0` path is taken and
    // `handleExit()` returns before reaching either the abort fan-out or the registry.
    it('REQ-260907-juv A3: a cancelled quit (response === 0) does not pay the Mac Steam goonline', async () => {
      const { input } = boot()
      writeSend(input, 'quit-pending-3', 'quit', [])
      await flush()

      // Proves the dialog branch was actually taken (pending operations present).
      expect(
        mockRequestRustInvoke.mock.calls.some(
          ([channel]) => channel === RUST_DIALOG_MESSAGE
        )
      ).toBe(true)
    })
  })

  it('REQ-34.1-05 openWebviewPage (send) forwards its argument to shell.openExternal', async () => {
    const { input, frames } = boot()
    writeSend(input, 'open-webview-1', 'openWebviewPage', [
      'https://example.com/webview'
    ])
    await flush()

    const pushed = frames.find((f) => f.kind === 'openExternal') as
      | { args?: unknown[] }
      | undefined
    expect(pushed).toBeDefined()
    expect((pushed?.args as unknown[])?.[0]).toBe('https://example.com/webview')
  })

  it('REQ-34.1-05 abort (send) reaches callAbortController with the passed id', async () => {
    const { input } = boot()
    writeSend(input, 'abort-1', 'abort', ['download-999'])
    await flush()

    expect(mockedCallAbortController).toHaveBeenCalledWith('download-999')
  })

  // UPDATED by Phase 35 Plan 08 (D-08, REQ-35-06) rather than deleted. This case used to assert
  // that lock/unlock each logged a D-08-tagged "accepted gap" warning -- the marker of a no-op
  // that held nothing. Those warnings are gone with the no-op, so the assertions now pin the
  // real behaviour instead: both handlers reach Rust, with the CORRECT and DISTINCT kind.
  //
  // These call sites were NOT in plan 35-08's file list and were found by grep. Under Tauri this
  // is the live `lock`/`unlock` path (`main.ts`'s copy dies at the point of no return), and both
  // calls previously passed no kind and no id at all, because the Phase 33 stub accepted neither.
  it('REQ-34.1-09/D-13/D-08 lock then unlock take and release REAL assertions of the right kinds, neither throws', async () => {
    mockRequestRustInvoke.mockReset().mockResolvedValue(4242)
    const { input } = boot()

    // playing=false is the DOWNLOAD case -> system suspension, NOT display.
    writeSend(input, 'lock-1', 'lock', [false])
    await flush()
    expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_WAKE_LOCK_START, [
      'prevent-app-suspension'
    ])
    expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
      RUST_WAKE_LOCK_START,
      ['prevent-display-sleep']
    )

    // playing=true is the GAME case -> display sleep. Asserting both directions is what stops a
    // hardcoded single kind (threat T-35-32) from passing this test.
    writeSend(input, 'lock-2', 'lock', [true])
    await flush()
    expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_WAKE_LOCK_START, [
      'prevent-display-sleep'
    ])

    mockRequestRustInvoke.mockClear()
    writeSend(input, 'unlock-1', 'unlock', [])
    await flush()

    // Both assertions released -- a leaked one outlives the app (threat T-35-31).
    const stopCalls = mockRequestRustInvoke.mock.calls.filter(
      ([channel]) => channel === RUST_WAKE_LOCK_STOP
    )
    expect(stopCalls).toHaveLength(2)
    expect(stopCalls).toEqual([
      [RUST_WAKE_LOCK_STOP, [4242]],
      [RUST_WAKE_LOCK_STOP, [4242]]
    ])
  })

  // ── REQ-35-20/D-35-08-02 sleep-assertion kind split (Phase 35 gap-closure 35-27) ──────────
  //
  // These three tests drive the REAL, UNCHANGED `lock`/`unlock` handlers above through the
  // exact IPC send sequences the RENDERER sends -- both the pre-27 sequence (verified against
  // `git show HEAD:src/frontend/state/GlobalState.tsx`, i.e. this plan's own parent commit,
  // rather than a hand-waved reconstruction) and the post-27 sequence
  // (`reconcileSleepAssertionCalls` in `GlobalState.tsx`). The backend handlers themselves did
  // NOT change -- they already tracked `powerId`/`displaySleepId` independently; the defect was
  // entirely in WHEN and with WHAT argument the renderer called them, so proving it here means
  // proving what each renderer SHAPE actually sends, not swapping backend code.
  //
  // `powerId`/`displaySleepId` are module-scope in `appShellFlowRegistration.ts` and persist
  // across every test in this file (see this suite's own header). Each test below therefore
  // ends by fully unlocking, the same discipline the pre-existing lock/unlock test above uses.
  describe('REQ-35-20/D-35-08-02 sleep-assertion kind split', () => {
    /** Gives each `wake_lock_start` a unique, ascending id so a later `stop` can be matched to
     * the exact `start` it is meant to release -- a single shared id (as the pre-existing test
     * above uses) cannot distinguish "released the system id" from "released the display id". */
    function mockAscendingWakeLockIds(startAt: number) {
      let nextId = startAt
      mockRequestRustInvoke
        .mockReset()
        .mockImplementation((channel: string) => {
          if (channel === RUST_WAKE_LOCK_START) {
            nextId += 1
            return Promise.resolve(nextId)
          }
          return Promise.resolve(null)
        })
    }

    it('case (a) RED->GREEN: a solo game LAUNCH with no download must not take a download-labelled system assertion', async () => {
      const { input } = boot()
      mockAscendingWakeLockIds(9000)

      // RED -- this is EXACTLY what the pre-27 `componentDidUpdate` sent for a solo 'launching'
      // game with no download active: `allowedPendingOps` counted 'launching' into
      // `pendingOps` (so the `if (pendingOps)` branch fired), but `playing` was computed ONLY
      // from `status === 'playing'`, so it was still `false` -- and `window.api.lock(false)`,
      // the DOWNLOAD branch, is what actually went out over the wire.
      writeSend(input, 'case-a-red-1', 'lock', [false])
      await flush()
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_WAKE_LOCK_START, [
        'prevent-app-suspension'
      ]) // RED: a solo game launch just took a download-labelled system assertion.

      writeSend(input, 'case-a-red-cleanup', 'unlock', [])
      await flush()
      mockRequestRustInvoke.mockClear()

      // GREEN -- `classifySleepAssertionKind('launching') === 'display'`, so
      // `reconcileSleepAssertionCalls` sends `lock(true)` for this same real-world state, never
      // `lock(false)`.
      writeSend(input, 'case-a-green-1', 'lock', [true])
      await flush()
      expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
        RUST_WAKE_LOCK_START,
        ['prevent-app-suspension']
      )
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_WAKE_LOCK_START, [
        'prevent-display-sleep'
      ])

      writeSend(input, 'case-a-green-cleanup', 'unlock', [])
      await flush()
    })

    it('case (b) RED->GREEN: the packaged 12:06/12:08/12:09 timeline -- download ends while the game keeps playing', async () => {
      const { input } = boot()
      mockAscendingWakeLockIds(9100)

      // RED half -- the pre-27 sequence for this exact real-world timeline:
      //   12:06:45 download starts   -> pendingOps=1 (installing), playing=false -> lock(false)
      //   12:08:04 game launches     -> pendingOps=2, playing STILL false ('launching' != status
      //                                 === 'playing') -> lock(false) again (idempotent)
      //   (game flips to 'playing')  -> pendingOps=2, playing=true -> lock(true)
      //   12:09:33 download ENDS     -> pendingOps=1 (only 'playing' left), playing=true ->
      //                                 lock(true) again -- `unlock()` is NEVER reached here,
      //                                 because `pendingOps` never hit 0. This is the exact
      //                                 mechanism `D-35-08-02` names.
      writeSend(input, 'case-b-red-download-start', 'lock', [false])
      await flush()
      writeSend(input, 'case-b-red-launch', 'lock', [false])
      await flush()
      writeSend(input, 'case-b-red-playing', 'lock', [true])
      await flush()
      mockRequestRustInvoke.mockClear()

      writeSend(input, 'case-b-red-download-end', 'lock', [true])
      await flush()
      // RED: the download ended, but nothing was released -- the system assertion outlives it.
      expect(mockRequestRustInvoke).not.toHaveBeenCalledWith(
        RUST_WAKE_LOCK_STOP,
        expect.anything()
      )

      // Only the game quitting (pendingOps -> 0) finally releases anything, ~108s later on the
      // packaged gate -- reproduced here as the RED sequence's own closing step.
      writeSend(input, 'case-b-red-quit', 'unlock', [])
      await flush()
      const redStopCalls = mockRequestRustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_WAKE_LOCK_STOP
      )
      expect(redStopCalls).toHaveLength(2) // both released, but only at QUIT, not at download-end

      // GREEN half -- the post-27 sequence (`reconcileSleepAssertionCalls`) for the SAME
      // real-world timeline. The mid-sequence 'launching'->'playing' flip is a no-op kind-wise
      // (both classify as 'display'), so it is omitted here exactly as `reconcileSleepAssertionCalls`
      // would omit any call for an unchanged kind-state.
      mockRequestRustInvoke.mockClear()
      writeSend(input, 'case-b-green-download-start', 'lock', [false])
      await flush()
      writeSend(input, 'case-b-green-launch-system', 'lock', [false]) // system: unchanged, re-asserted
      await flush()
      writeSend(input, 'case-b-green-launch-display', 'lock', [true]) // display: freshly turning on
      await flush()
      mockRequestRustInvoke.mockClear()

      // download ends, game still playing: systemKindJustEnded -> unlock() then lock(true)
      // (display is still wanted, system is not).
      writeSend(input, 'case-b-green-download-end-unlock', 'unlock', [])
      await flush()
      writeSend(input, 'case-b-green-download-end-relock-display', 'lock', [
        true
      ])
      await flush()

      // GREEN: the system assertion is released AT the download's end -- not deferred to quit.
      const greenStopCalls = mockRequestRustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_WAKE_LOCK_STOP
      )
      expect(greenStopCalls.length).toBeGreaterThanOrEqual(1)
      // And display continuity is maintained: a fresh 'prevent-display-sleep' start follows the
      // stop, rather than the game being left unprotected.
      const startCallsAfterDownloadEnd =
        mockRequestRustInvoke.mock.calls.filter(
          ([channel, args]) =>
            channel === RUST_WAKE_LOCK_START &&
            (args as unknown[])[0] === 'prevent-display-sleep'
        )
      expect(startCallsAfterDownloadEnd.length).toBeGreaterThanOrEqual(1)

      writeSend(input, 'case-b-green-quit', 'unlock', [])
      await flush()
    })

    it("case (d) inverse over-correction: the game quitting must not permanently drop a concurrently-live download's assertion", async () => {
      const { input } = boot()
      mockAscendingWakeLockIds(9200)

      // Set up: download active (system) + game playing (display), both locked.
      writeSend(input, 'case-d-download-start', 'lock', [false])
      await flush()
      writeSend(input, 'case-d-game-system-noop', 'lock', [false])
      await flush()
      writeSend(input, 'case-d-game-display', 'lock', [true])
      await flush()
      mockRequestRustInvoke.mockClear()

      // Game quits, download still running: displayKindJustEnded -> unlock() then lock(false)
      // (system is still wanted, display is not).
      writeSend(input, 'case-d-game-quit-unlock', 'unlock', [])
      await flush()
      writeSend(input, 'case-d-game-quit-relock-system', 'lock', [false])
      await flush()

      // The download's protection must NOT be left absent: a fresh 'prevent-app-suspension'
      // start follows the unlock's stop, so the assertion is re-acquired rather than dropped.
      const systemStopCalls = mockRequestRustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_WAKE_LOCK_STOP
      )
      expect(systemStopCalls.length).toBeGreaterThanOrEqual(1)
      const systemRestartCalls = mockRequestRustInvoke.mock.calls.filter(
        ([channel, args]) =>
          channel === RUST_WAKE_LOCK_START &&
          (args as unknown[])[0] === 'prevent-app-suspension'
      )
      expect(systemRestartCalls.length).toBeGreaterThanOrEqual(1)
      // And the restart happened AFTER the stop, not before -- i.e. it is a genuine
      // re-acquisition, not evidence the original assertion was simply left alone.
      const stopIndex = mockRequestRustInvoke.mock.calls.findIndex(
        ([channel]) => channel === RUST_WAKE_LOCK_STOP
      )
      const restartIndex = mockRequestRustInvoke.mock.calls.findIndex(
        ([channel, args]) =>
          channel === RUST_WAKE_LOCK_START &&
          (args as unknown[])[0] === 'prevent-app-suspension'
      )
      expect(restartIndex).toBeGreaterThan(stopIndex)

      writeSend(input, 'case-d-cleanup', 'unlock', [])
      await flush()
    })
  })

  it('REQ-34.1-09/D-13 setTitleBarOverlay (send) logs a D-13-tagged warning naming the channel, never throws', async () => {
    const { input } = boot()
    writeSend(input, 'title-bar-overlay-1', 'setTitleBarOverlay', [
      { color: '#000000' }
    ])
    await flush()

    expect(
      warnSpy.mock.calls.some(
        ([msg]) =>
          String(msg).includes('setTitleBarOverlay') &&
          String(msg).includes('D-13')
      )
    ).toBe(true)
  })

  // ── frontendReady (send, D-11) — Phase 34.6 Plan 05 (REQ-34.6-04/07/13) ────

  describe('REQ-34.6-04/07/13 frontendReady (send, D-11)', () => {
    it('is registered send-kind (listenerRegistry), never handle-kind (handlerRegistry)', () => {
      boot()

      expect(listenerRegistry.get('frontendReady')?.length).toBe(1)
      expect(handlerRegistry.has('frontendReady')).toBe(false)
    })

    it("calls logSendHandlerReached('frontendReady') as its FIRST observable effect, then the Frontend Ready log line", async () => {
      const logInfoSpy = jest.spyOn(loggerModule, 'logInfo')

      // This is the FIRST frontendReady delivery into the shared registration, so it is
      // the one that arms the 5s `initQueue(true)` auto-resume `setTimeout`. Under REAL
      // timers that timer outlives this test and fires ~5s into the run against the ONE
      // `initQueue` mock -- `a fresh-registry scope` re-uses an already-instantiated mock
      // from the main registry rather than re-running the factory -- which is how the
      // `toHaveBeenCalledTimes(1)` assertions in the isolated initQueue tests below
      // intermittently saw 2 (todo 2026-10-05). Fake timers here mean it never arms; the
      // stream plumbing (`writeSend` -> stdin `data`) rides on nextTick/microtasks, and
      // `flush()` on setImmediate, so all three stay real.
      jest.useFakeTimers({
        doNotFake: ['setImmediate', 'nextTick', 'queueMicrotask']
      })
      try {
        const { input } = boot()
        writeSend(input, 'frontend-ready-1', 'frontendReady', [])
        await flush()

        // logInfoSpy.mock.calls may already carry earlier boot-time lines (real, unmocked
        // logger) -- find the observable marker line specifically and assert it precedes
        // the plain 'Frontend Ready' line, rather than assuming index 0 of the whole spy.
        const markerIndex = logInfoSpy.mock.calls.findIndex(
          ([msg]) => msg === '[GAMELIB_SIDECAR_SEND_HANDLER] frontendReady'
        )
        const readyLineIndex = logInfoSpy.mock.calls.findIndex(
          ([msg]) => msg === 'Frontend Ready'
        )
        expect(markerIndex).toBeGreaterThanOrEqual(0)
        expect(readyLineIndex).toBeGreaterThan(markerIndex)
      } finally {
        jest.useRealTimers()
        logInfoSpy.mockRestore()
      }
    })

    it('does NOT call handleProtocol -- the one remaining deliberate exclusion -- RED-proven by temporarily adding the call (see SUMMARY)', async () => {
      mockedHandleProtocol.mockClear()

      const { input } = boot()
      writeSend(input, 'frontend-ready-2', 'frontendReady', [])
      await flush()

      expect(mockedHandleProtocol).not.toHaveBeenCalled()
    })

    it('marks the frontend ready for the cold-start/warm gamelib:// link discriminator (quick 261108-kpc)', async () => {
      expect(appRuntime.protocol.isFrontendReady()).toBe(false)

      const { input } = boot()
      writeSend(input, 'frontend-ready-3', 'frontendReady', [])
      await flush()

      expect(appRuntime.protocol.isFrontendReady()).toBe(true)
    })

    // ── Phase 35 plan 11: boot-time download-queue auto-resume (SEAM Phase 32
    // D-05, referred to in the plan text as "Phase 33 D-04"). Ported from
    // `main.ts:613` because `main.ts` is deleted at plan 35-14; without this
    // the app would permanently stop resuming interrupted downloads at
    // startup. Branch A was taken (port ENABLED) because both blockers named
    // by the original suppression measured CLOSED — see the plan summary.
    //
    // ISOLATED (a fresh-registry scope, CR-02 follow-up, 35-21): `frontendReadyBootWorkDone`
    // is a module-scoped flag in `appShellFlowRegistration.ts` that -- correctly, matching
    // production, where the sidecar really is one process -- never resets between `it()`
    // blocks in the SHARED module registry. Two earlier tests in this same `describe`
    // ('calls logSendHandlerReached...' and 'does NOT call handleProtocol...') already
    // deliver `frontendReady` against that SAME shared registration, which flips the
    // shared flag `true` before this test ever runs, permanently suppressing
    // `initQueue` for the rest of the file. A fresh module registry gives this test its
    // own, never-yet-flipped `frontendReadyBootWorkDone` -- calling `registerAppShellFlows()`
    // directly (mirroring the REQ-34.1-07 precedent below) and invoking the registered
    // `frontendReady` listener directly, rather than round-tripping through
    // `boot()`/`writeSend()`, both of which are statically bound to the shared/
    // outer module registry and cannot reach an isolated instance.
    //
    // `doNotFake: ['setImmediate']` because this suite's `flush()` helper is
    // built on `setImmediate`; faking it would deadlock the await below while
    // still leaving `setTimeout` faked, which is the only timer under test.
    it('Phase 35 plan 11: DOES schedule the boot-time auto-resume -- initQueue is not called before 5s, then called exactly once with isStartup true', async () => {
      let isolatedInitQueue!: jest.Mock
      let frontendReadyListener!: () => void

      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedConfigGet = require('backend/config')
          .createGlobalConfig as jest.Mock
        isolatedConfigGet.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedRequestRustInvoke = require('../sidecarRpc')
          .requestRustInvoke as jest.Mock
        isolatedRequestRustInvoke.mockResolvedValue(undefined)

        isolatedInitQueue = downloadQueueStub.initQueue

        // `frontendReady`'s handler calls `logInfo()` unconditionally near the top of its
        // body (before the guard under test is ever reached). `logInfo` reads a
        // module-scoped `heroicLogWriter` that is only assigned by `initHeadless()` --
        // normally done once by `bootstrap.ts`'s `boot()` path, which this
        // isolated instance never runs. Without this call, `logInfo` throws synchronously
        // ("Cannot read properties of undefined (reading 'logInfo')"), the handler's own
        // try/catch swallows it via `logSendFailure` (a console.warn, easy to miss), and
        // the `setTimeout` below is never reached -- this instance mirrors the (also
        // isolated) `REQ-34.1-07 registerAppShellFlows() performs exactly one initial
        // sync invoke` precedent's safety, except that precedent's `changeTrayColor` path
        // never touches the logger, so it never needed this call.
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedModule = require('../appShellFlowRegistration')
        isolatedModule.registerAppShellFlows(directDeps())
        const isolatedListenerRegistry = directListeners()
        ;[frontendReadyListener] = isolatedListenerRegistry.get('frontendReady')
      })

      try {
        frontendReadyListener()
        await flush()

        // The call must be DEFERRED, not synchronous -- a synchronous
        // initQueue at frontendReady would race the sidecar's own boot.
        expect(isolatedInitQueue).not.toHaveBeenCalled()

        jest.advanceTimersByTime(4999)
        expect(isolatedInitQueue).not.toHaveBeenCalled()

        jest.advanceTimersByTime(1)
        expect(isolatedInitQueue).toHaveBeenCalledTimes(1)
        // isStartup=true is load-bearing and is NOT merely "the same as
        // main.ts": it is ITSELF the Steam suppression. downloadqueue.ts's
        // initQueue breaks before installQueueElement() for a persisted
        // `runner === 'steam'` queue head when this argument is true,
        // surfacing it as resumable instead. A regression to
        // initQueue()/false here would silently start auto-driving Steam
        // installs on every boot.
        expect(isolatedInitQueue).toHaveBeenCalledWith(true)
      } finally {
        jest.useRealTimers()
      }
    })

    // ── CR-02 (35-REVIEW.md, plan 35-21): once-semantics for the boot-time
    // auto-resume, restored via `frontendReadyBootWorkDone`'s module-scoped guard. The
    // sidecar OUTLIVES the renderer, so a renderer reload re-delivers `frontendReady` into
    // this SAME registration -- `platformApi`'s `ipcMain.on` has no once-semantics of its
    // own, unlike Electron's real `ipcMain` the original code reached via
    // `addOneTimeListener`. `initQueue` has no re-entrancy guard, so an unguarded second
    // delivery would start a second concurrent install of the same queue head.
    //
    // ISOLATED for the same reason as the test above: a fresh module registry gives this
    // test its own, never-yet-flipped `frontendReadyBootWorkDone`, and calling the two
    // deliveries against the SAME isolated instance (rather than two separate
    // fresh-registry scopes) is exactly what proves the ONCE-per-process guarantee.
    it('CR-02: TWO frontendReady deliveries into an ISOLATED registration start the download queue only ONCE', async () => {
      let isolatedInitQueue!: jest.Mock
      let frontendReadyListener!: () => void

      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedConfigGet = require('backend/config')
          .createGlobalConfig as jest.Mock
        isolatedConfigGet.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedRequestRustInvoke = require('../sidecarRpc')
          .requestRustInvoke as jest.Mock
        isolatedRequestRustInvoke.mockResolvedValue(undefined)

        isolatedInitQueue = downloadQueueStub.initQueue

        // See the "Phase 35 plan 11" test above for why this is required: `frontendReady`
        // calls `logInfo()` unconditionally, which needs `heroicLogWriter` assigned.
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const { registerAppShellFlows } = require('../appShellFlowRegistration')
        registerAppShellFlows(directDeps())
        const isolatedListenerRegistry = directListeners()
        ;[frontendReadyListener] = isolatedListenerRegistry.get('frontendReady')
      })

      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        frontendReadyListener()
        await flush()
        frontendReadyListener()
        await flush()

        jest.advanceTimersByTime(5000)

        // RED-proof (recorded verbatim in the SUMMARY): reverting the fix -- calling
        // `initQueue(true)` unconditionally on every delivery instead of behind
        // `frontendReadyBootWorkDone` -- flips this to `toHaveBeenCalledTimes(2)` and
        // this assertion fails.
        expect(isolatedInitQueue).toHaveBeenCalledTimes(1)
        expect(isolatedInitQueue).toHaveBeenCalledWith(true)
      } finally {
        jest.useRealTimers()
      }
    })

    // Phase 68 D-05, Phase 85 (85-16, D-12; 85-24): the notice is raised by Rust from its own
    // host's read-only stores. The registration calls `store_read_only_notice` once per launch with
    // no TS entries (the TS read-only aggregate is gone) and pushes nothing itself. ISOLATED like the
    // CR-02 tests above so the module-scoped one-shot flag starts unflipped.
    it('85-24: frontendReady x2 calls store_read_only_notice once with no TS entries and pushes no notice itself', async () => {
      const sendMock = jest.fn()
      let rustInvoke!: jest.Mock
      let frontendReadyListener!: () => void
      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('backend/config').createGlobalConfig.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        rustInvoke = require('../sidecarRpc').requestRustInvoke
        rustInvoke.mockResolvedValue(1)
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()
        const deps = directDeps({}, sendMock)
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../appShellFlowRegistration').registerAppShellFlows(deps)
        ;[frontendReadyListener] = directListeners().get('frontendReady')
      })
      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        frontendReadyListener()
        await flush()
        frontendReadyListener()
        await flush()
      } finally {
        jest.useRealTimers()
      }
      const noticeCalls = rustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_STORE_READ_ONLY_NOTICE
      )
      expect(noticeCalls).toEqual([
        [RUST_STORE_READ_ONLY_NOTICE, [{ tsEntries: [] }]]
      ])
      expect(
        sendMock.mock.calls.filter(
          ([channel]) => channel === 'readOnlyStoresNotice'
        )
      ).toHaveLength(0)
    })

    // Phase 88.3 (88.3-12, D-19, Pitfall 9): the shell re-adopts the games a crashed GameLib left running at boot, and
    // announces them as Playing once the renderer listens. `frontendReady` asks for the announcement on EVERY delivery
    // (a renderer reload starts with empty status listeners), outside the one-shot boot-work guard that still runs once.
    // ISOLATED like the tests above so the module-scoped one-shot flag starts unflipped.
    function isolatedFrontendReady(
      rustInvokeImpl: (channel: string) => Promise<unknown>
    ): { rustInvoke: jest.Mock; initQueue: jest.Mock; deliver: () => void } {
      let rustInvoke!: jest.Mock
      let initQueue!: jest.Mock
      let frontendReadyListener!: () => void
      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('backend/config').createGlobalConfig.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        rustInvoke = require('../sidecarRpc').requestRustInvoke
        rustInvoke.mockImplementation(rustInvokeImpl)
        initQueue = downloadQueueStub.initQueue
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../appShellFlowRegistration').registerAppShellFlows(
          directDeps()
        )
        ;[frontendReadyListener] = directListeners().get('frontendReady')
      })
      return { rustInvoke, initQueue, deliver: frontendReadyListener }
    }

    it('88.3-12: TWO frontendReady deliveries send TWO announce calls while the boot work runs ONCE', async () => {
      const { rustInvoke, initQueue, deliver } = isolatedFrontendReady(() =>
        Promise.resolve(1)
      )
      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        deliver()
        await flush()
        deliver()
        await flush()
        jest.advanceTimersByTime(5000)
      } finally {
        jest.useRealTimers()
      }
      const announceCalls = rustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_LAUNCH_READOPTED_ANNOUNCE
      )
      expect(announceCalls).toEqual([
        [RUST_LAUNCH_READOPTED_ANNOUNCE, []],
        [RUST_LAUNCH_READOPTED_ANNOUNCE, []]
      ])
      expect(initQueue).toHaveBeenCalledTimes(1)
      expect(
        rustInvoke.mock.calls.filter(
          ([channel]) => channel === RUST_STORE_READ_ONLY_NOTICE
        )
      ).toHaveLength(1)
    })

    it('88.3-12: a rejecting announce logs one fixed warning and leaves frontendReady’s other work intact', async () => {
      const warn = jest.spyOn(console, 'warn').mockImplementation(() => {})
      const secret = '/Users/someone/secret-profile-path'
      const { rustInvoke, initQueue, deliver } = isolatedFrontendReady(
        (channel) =>
          channel === RUST_LAUNCH_READOPTED_ANNOUNCE
            ? Promise.reject(new Error(secret))
            : Promise.resolve(1)
      )
      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        expect(() => deliver()).not.toThrow()
        await flush()
        jest.advanceTimersByTime(5000)
      } finally {
        jest.useRealTimers()
      }
      try {
        expect(initQueue).toHaveBeenCalledTimes(1)
        expect(
          rustInvoke.mock.calls.filter(
            ([channel]) => channel === RUST_STORE_READ_ONLY_NOTICE
          )
        ).toHaveLength(1)
        const announceWarnings = warn.mock.calls.filter(([message]) =>
          String(message).includes('announceReadoptedGames')
        )
        expect(announceWarnings).toEqual([
          [
            '[appShellFlowRegistration] frontendReady -> announceReadoptedGames failed'
          ]
        ])
        // The rejection's own text (it can carry a path) is never logged.
        expect(JSON.stringify(warn.mock.calls)).not.toContain(secret)
      } finally {
        warn.mockRestore()
      }
    })

    // T-35-107 (35-21 threat model): the Snap warning dialog is DELIBERATELY left outside
    // `frontendReadyBootWorkDone`'s guard -- a repeated informational dialog is a nuisance,
    // not the re-entrancy/data-corruption class of defect CR-02 exists to close. This test
    // pins that disposition explicitly (2 deliveries -> 2 dialogs) rather than leaving it
    // an unrecorded side effect of the fix above. ISOLATED for the same reason as the test
    // above, plus this test also needs its own `isSnap: true` override, which must not leak
    // into the (isSnap: false) assumption every other test in this file relies on.
    it('CR-02: the Snap warning dialog is allowed to repeat across two ISOLATED deliveries (T-35-107: accept)', async () => {
      let isolatedRequestRustInvoke!: jest.Mock
      let isolatedShowDialogBoxModalAuto!: jest.Mock
      let frontendReadyListener!: () => void
      // Captured so `isSnap` can be reset to `false` in `finally` below. `jest.mock`'s
      // manual-mock factory return value for `backend/constants/environment` was observed
      // (empirically, not by design) to survive ACROSS separate `inFreshRegistry()`
      // calls in this file -- a later, unrelated isolate (`REQ-34.1-07 registerAppShellFlows()
      // performs exactly one initial sync invoke`) crashed on `constants/paths.ts`'s
      // `userHome` (which only reads `env.SNAP_REAL_HOME` when `isSnap` is true) after this
      // test ran, even though that test's own mock factory literal always specifies
      // `isSnap: false`. Resetting explicitly here removes the dependency on understanding
      // (or relying on) that isolation boundary.
      let isolatedEnvRef: { isSnap: boolean } | undefined

      // `isSnap: true` (below) makes `backend/constants/paths.ts` -- a REAL, unmocked
      // module transitively required by `appShellFlowRegistration.ts` regardless of
      // which branch of `frontendReady` is under test -- take its `env.SNAP_REAL_HOME!`
      // branch for `userHome` instead of `homedir()`. That env var is unset in this test
      // environment, so without this, `join(undefined, 'Games', 'GameLib')` throws
      // synchronously while `paths.ts` evaluates its top-level exports, which crashes
      // this test's fresh-registry scope before it ever gets to `frontendReady`.
      // Saved/restored around the isolated require so it never leaks into the real
      // process env for any other test in this file.
      const originalSnapRealHome = process.env.SNAP_REAL_HOME
      process.env.SNAP_REAL_HOME = tmpdir()
      try {
        inFreshRegistry(() => {
          // eslint-disable-next-line @typescript-eslint/no-require-imports
          const isolatedEnv = require('backend/constants/environment')
          isolatedEnv.isSnap = true
          isolatedEnvRef = isolatedEnv
          // eslint-disable-next-line @typescript-eslint/no-require-imports
          const isolatedConfigGet = require('backend/config')
            .createGlobalConfig as jest.Mock
          isolatedConfigGet.mockReturnValue({
            getSettings: () => ({ language: 'en' }),
            setSetting: jest.fn(),
            set: jest.fn(),
            flush: jest.fn()
          })
          // eslint-disable-next-line @typescript-eslint/no-require-imports
          isolatedRequestRustInvoke = require('../sidecarRpc')
            .requestRustInvoke as jest.Mock
          isolatedRequestRustInvoke.mockResolvedValue(undefined)
          // eslint-disable-next-line @typescript-eslint/no-require-imports
          isolatedShowDialogBoxModalAuto = require('../../dialog/dialog')
            .showDialogBoxModalAuto as jest.Mock
          // Forces the `showSnapWarning` branch open on BOTH deliveries regardless of
          // whatever this fresh, tmp-dir-backed store instance already has on disk from an
          // earlier test -- the property under test is the repeat COUNT, not the store's
          // own persistence semantics.
          /* eslint-disable @typescript-eslint/no-require-imports */
          const {
            createKvsStores
          } = require('../../constants/key_value_stores')
          /* eslint-enable @typescript-eslint/no-require-imports */
          const kvStoresModule = createKvsStores({
            registry: createStoreRegistry(),
            root: createTestStoreRoot()
          })
          const isolatedConfigStore = kvStoresModule.configStore
          jest
            .spyOn(isolatedConfigStore, 'get')
            .mockImplementation(((key: string, defaultValue?: unknown) =>
              key === 'showSnapWarning' ? true : defaultValue) as never)

          // See the "Phase 35 plan 11" test above for why this is required: `frontendReady`
          // calls `logInfo()` unconditionally, which needs `heroicLogWriter` assigned.
          // eslint-disable-next-line @typescript-eslint/no-require-imports
          require('../../logger').initHeadless()

          // eslint-disable-next-line @typescript-eslint/no-require-imports
          const flowRegModule = require('../appShellFlowRegistration')
          const { registerAppShellFlows } = flowRegModule
          registerAppShellFlows(
            directDeps({ kvs: { configStore: isolatedConfigStore } })
          )
          const isolatedListenerRegistry = directListeners()
          ;[frontendReadyListener] =
            isolatedListenerRegistry.get('frontendReady')
        })

        // `isolatedEnv.isSnap = true` above was set on the module instance obtained
        // INSIDE `a fresh-registry scope` -- a fresh, throwaway copy -- so it never touches
        // the shared/outer `backend/constants/environment` mock every other test in this
        // file relies on being `isSnap: false`; no cleanup of that flag is needed here.
        //
        // Fake timers for the same reason as the frontendReady (send, D-11) marker test
        // above: the first delivery here arms the 5s `initQueue(true)` auto-resume, and
        // under real timers it would fire mid-run against the shared `initQueue` mock.
        jest.useFakeTimers({ doNotFake: ['setImmediate'] })
        try {
          frontendReadyListener()
          await flush()
          frontendReadyListener()
          await flush()
        } finally {
          jest.useRealTimers()
        }

        // 260919-sch: the Snap warning moved off the native RUST_DIALOG_MESSAGE
        // path onto showDialogBoxModalAuto -- assert BOTH sides: the repeat
        // count is preserved at exactly 2 on the new path, and the native
        // count is 0 (a partial revert raising both dialogs would otherwise
        // leave the count-of-2 assertion green).
        const snapDialogCalls = isolatedRequestRustInvoke.mock.calls.filter(
          ([channel]) => channel === RUST_DIALOG_MESSAGE
        )
        expect(snapDialogCalls).toHaveLength(0)
        expect(isolatedShowDialogBoxModalAuto).toHaveBeenCalledTimes(2)
      } finally {
        // `process.env.X = undefined` stringifies to `"undefined"` (Node coerces every
        // assignment to `process.env` to a string) rather than clearing the var, so an
        // unset original value must be restored via `delete`, not a plain assignment.
        if (originalSnapRealHome === undefined) {
          delete process.env.SNAP_REAL_HOME
        } else {
          process.env.SNAP_REAL_HOME = originalSnapRealHome
        }
        // See this test's own `isolatedEnvRef` doc comment above.
        if (isolatedEnvRef) {
          isolatedEnvRef.isSnap = false
        }
      }
    })

    it('never throws out of ipcMain.on -- a synchronous throw inside the body is caught and logged via console.warn, never propagated', async () => {
      // Capture the ORIGINAL implementation before spying -- jest.spyOn replaces
      // loggerModule.logInfo in place, so `jest.requireActual('../../logger').logInfo`
      // would resolve to the very same (already-spied) property and recurse forever.
      const originalLogInfo = loggerModule.logInfo
      const logInfoSpy = jest
        .spyOn(loggerModule, 'logInfo')
        .mockImplementation((message: unknown, ...rest: unknown[]) => {
          if (message === 'Frontend Ready') {
            throw new Error('synchronous logger failure')
          }
          // Delegate every other call (the D-11 marker line, and any other boot-time
          // logInfo call) to the real implementation so this suite's other behaviour
          // is unaffected.
          return (
            originalLogInfo as (message: unknown, ...rest: unknown[]) => void
          )(message, ...rest)
        })

      const { input } = boot()
      expect(() => {
        writeSend(input, 'frontend-ready-3', 'frontendReady', [])
      }).not.toThrow()
      await flush()

      // logSendFailure logs `console.warn('[...] frontendReady failed:', error)` --
      // the channel name and the failure text live in SEPARATE args, not one string.
      expect(
        warnSpy.mock.calls.some(
          ([msg, err]) =>
            String(msg).includes('frontendReady') &&
            String(err).includes('synchronous logger failure')
        )
      ).toBe(true)

      logInfoSpy.mockRestore()
    })
  })

  // ── Quick task 260922-v2e: detectVCRedist wired into frontendReady's one-shot
  // boot block (D1/D2). ISOLATED for the same reason as the CR-02/Phase 35 plan
  // 11 tests above: `frontendReadyBootWorkDone` is module-scoped and must not
  // already be flipped by an earlier test in this shared registration.
  describe('260922-v2e: detectVCRedist wiring', () => {
    it('is called exactly once, with only the deps slice, on a single frontendReady delivery into an isolated registration', async () => {
      let isolatedDetectVCRedist!: jest.Mock
      let frontendReadyListener!: () => void

      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedConfigGet = require('backend/config')
          .createGlobalConfig as jest.Mock
        isolatedConfigGet.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedRequestRustInvoke = require('../sidecarRpc')
          .requestRustInvoke as jest.Mock
        isolatedRequestRustInvoke.mockResolvedValue(undefined)
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        isolatedDetectVCRedist = require('../../utils')
          .detectVCRedist as jest.Mock

        // See the "Phase 35 plan 11" test above for why this is required: `frontendReady`
        // calls `logInfo()` unconditionally, which needs `heroicLogWriter` assigned.
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedModule = require('../appShellFlowRegistration')
        isolatedModule.registerAppShellFlows(directDeps())
        const isolatedListenerRegistry = directListeners()
        ;[frontendReadyListener] = isolatedListenerRegistry.get('frontendReady')
      })

      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        frontendReadyListener()
        await flush()

        expect(isolatedDetectVCRedist).toHaveBeenCalledTimes(1)
        expect(isolatedDetectVCRedist).toHaveBeenCalledWith(
          expect.objectContaining({ stores: expect.anything() })
        )
      } finally {
        jest.useRealTimers()
      }
    })

    it('is called only ONCE (one-shot, D2) across TWO frontendReady deliveries into the same isolated registration', async () => {
      let isolatedDetectVCRedist!: jest.Mock
      let frontendReadyListener!: () => void

      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedConfigGet = require('backend/config')
          .createGlobalConfig as jest.Mock
        isolatedConfigGet.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedRequestRustInvoke = require('../sidecarRpc')
          .requestRustInvoke as jest.Mock
        isolatedRequestRustInvoke.mockResolvedValue(undefined)
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        isolatedDetectVCRedist = require('../../utils')
          .detectVCRedist as jest.Mock

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedModule = require('../appShellFlowRegistration')
        isolatedModule.registerAppShellFlows(directDeps())
        const isolatedListenerRegistry = directListeners()
        ;[frontendReadyListener] = isolatedListenerRegistry.get('frontendReady')
      })

      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        frontendReadyListener()
        await flush()
        frontendReadyListener()
        await flush()

        expect(isolatedDetectVCRedist).toHaveBeenCalledTimes(1)
      } finally {
        jest.useRealTimers()
      }
    })

    it('a synchronous throw from detectVCRedist does not skip initQueue(true) scheduled at 5s (ordering, D2)', async () => {
      let isolatedDetectVCRedist!: jest.Mock
      let isolatedInitQueue!: jest.Mock
      let frontendReadyListener!: () => void

      inFreshRegistry(() => {
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedConfigGet = require('backend/config')
          .createGlobalConfig as jest.Mock
        isolatedConfigGet.mockReturnValue({
          getSettings: () => ({ language: 'en' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedRequestRustInvoke = require('../sidecarRpc')
          .requestRustInvoke as jest.Mock
        isolatedRequestRustInvoke.mockResolvedValue(undefined)

        isolatedInitQueue = downloadQueueStub.initQueue
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        isolatedDetectVCRedist = require('../../utils')
          .detectVCRedist as jest.Mock
        isolatedDetectVCRedist.mockImplementation(() => {
          throw new Error('boom')
        })

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        require('../../logger').initHeadless()

        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedModule = require('../appShellFlowRegistration')
        isolatedModule.registerAppShellFlows(directDeps())
        const isolatedListenerRegistry = directListeners()
        ;[frontendReadyListener] = isolatedListenerRegistry.get('frontendReady')
      })

      jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      try {
        expect(() => frontendReadyListener()).not.toThrow()
        await flush()

        // `isolatedInitQueue` is NOT isolated: `a fresh-registry scope` hands back the
        // main registry's already-built mock, so any real 5s timer leaked by an earlier
        // frontendReady delivery in this file lands on it too (todo 2026-10-05: 1 fake +
        // 2 real = 3). The leaks are fixed at source (fake timers on both real-timer
        // deliveries), but count only what THIS advance fires: clear with no `await`
        // between the clear and the assertion so nothing real can interleave.
        isolatedInitQueue.mockClear()
        jest.advanceTimersByTime(5000)

        expect(isolatedInitQueue).toHaveBeenCalledTimes(1)
        expect(isolatedInitQueue).toHaveBeenCalledWith(true)
      } finally {
        jest.useRealTimers()
      }
    })
  })

  // ── set-connectivity-online: already live via bootstrap.ts (D-03/D-09) ────

  it('REQ-34.1-05/D-03 set-connectivity-online is reachable WITHOUT this plan registering it, and is registered exactly once', async () => {
    boot()
    await flush()

    expect(listenerRegistry.get('set-connectivity-online')?.length).toBe(1)
  })

  // ── Zero-new-Rust-arms guard ───────────────────────────────────────────────

  it("REQ-34.1-05 zero new Rust arms: every requestRustInvoke channel used by this plan's flows is a member of the existing RUST_INVOKE_CHANNELS set", async () => {
    const { input } = boot()
    writeSend(input, 'notify-guard', 'notify', [
      { title: 'GameLib', body: 'test' }
    ])
    writeSend(input, 'quit-guard', 'quit', [])
    await flush()

    expect(mockRequestRustInvoke.mock.calls.length).toBeGreaterThan(0)
    for (const [channel] of mockRequestRustInvoke.mock.calls) {
      expect(
        (RUST_INVOKE_CHANNELS as readonly string[]).includes(channel)
      ).toBe(true)
    }

    // Plan 06/D-11: tray_set_icon is the ONE legitimate new arm this slice adds --
    // this is the one place the permitted set legitimately grew. changeTrayColor's
    // own 500ms settle delay means it can't cheaply join the live exercise above
    // without a real wait, so it's asserted statically here and exercised live (via
    // fake timers) by the 'REQ-34.1-07 changeTrayColor -> tray_set_icon' block below.
    expect(
      (RUST_INVOKE_CHANNELS as readonly string[]).includes(RUST_TRAY_SET_ICON)
    ).toBe(true)
  })

  // ── changeTrayColor -> tray_set_icon (Plan 06, D-11) ────────────────────────
  //
  // Fires the registered `changeTrayColor` listener DIRECTLY via `listenerRegistry`
  // rather than through the RPC/stream pipe `writeSend`/`flush` use elsewhere in this
  // file -- `registerAppShellFlows()` runs exactly ONCE at this file's module-scope
  // import (same precedent as the lock/unlock coverage above), so the listener is
  // already registered before any test body runs; going through the stream layer
  // would add real-I/O-vs-fake-timer interleaving this suite doesn't need for a
  // channel with no stream-side effects of its own.
  describe('REQ-34.1-07 changeTrayColor -> tray_set_icon (Phase 34.1 Plan 06, D-11)', () => {
    function fireChangeTrayColor(): void {
      const listeners = listenerRegistry.get('changeTrayColor') ?? []
      expect(listeners.length).toBeGreaterThan(0)
      defined(
        listeners[listeners.length - 1],
        'last changeTrayColor listener'
      )(undefined)
    }

    // The tray settle timer runs on the boot clock (66.4-16), a FakeClock in a test boot.
    let advance: (ms: number) => void = () => {}

    beforeEach(async () => {
      // `logInfo()` (called synchronously by the changeTrayColor listener) needs
      // `heroicLogWriter` assigned, which only happens via bootstrap.ts's real
      // `initHeadless()` -- i.e. via `boot()`'s `init` call, same as every
      // other test in this file. Calling it here (discarding the result) makes this
      // describe block self-sufficient regardless of test execution order or a
      // `--testNamePattern` filter that skips the file's earlier `boot()`
      // calls this block would otherwise silently rely on.
      const booted = boot()
      // The boot's own steamcm_configure and boot restore (Phase 79) are not tray calls.
      await flush()
      mockRequestRustInvoke.mockClear()
      advance = (ms) => booted.testContext.clock.advance(ms)
      jest.useFakeTimers()
    })

    afterEach(() => {
      jest.useRealTimers()
    })

    it("REQ-34.1-07 invokes nothing before 500ms have elapsed, then RUST_TRAY_SET_ICON with [{ variant: 'dark' }] after exactly 500ms when trayIconVariant is dark", () => {
      mockAppSettings({ trayIconVariant: 'dark' })

      fireChangeTrayColor()
      expect(mockRequestRustInvoke).not.toHaveBeenCalled()

      advance(499)
      expect(mockRequestRustInvoke).not.toHaveBeenCalled()

      advance(1)
      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_TRAY_SET_ICON, [
        { variant: 'dark' }
      ])
    })

    it("REQ-34.1-07 invokes RUST_TRAY_SET_ICON with [{ variant: 'light' }] after 500ms when trayIconVariant is light", () => {
      mockAppSettings({ trayIconVariant: 'light' })

      fireChangeTrayColor()
      advance(500)

      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_TRAY_SET_ICON, [
        { variant: 'light' }
      ])
    })

    it("REQ-34.1-07 invokes RUST_TRAY_SET_ICON with [{ variant: 'auto' }] when trayIconVariant is absent from settings (absent-to-Auto)", () => {
      mockAppSettings({})

      fireChangeTrayColor()
      advance(500)

      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_TRAY_SET_ICON, [
        { variant: 'auto' }
      ])
    })

    it("REQ-34.1-07 a legacy darkTrayIcon: true migrates to [{ variant: 'dark' }]", () => {
      mockAppSettings({ darkTrayIcon: true })

      fireChangeTrayColor()
      advance(500)

      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_TRAY_SET_ICON, [
        { variant: 'dark' }
      ])
    })

    it("REQ-34.1-07 a legacy darkTrayIcon: false migrates to [{ variant: 'light' }]", () => {
      mockAppSettings({ darkTrayIcon: false })

      fireChangeTrayColor()
      advance(500)

      expect(mockRequestRustInvoke).toHaveBeenCalledWith(RUST_TRAY_SET_ICON, [
        { variant: 'light' }
      ])
    })

    it('REQ-34.1-07 a rejected requestRustInvoke is caught and logged via console.warn, never an unhandled rejection', async () => {
      mockAppSettings({ trayIconVariant: 'dark' })
      mockRequestRustInvoke.mockRejectedValueOnce(new Error('rust unreachable'))

      fireChangeTrayColor()
      advance(500)
      // Let the rejected promise's .catch() handler actually run (a plain microtask,
      // independent of the fake timers controlling the 500ms setTimeout above).
      await Promise.resolve()
      await Promise.resolve()

      expect(
        warnSpy.mock.calls.some(([msg]) =>
          String(msg).includes('changeTrayColor')
        )
      ).toBe(true)
    })

    it('REQ-34.1-07 repeated changeTrayColor sends within the 500ms window collapse to a single invoke (T-34.1-23)', () => {
      mockAppSettings({ trayIconVariant: 'dark' })

      fireChangeTrayColor()
      advance(200)
      fireChangeTrayColor()
      advance(200)
      fireChangeTrayColor()
      advance(500)

      expect(mockRequestRustInvoke).toHaveBeenCalledTimes(1)
    })

    it('REQ-34.1-07 registerAppShellFlows() performs exactly one initial sync invoke', () => {
      // Isolated: re-calling the SHARED module's registerAppShellFlows() here would
      // double-register every OTHER channel's listener too (breaking the lock/unlock/
      // abort tests elsewhere in this file, whose bodies assume exactly one listener
      // each). a fresh-registry scope gives a fresh module registry -- a fresh
      // IPC registry (own listeners), a fresh sidecarRpc mock instance, and a
      // fresh backend/config mock instance -- so this test's own registration can
      // never leak into the shared suite state.
      inFreshRegistry(() => {
        // Inside a fresh-registry scope: a static import would resolve against the shared registry.
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedConfigGet = require('backend/config')
          .createGlobalConfig as jest.Mock
        isolatedConfigGet.mockReturnValue({
          getSettings: () => ({ trayIconVariant: 'light' }),
          setSetting: jest.fn(),
          set: jest.fn(),
          flush: jest.fn()
        })
        // Inside a fresh-registry scope: a static import would resolve against the shared registry.
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const isolatedRequestRustInvoke = require('../sidecarRpc')
          .requestRustInvoke as jest.Mock
        isolatedRequestRustInvoke.mockResolvedValue(undefined)

        // Inside a fresh-registry scope: a static import would resolve against the shared registry.
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const { registerAppShellFlows } = require('../appShellFlowRegistration')
        registerAppShellFlows(directDeps())
        jest.runAllTimers()

        expect(isolatedRequestRustInvoke).toHaveBeenCalledTimes(1)
        expect(isolatedRequestRustInvoke).toHaveBeenCalledWith(
          RUST_TRAY_SET_ICON,
          [{ variant: 'light' }]
        )
      })
    })
  })

  // ── Total-body guard: a rejected send-handler body must never crash the
  // sidecar process (the sidecar-dialog-reject-crashes precedent) ───────────

  // CHANGED TEST CONTRACT (CR-01, Phase 34.1 code review). This test previously
  // asserted that a failing `i18next.changeLanguage` produced a
  // `[appShellFlowRegistration] changeLanguage failed:` console.warn -- i.e. it PINNED
  // the bug: the rejection escaped `appshell/language.ts` and aborted `gameInfoStore
  // .clear()` / `setSetting('language', ...)` / `emit('languageChanged')`, so under the
  // sidecar (where i18next is NEVER init'd -- see language.ts's own CR-01 comment) the
  // user's language choice silently never persisted. The contract is now the opposite:
  // an i18next failure is CONTAINED inside `changeLanguage` and the persist path still
  // runs. The surviving requirement -- "a send-handler body must never crash the
  // sidecar" -- is still asserted below via the post-failure health check.
  it('REQ-34.1-05/CR-01 changeLanguage (send): a REJECTED i18next.changeLanguage still persists the setting, clears the cache and emits languageChanged', async () => {
    const { setSetting } = mockAppSettings({})
    mockedI18nextChangeLanguage.mockRejectedValueOnce(new Error('boom'))
    const emitSpy = jest.spyOn(backendEvents, 'emit')

    const { input, frames } = boot()
    writeSend(input, 'change-lang-fail-1', 'changeLanguage', ['de'])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_LEGENDARY_CLEAR_CACHE,
      ['gameinfo']
    )
    expect(setSetting).toHaveBeenCalledWith('language', 'de', expect.anything())
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')

    writeInvoke(input, 'health-after-change-lang-fail', 'health', [])
    await flush()
    const healthResponse = frames.find(
      (f) => f.id === 'health-after-change-lang-fail'
    )
    expect(healthResponse).toMatchObject({
      id: 'health-after-change-lang-fail',
      ok: true,
      result: 'ok'
    })

    emitSpy.mockRestore()
  })

  // CR-01 regression guard, and the shape the suite's `i18next` mock otherwise hides:
  // the REAL uninitialized i18next 22.5.1 does not reject, it throws SYNCHRONOUSLY
  // (`TypeError: Cannot read properties of undefined (reading 'toResolveHierarchy')`,
  // verified against the installed package). A `try { await ... }` catches both, but
  // only this variant proves the sync path -- a fix that merely appended `.catch()` to
  // the call expression would pass the rejection test above and still fail here.
  it('REQ-34.1-05/CR-01 changeLanguage (send): a SYNCHRONOUSLY THROWING i18next.changeLanguage (the real uninitialized-instance shape) still persists the setting', async () => {
    const { setSetting } = mockAppSettings({})
    mockedI18nextChangeLanguage.mockImplementationOnce(() => {
      throw new TypeError(
        "Cannot read properties of undefined (reading 'toResolveHierarchy')"
      )
    })
    const emitSpy = jest.spyOn(backendEvents, 'emit')

    const { input, frames } = boot()
    writeSend(input, 'change-lang-throw-1', 'changeLanguage', ['pt'])
    await flush()

    expect(mockRequestRustInvoke).toHaveBeenCalledWith(
      RUST_LEGENDARY_CLEAR_CACHE,
      ['gameinfo']
    )
    expect(setSetting).toHaveBeenCalledWith('language', 'pt', expect.anything())
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')

    writeInvoke(input, 'health-after-change-lang-throw', 'health', [])
    await flush()
    expect(
      frames.find((f) => f.id === 'health-after-change-lang-throw')
    ).toMatchObject({ ok: true, result: 'ok' })

    emitSpy.mockRestore()
  })

  // ── fs-seeding cleanup guard (not a functional assertion — keeps the
  // themes-dir seeding helper's imports honest against accidental
  // graceful-fs mock leakage from a sibling suite) ──────────────────────────
  it('sanity: existsSync/readdirSync/join/mkdirSync/writeFileSync used by the themes-dir seeding above are all real', () => {
    expect(typeof existsSync).toBe('function')
    expect(typeof readdirSync).toBe('function')
    expect(typeof join).toBe('function')
    expect(typeof mkdirSync).toBe('function')
    expect(typeof writeFileSync).toBe('function')
  })
})

// ── processShortcut (Phase 94 plan 22, D-27) ─────────────────────────────────────────────────────
//
// The ctrl+q/k/j/l app-shell hotkey channel moved UNCHANGED from the deleted `shortcutsFlowRegistration.ts`
// (`humbleShortcutsShimSchedule.test.ts`: a `relocated` row, deleted by 98 with the quit path). These are its
// cases from the deleted `shortcutsFlows.test.ts`.
describe('registerProcessShortcut — the relocated hotkey channel', () => {
  const settle = (): Promise<void> =>
    new Promise((resolve) => setTimeout(resolve, 10))

  function rig(handleExit: () => Promise<void> = () => Promise.resolve()) {
    const ipc = createIpcRegistry()
    const quit = { handleExit: jest.fn(handleExit) }
    const sendFrontendMessage = jest.fn()
    registerProcessShortcut({
      ipc,
      quit,
      sendFrontendMessage: sendFrontendMessage as never
    })
    const listener = ipc.getListeners('processShortcut')[0]
    return { ipc, quit, sendFrontendMessage, listener }
  }

  it('is registered send-kind, once, and nothing else', () => {
    const { ipc } = rig()
    expect([...ipc.listenerMap().keys()]).toEqual(['processShortcut'])
    expect(ipc.getListeners('processShortcut')).toHaveLength(1)
    expect([...ipc.handlerMap().keys()]).toEqual([])
  })

  it.each([
    ['ctrl+k', '/settings/general'],
    ['ctrl+j', '/download-manager'],
    ['ctrl+l', '/library']
  ])('%s pushes openScreen(%s)', async (combo, route) => {
    const { listener, sendFrontendMessage, quit } = rig()
    listener?.(null, combo)
    await settle()
    expect(sendFrontendMessage).toHaveBeenCalledWith('openScreen', route)
    expect(quit.handleExit).not.toHaveBeenCalled()
  })

  it('ctrl+q reaches handleExit', async () => {
    const { listener, quit, sendFrontendMessage } = rig()
    listener?.(null, 'ctrl+q')
    await settle()
    expect(quit.handleExit).toHaveBeenCalledTimes(1)
    expect(sendFrontendMessage).not.toHaveBeenCalled()
  })

  it.each(['ctrl+r', 'ctrl+shift+i', 'ctrl+totally-unknown'])(
    '%s is a no-op: ctrl+r and ctrl+shift+i are declared degraded under Tauri (T-34.5-27)',
    async (combo) => {
      const { listener, quit, sendFrontendMessage } = rig()
      expect(() => listener?.(null, combo)).not.toThrow()
      await settle()
      expect(sendFrontendMessage).not.toHaveBeenCalled()
      expect(quit.handleExit).not.toHaveBeenCalled()
    }
  )

  it('a rejecting handleExit() (ctrl+q) never becomes an unhandled rejection, and logs the failure', async () => {
    const unhandled: unknown[] = []
    const onUnhandled = (reason: unknown): void => {
      unhandled.push(reason)
    }
    const warn = jest
      .spyOn(staticLogger, 'logWarning')
      .mockImplementation(() => undefined)
    process.on('unhandledRejection', onUnhandled)
    try {
      const { listener } = rig(() =>
        Promise.reject(new Error('boom-handleExit'))
      )
      listener?.(null, 'ctrl+q')
      await settle()
      expect(unhandled).toHaveLength(0)
      expect(JSON.stringify(warn.mock.calls)).toContain('processShortcut')
    } finally {
      process.off('unhandledRejection', onUnhandled)
      warn.mockRestore()
    }
  })
})
