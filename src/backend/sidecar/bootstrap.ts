/**
 * Sidecar bootstrap module (Phase 27 Plan 02 — Task 2).
 *
 * The real process entry is `src/sidecar/index.ts` (bundled by `pnpm
 * build:sidecar` to `build/main/sidecar.js`, spawned by the Rust shell —
 * `src-tauri/src/main.rs`, 27-01), which imports `init` from this module and
 * calls it unconditionally.
 *
 * This module's ordering is load-bearing (spike 009's sharp edge): nothing in `src/` imports
 * `electron` (`meta/__tests__/electronAbsence.test.ts` gates that) and the `backend/platform`
 * facade is gone (66.3): module-scope path reads go through `./appPaths`, and the IPC registry
 * is built fresh by the 'host-services' boot step.
 */

// ---- Step 1: load the platform layer FIRST, before `./handlers` (below) pulls
//              in the backend module graph. --------------------------------
import {
  createOutboundHttpTracker,
  type OutboundHttpTracker
} from './outboundHttpRegistry'

import type { Readable, Writable } from 'node:stream'
import { existsSync } from 'graceful-fs'
import { join } from 'node:path'
import Backend from 'i18next-fs-backend'
import i18next from 'i18next'
import { removeLegacyZoomData } from './legacyZoomDataCleanup'
import { releaseOnStdinEof } from './stdinEofRelease'
import { READY_SENTINEL } from 'common/types/sidecarTransport'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'

// ---- Step 2: import the backend registration path — AFTER the platform import -------
// Importing `./handlers` registers nothing (D-08); the 'register-handlers' boot step calls it.

import { registerHandlers } from './handlers'
import { createHostServices, type HostServices } from '../host'
import { createIpcRegistry } from './ipcRegistry'
import { createStores } from '../stores/createStores'
import { createStoreRegistry } from '../stores/storeRegistry'
import {
  createStoreRoot,
  readStoreBootEnv,
  type StoreRoot
} from '../stores/storeRoot'
import type { BootServices } from '../services/types'
import type { ProcessGuards } from './processGuards'
import { createSidecarRpc, type SidecarRpc } from './sidecarRpc'
import { createSteamBottle } from '../storeManagers/steam/bottle'
import { crossoverHintWineBins } from '../storeManagers/steam/engine/crossoverBinDir'
// 34.5 gap cycle 4 plan 36 (developer-scoped Routing addition): the dev-only plaintext vault
// that this branch installs INSTEAD OF the two keyring stores below, when opted into. Import
// only — no module-scope call. See installDevSecretVault()'s own header for the full guardrail
// set; this file only decides WHICH arm runs and records which one did.
import { createDevSecretVault, type DevSecretVault } from './devSecretVault'
// Deviation (Rule 1 — bug, found live during the 33-05 install-hang gate,
// fix/steam-native-install-stability): `initOnlineMonitor()` was previously wired ONLY at
// `main.ts`'s `app.whenReady()`, which the headless sidecar never runs. With no init, `isOnline()`
// (backend/online_monitor.ts) read `undefined === 'online'` forever, so
// `downloadmanager/utils.ts`'s pre-install guard rejected EVERY Steam install instantly with
// "App offline, skipping install" even when fully online. Paired with the sidecar
// `net.isOnline()` stub (platform/index.ts) so the very first status check falls through to the
// real `pingSites()` ping instead of pinning `'offline'` permanently.
import { createOnlineMonitor } from '../online_monitor'
import { createSteamLaunchRuntime } from '../storeManagers/steam/steamLaunchRuntime'
import { createGogRuntime } from '../storeManagers/gog/gogRuntime'
import { createLegendaryRuntime } from '../storeManagers/legendary/legendaryRuntime'
import { createNileRuntime } from '../storeManagers/nile/nileRuntime'
import { createSteamInstallRuntime } from '../storeManagers/steam/steamInstallRuntime'
import type { OnlineMonitor } from '../online_monitor'
import { createAuthTriggerShim } from '../storeManagers/steam/session/authTriggerShim'
import { createSteamLibraryState } from '../storeManagers/steam/state'
import { hydrateSteamLibraryMirror } from '../storeManagers/steam/mirror/SteamLibraryMirror'
import { hydrateLegendaryLibraryMirror } from '../storeManagers/legendary/mirror/LegendaryLibraryMirror'
import { hydrateGogLibraryMirror } from '../storeManagers/gog/mirror/GogLibraryMirror'
import { gogLibrarySnapshot } from '../gogrust/libraryShims'
import { hydrateNileLibraryMirror } from '../storeManagers/nile/mirror/NileLibraryMirror'
import { nileLibrarySnapshot } from '../nilerust/libraryShims'
import { createSteamGameSessionState } from '../storeManagers/steam/gameSessionState'
// Deviation (Rule 3 — blocking, Phase 27 Plan 04): `backend/logger`'s
// `logInfo`/`logWarning`/`logError` (called throughout the REAL Steam
// read/action flow code Plan 04 wires up — e.g. library.ts's refresh()
// "Steam client not ready..." warning, games.ts's launch() "launching
// appId..." info line, buildSteamProtocolUrl's guard-rejection warning)
// dereference a module-private `heroicLogWriter` that is ONLY ever assigned
// by that module's exported `init()`/`initHeadless()`. The headless sidecar
// has no Electron-app startup hook, so every one of those log calls threw
// `Cannot read properties of undefined (reading 'logInfo')` the instant a
// real flow handler ran (discovered by Task 2's own end-to-end test). Uses
// `initHeadless()` (added by this same deviation, `backend/logger/index.ts`)
// rather than the real `init()` Electron's main process calls: `init()`
// pulls in the static global-config getter (assumes an already-initialized `userData`
// config file — a real Electron app guarantees this, this headless process
// does not) and fires a fire-and-forget system-info dump (shells out to
// hardware/binary-version probes; its async chain can outlive a short-lived
// caller, e.g. a test process tearing down before it resolves).
// `initHeadless()` assigns the SAME `heroicLogWriter` singleton via the
// SAME real `LogWriter` class, skipping only those two Electron-app-only
// side effects — not a reimplementation of logging itself.
import {
  initHeadless as initLogger,
  logInfo,
  logWarning,
  logError,
  logErrorSettled,
  flushLogForwarder,
  bindLogTransport,
  LogPrefix
} from '../logger'
import { createGlobalConfig } from '../config'
import { createGameConfigs } from '../game_config'
import { resolveAppInfo } from '../host/appInfo'
import { isPackagedSidecar } from './isPackagedSidecar'
import { readXdgUserDir } from './knownFolders'
import { homedir, release as osRelease, tmpdir } from 'os'
import {
  derivePaths,
  resolveAppDataDir,
  resolveKnownFolder
} from '../process/appPaths'
import { createAppContext } from '../process/context'
import type { AppContext, AppPaths } from '../process/context'
import type { LogSink } from '../process/types'
import { createIpcValidator } from './ipcValidation'
import { createAppRuntime } from '../appRuntime'
import { isSnap } from '../constants/environment'
import { createRunnerAdapter } from '../runnerAdapter'
import { createRunnerStreams } from '../runnerStream'
import { createSpawnAsync } from '../spawnAsync'
import { createSteamSessionShim } from '../storeManagers/steam/session/sessionShim'
import { runnerAbort, runnerKill } from '../launchrust/runner'
import { crossoverBinDirSync } from '../enginewine/twin'
import { createAbortRegistry } from '../utils/aborthandler/aborthandler'
import { createRustWindowRaiser } from '../launchrust/raise'

// ---- Step 3: start the RPC server, wire the transport, signal READY -------

/**
 * Boot is ONE ordered list of named steps that runs once per process (Phase 66 D-08).
 * `bootSidecar` runs the list over an `AppContext` built once at boot (D-01); there are no
 * per-block once-guard booleans and no module-level `i18nReady` promise any more. The old
 * guards existed only because tests called `init()` many times per module registry (a repeat
 * would stack another `ipcMain` listener, another `runOnceWhenOnline` registration, another
 * i18next init); a second boot now throws instead, and tests boot once per fresh registry.
 *
 * Ordering constraints each step records on itself, summarised: the logger step binds the processGuards sinks once (WR-04); secret stores and the online
 * monitor come after the RPC server and transport and before READY; register-handlers comes after the logger
 * (registration logs synchronously, C-04) and before rpc-server (no frame may arrive
 * before its channel exists). READY is the last boot step (98.4-08: the sign-in probe and the startup protocol URL are Rust's).
 *
 * 98.4-11: the boot jobs with a live effect (the release data and its two consumers, the store-user reconcile, the Rosetta probe, the
 * boot-facts and asset-root lines) are the shell's (`boot_native.rs`), and the 'app-folder' step (the heroic -> GameLib config-folder
 * move) is dropped, not ported: there are no users yet, so no legacy folder to move (D-09).
 *
 * 'stores' follows 'logger' and precedes 'config'; 'command-runner' follows 'config'.
 * (98.4-08: the 'store-managers' step is deleted with the TS store manager table.) They fill the per-boot `BootServices` from `prebuilt` or the identity
 * facades (66.1).
 *
 * Exit contract: no step may create an unref()-less handle or leave unbounded in-flight work.
 *
 * @public Consumed by sidecar tests through require() in a fresh module registry (D-08),
 * which knip cannot see.
 */
export const BOOT_STEP_NAMES = [
  'outbound-http-tracking',
  'logger',
  'sidecar-rpc',
  'host-services',
  'steam-session-state',
  'stores',
  'config',
  'secret-vault',
  'steam-bottle',
  'abort-registry',
  'app-runtime',
  'command-runner',
  'steam-user',
  'online-monitor-owner',
  'steam-launch-runtime',
  'steam-install-runtime',
  'gog-runtime',
  'legendary-runtime',
  'nile-runtime',
  'info-caches',
  'shell-exe-receipt',
  'i18n',
  'register-handlers',
  'rpc-server',
  'steam-library-mirror',
  'legendary-library-mirror',
  'gog-library-mirror',
  'secret-stores',
  'online-monitor',
  'legacy-zoom-cleanup',
  'ready-sentinel'
] as const

type BootStepName = (typeof BOOT_STEP_NAMES)[number]

/**
 * The slice of the entry-built process guards the boot needs: only the two late-bound log sink
 * setters (D-66.3-10). Never stored on `BootServices` or `AppContext`.
 */
type BootGuards = Pick<
  ProcessGuards,
  'setUnhandledRejectionLogSink' | 'setUncaughtExceptionLogSink'
>

interface BootIo {
  input: Readable
  output: Writable
  guards: BootGuards
}

/** Values one boot produces for later steps; created inside `bootSidecar`, one per boot. */
interface BootState {
  /**
   * The i18next init promise for this boot (D-02 area): the CAUGHT promise, not the raw `i18next.use(Backend).init(...)` one. If
   * the i18n step's own outer `try` throws before reaching `init(...)` this stays `Promise.resolve()`. Nothing awaits it since
   * 98.4-11: its one reader was the Rosetta check, which is the shell's now.
   */
  i18nReady: Promise<void>
  /**
   * Settles (never rejects) once the boot pull of Rust's Steam library (`steamlib_snapshot`, 89-15, D-13) has applied, or
   * has been given up on at its 5 s bound with the mirror left empty. Nothing awaits it at boot (a boot step is
   * synchronous and the next `steamLibraryChanged` frame fills an empty mirror), so a test can.
   */
  steamLibraryPulled: Promise<void>
  /**
   * Settles (never rejects) once the boot pull of Rust's Epic library (`legendary_library_snapshot`, 91.1-17, D-23) has applied, or
   * has been given up on at its 5 s bound with the mirror left empty. Nothing awaits it at boot, so a test can.
   */
  legendaryLibraryPulled: Promise<void>
  /**
   * Settles (never rejects) once the boot pull of Rust's GOG library (`gog_library_snapshot`, 92.1-06, D-14) has applied, or has
   * been given up on at its 5 s bound with the mirror left empty. Nothing awaits it at boot, so a test can.
   */
  gogLibraryPulled: Promise<void>
  /**
   * Settles (never rejects) once the boot pull of Rust's Amazon library (`nile_library_snapshot`, 92.3-07, D-14) has applied, or has
   * been given up on at its 5 s bound with the mirror left empty. Nothing awaits it at boot, so a test can.
   */
  nileLibraryPulled: Promise<void>
  /** The per-boot services, filled by the 'stores' and 'command-runner' steps. */
  services: Partial<BootServices>
  /**
   * The dev-only plaintext vault when this boot selected it ('secret-vault' step), else null. Held
   * here, not on `BootServices`: it is a selection input for the secret-store owners and the
   * 'secret-stores' step, never something a handler reads.
   */
  secretVault: DevSecretVault | null
  /**
   * This boot's outbound HTTP tracker ('outbound-http-tracking' step), read by 'rpc-server' for the
   * stdin-EOF release. Held here, not on `BootServices`: no handler reads it.
   */
  outboundHttp: OutboundHttpTracker | null
  /**
   * This boot's stdio transport ('sidecar-rpc' step): 'host-services' takes its bound send
   * functions, 'rpc-server' starts it. Held here, not on `BootServices`: the handlers reach the
   * transport through host services.
   */
  rpc: SidecarRpc | null
}

function requireHost(state: BootState): HostServices {
  const { host } = state.services
  if (!host) throw new Error('host-services step has not run')
  return host
}

function requireRpc(state: BootState): SidecarRpc {
  if (!state.rpc) throw new Error('sidecar-rpc step has not run')
  return state.rpc
}

function requireStoreRoot(state: BootState): StoreRoot {
  const { storeRoot } = state.services
  if (!storeRoot) throw new Error('stores step has not run')
  return storeRoot
}

function requireServices(state: BootState): BootServices {
  const {
    stores,
    storeRegistry,
    storeRoot,
    commandRunner,
    runnerStreams,
    runner,
    clock,
    spawnAsync,
    host,
    config,
    gameConfigs,
    paths,
    appInfo,
    onlineMonitor,
    steamLaunchRuntime,
    steamInstallRuntime,
    gogRuntime,
    legendaryRuntime,
    nileRuntime,
    infoCaches,
    aborts,
    appRuntime,
    windowRaiser,
    steamSession,
    steamBottle,
    steamUser
  } = state.services
  if (
    !stores ||
    !storeRegistry ||
    !storeRoot ||
    !commandRunner ||
    !runnerStreams ||
    !runner ||
    !clock ||
    !spawnAsync ||
    !host ||
    !config ||
    !gameConfigs ||
    !paths ||
    !appInfo ||
    !onlineMonitor ||
    !steamLaunchRuntime ||
    !steamInstallRuntime ||
    !gogRuntime ||
    !legendaryRuntime ||
    !nileRuntime ||
    !infoCaches ||
    !aborts ||
    !appRuntime ||
    !windowRaiser ||
    !steamSession ||
    !steamBottle ||
    !steamUser
  ) {
    const missing = (
      [
        'stores',
        'storeRegistry',
        'storeRoot',
        'commandRunner',
        'runnerStreams',
        'runner',
        'clock',
        'spawnAsync',
        'host',
        'config',
        'gameConfigs',
        'paths',
        'appInfo',
        'onlineMonitor',
        'steamLaunchRuntime',
        'steamInstallRuntime',
        'gogRuntime',
        'legendaryRuntime',
        'nileRuntime',
        'infoCaches',
        'aborts',
        'appRuntime',
        'windowRaiser',
        'steamSession',
        'steamBottle',
        'steamUser'
      ] as const
    ).filter((name) => !state.services[name])
    throw new Error(`boot services missing: ${missing.join(', ')}`)
  }
  return {
    stores,
    storeRegistry,
    storeRoot,
    commandRunner,
    runnerStreams,
    runner,
    clock,
    spawnAsync,
    host,
    config,
    gameConfigs,
    paths,
    appInfo,
    onlineMonitor,
    steamLaunchRuntime,
    steamInstallRuntime,
    gogRuntime,
    legendaryRuntime,
    nileRuntime,
    infoCaches,
    aborts,
    appRuntime,
    windowRaiser,
    steamSession,
    steamBottle,
    steamUser
  }
}

interface BootStep {
  name: BootStepName
  run(ctx: AppContext, io: BootIo, state: BootState): void
}

function runBootSteps(
  ctx: AppContext,
  io: BootIo,
  state: BootState,
  prebuilt: Partial<BootServices>
): void {
  const steps = buildBootSteps(prebuilt)
  const built = steps.map((step) => step.name).join(',')
  if (built !== BOOT_STEP_NAMES.join(',')) {
    throw new Error(`boot step list drifted from BOOT_STEP_NAMES: ${built}`)
  }
  for (const step of steps) step.run(ctx, io, state)
}

// The one sanctioned top-level `let` (D-08/D-13): boot runs once per process, by construction.
let booted = false

/**
 * Runs the ordered boot steps over an `AppContext` built once by the caller (D-01). Streams are
 * injectable (`stream.PassThrough` pairs under test). A second call in one process throws:
 * tests boot once per fresh module registry via `bootFresh()`.
 *
 * @public Consumed by sidecar tests through require() in a fresh module registry (D-08),
 * which knip cannot see.
 */
export function bootSidecar(
  ctx: AppContext,
  input: Readable,
  output: Writable,
  guards: BootGuards,
  prebuilt: Partial<BootServices> = {}
): BootServices {
  if (booted) {
    throw new Error(
      'sidecar boot already ran in this process (D-08): tests boot once per fresh module registry via bootFresh()'
    )
  }
  booted = true
  const state: BootState = {
    i18nReady: Promise.resolve(),
    steamLibraryPulled: Promise.resolve(),
    legendaryLibraryPulled: Promise.resolve(),
    gogLibraryPulled: Promise.resolve(),
    nileLibraryPulled: Promise.resolve(),
    services: {},
    secretVault: null,
    outboundHttp: null,
    rpc: null
  }
  runBootSteps(ctx, { input, output, guards }, state, prebuilt)
  return requireServices(state)
}

/**
 * The production path set, derived from the platform layer by `process/appPaths`.
 *
 * @public Consumed by sidecar tests through require() in a fresh module registry (D-08),
 * which knip cannot see.
 */
export function resolveAppPaths(): AppPaths {
  const home = homedir()
  const appData = resolveAppDataDir(process.platform, process.env, home)
  // Same body the platform delegate's getAppPath() has: never throws, resolves to cwd unpackaged.
  const appRoot = process.env.GAMELIB_APP_ROOT || process.cwd()
  const derived = derivePaths({
    appData,
    configRoot: appData,
    home,
    userHome: isSnap ? process.env.SNAP_REAL_HOME! : home,
    flatpakHome: process.env.XDG_DATA_HOME?.replace('/data', '') || home,
    appRoot,
    assetDir: isPackagedSidecar() ? 'build' : 'public',
    arch: process.arch,
    tempDir: tmpdir()
  })
  // `exe` is defined as an accessor after the spread: an object literal with a getter, spread into
  // another, would run the getter at build time.
  return Object.defineProperty(
    {
      ...derived,
      appRoot,
      appData,
      knownFolder: (name: 'desktop' | 'documents') =>
        resolveKnownFolder(
          name,
          process.platform,
          process.env,
          home,
          readXdgUserDir
        )
    },
    'exe',
    {
      // Lazy: unset GAMELIB_SHELL_EXE throws (T-34.5-02: an empty value must never be written into
      // a shortcut launch command), and boot must not die for a path only shortcut code reads.
      // Returned verbatim, never trimmed or existence-checked: the Tauri shell is the authority
      // for its own path.
      get: () => {
        const shellExe = process.env.GAMELIB_SHELL_EXE
        if (!shellExe) {
          throw new Error(
            '[process/appPaths] exe is unavailable: GAMELIB_SHELL_EXE was not set by the Tauri shell at spawn time'
          )
        }
        return shellExe
      },
      enumerable: true
    }
  ) as AppPaths
}

export function init(
  deps: { guards: BootGuards },
  input: Readable = process.stdin,
  output: Writable = process.stdout
): void {
  bootSidecar(
    createAppContext({
      platform: process.platform,
      paths: resolveAppPaths(),
      appInfo: resolveAppInfo({
        platform: process.platform,
        osRelease: osRelease(),
        isPackaged: isPackagedSidecar()
      }),
      log: createBackendLogSink(),
      baseEnv: process.env
    }),
    input,
    output,
    deps.guards
  )
}

function createBackendLogSink(): LogSink {
  return {
    info: (message) => logInfo(message, LogPrefix.Backend),
    warn: (message) => logWarning(message, LogPrefix.Backend),
    error: (message) => logError(message, LogPrefix.Backend)
  }
}

// Kept LAST in the file: `bootstrapWirings.test.ts` slices from `export function init(` to EOF
// to source-gate the call order of the steps below.
function buildBootSteps(prebuilt: Partial<BootServices>): BootStep[] {
  return [
    {
      name: 'outbound-http-tracking',
      run: (_ctx, _io, state) => {
        // Track outbound HTTP first, ahead of i18next/boot work, so boot-time requests
        // are tracked too and destroyed at stdin EOF (quick 261110-9w2). One tracker per boot
        // (66.4-15); its diagnostics_channel subscription is the only side effect.
        const outboundHttp = createOutboundHttpTracker()
        outboundHttp.install()
        state.outboundHttp = outboundHttp
      }
    },
    {
      name: 'logger',
      run: (_ctx, io) => {
        initLogger()
        // WR-04 (gap cycle 1): `processGuards.ts` has ZERO static imports so that
        // `src/sidecar/index.ts` can install the unhandledRejection guard as its FIRST
        // import, ahead of this module's own graph (and therefore ahead of
        // `../platform`). The price of that is a logger it cannot import, so the
        // sink is bound here instead -- the first moment `heroicLogWriter` exists. Before
        // this line the guard writes to stderr, which is the only safe channel that early
        // anyway. Adding an import of `logWarning` to `processGuards.ts` instead would
        // reintroduce the boot failure recorded in `727be5dbb`.
        io.guards.setUnhandledRejectionLogSink((message) =>
          logWarning(message, LogPrefix.Backend)
        )
        // D-35-10-01: the `uncaughtException` sibling guard, bound in the same window and
        // for the same WR-04 reason. `logError`, NOT `logWarning` -- this preserves the
        // severity of the Electron handler at `main.ts:618` that plan 35-14 deletes
        // (`logError(err, LogPrefix.Backend)`). A shared sink would have demoted every
        // uncaught exception to a warning. Before this line the guard writes to stderr.
        // Phase 72 D-04: returns the write promise (`logErrorSettled`, same severity) so the
        // now-fatal guard can await the flush before exiting.
        io.guards.setUncaughtExceptionLogSink((message) =>
          logErrorSettled(message, LogPrefix.Backend)
        )
      }
    },
    {
      name: 'sidecar-rpc',
      // The one transport instance of this boot (66.4-15, D-05): rustPending, the output stream
      // and the pre-start line buffer live in its closure. Construction opens no stream and
      // arms nothing; frames pushed before 'rpc-server' starts it are buffered and flushed on
      // start, as before. After 'logger' because the validator's sink is the logger (Phase 67
      // D-09: boundary rejections reach gamelib.log; ipcValidation avoids importing it).
      run: (ctx, _io, state) => {
        state.rpc = createSidecarRpc({
          validator: createIpcValidator({
            now: () => ctx.clock.now(),
            sink: (line) => logWarning(line, LogPrefix.Backend)
          })
        })
        // Phase 84 (FND-05): from here the general log rides this transport as `kind:"log"` frames.
        // Lines logged earlier wait in the forwarder's queue (capped) and are sent now; the frames
        // are held by the transport until 'rpc-server' attaches stdout.
        bindLogTransport(state.rpc.logTransport)
      }
    },
    {
      name: 'host-services',
      // Built once, right after the logger: the Tauri-native services that replace the Electron
      // facade. `host.ipc` is the one registry instance (66.1 C-WR-1: no split-brain), built here.
      run: (ctx, _io, state) => {
        const rpc = requireRpc(state)
        if (prebuilt.host) {
          state.services.host = prebuilt.host
          return
        }
        // 90-17: the transport goes straight through. Rust configures the Steam services itself from its own app
        // folder (90-14), so there is no configure step or gate on this side.
        state.services.host = createHostServices({
          platform: ctx.platform,
          ipc: createIpcRegistry(),
          requestRustInvoke: rpc.requestRustInvoke,
          requestOpenExternal: rpc.requestOpenExternal,
          pushFrontendMessage: rpc.pushFrontendMessage,
          openDetached: (url, onError) => ctx.runner.openDetached(url, onError),
          runSync: (cmd, argv, opts) => ctx.runner.runSync(cmd, argv, opts)
        })
      }
    },
    {
      name: 'steam-session-state',
      // Builds the one auth-trigger shim (Rust holds the gate and grant, D-10), library map and per-session game
      // maps of this boot (D-05, D-66.3-13). Pure in-memory construction: no I/O, timer or handle. Before 'stores' so the
      // SteamUser holder, bound in 'stores' and rebound in 'command-runner', and every ManagerDeps
      // carry the same instances.
      run: (_ctx, _io, state) => {
        state.services.steamSession = prebuilt.steamSession ?? {
          authTrigger: createAuthTriggerShim({
            requestRustInvoke: requireHost(state).requestRustInvoke
          }),
          libraryState: createSteamLibraryState(),
          gameSession: createSteamGameSessionState(state.services.host)
        }
      }
    },
    {
      name: 'stores',
      // Builds every store family against ONE per-boot registry (66.1 plan 25, A3); that registry
      // is what the name-keyed store RPC handlers resolve through. Store construction opens no
      // timer, watcher or handle.
      run: (ctx, _io, state) => {
        // Stores and registry are a pair: the registry the RPC handlers resolve through must be
        // the one the stores registered into. Take both from `prebuilt` or build both, so one
        // can never drift from the other (C-IN-4). The root joins them: prebuilt stores are
        // useless without the root they write and notify through, and the write handlers bind
        // the renderer push on it. A root given alone is honoured and the stores are built on it.
        if (!prebuilt.stores !== !prebuilt.storeRegistry) {
          throw new Error(
            'boot: prebuilt.stores and prebuilt.storeRegistry must be given together'
          )
        }
        if (prebuilt.stores && !prebuilt.storeRoot) {
          throw new Error(
            'boot: prebuilt.stores needs the prebuilt.storeRoot it was built on'
          )
        }
        // The one place a store directory is decided: every store resolves under it.
        // Phase 85 (FND-06, D-03): every store is a mirror over the shell's StoreHost, written as
        // ordered frames on this boot's stdout; what the shell reported about the stores it opened
        // (read-only, start-empty) arrives in the environment.
        const root =
          prebuilt.storeRoot ??
          createStoreRoot({
            userData: ctx.paths.userData,
            boot: readStoreBootEnv(),
            frameSink: requireRpc(state).storeFrameSink
          })
        state.services.storeRoot = root
        if (prebuilt.stores && prebuilt.storeRegistry) {
          state.services.stores = prebuilt.stores
          state.services.storeRegistry = prebuilt.storeRegistry
        } else {
          const registry = createStoreRegistry()
          state.services.stores = createStores({ registry, root })
          state.services.storeRegistry = registry
        }
      }
    },
    {
      name: 'config',
      run: (ctx, _io, state) => {
        // Placement is load-bearing: AFTER 'logger' and 'stores', BEFORE 'command-runner' and
        // 'i18n'. This builds the process's first-ever global-config read, and the
        // config-version-upgrade path (config.ts:145/152) can itself call `logInfo`/`logError`
        // synchronously, which throws while `heroicLogWriter` is unset (same ordering reason as
        // `initOnlineMonitor()`'s placement comment below).
        // configBootOrder.test.ts pins it.
        // createGlobalConfig() reads config.json the shell migrated at boot (85-15; the shell owns
        // the settings family, no flag since 85-21) and writes nothing here: the shell also writes a
        // fresh profile's config.json and brings the store/config.json settings mirror in line with it
        // before this process starts (98.1-04). The per-game registry holds its instances
        // in its closure and reads global defaults through the config built here. Both only read
        // the settings documents, through the store root's mirror (settingsDocs.ts), and keep no
        // copy between reads (98.1-06).
        const config =
          prebuilt.config ??
          createGlobalConfig({
            root: requireStoreRoot(state),
            paths: prebuilt.paths ?? ctx.paths
          })
        state.services.config = config
        state.services.gameConfigs =
          prebuilt.gameConfigs ??
          createGameConfigs({
            config,
            root: requireStoreRoot(state),
            paths: prebuilt.paths ?? ctx.paths
          })
        state.services.paths = prebuilt.paths ?? ctx.paths
        state.services.appInfo = prebuilt.appInfo ?? ctx.appInfo
      }
    },
    {
      name: 'secret-vault',
      // Decides, once, whether this boot uses the dev-only plaintext vault (D-66.3-01, T-66.3-56).
      // After 'logger' (the vault logs) and before every secret owner. Local file I/O only, no
      // RPC, so it needs no transport; the keyring arm needs none at construction either.
      run: (ctx, _io, state) => {
        state.secretVault = createDevSecretVault(ctx.paths)
      }
    },
    {
      name: 'steam-bottle',
      // Builds the one Steam bottle helper instance of this boot (D-05, D-66.3-15), replacing the
      // static bottle-stores holder. Needs the bottle config store ('stores') and the global
      // config ('config'); construction reads and writes nothing, so it adds no I/O to boot.
      run: (ctx, _io, state) => {
        const { stores, config } = state.services
        if (!stores) throw new Error('boot: stores step must run first')
        if (!config) throw new Error('boot: config step must run first')
        state.services.steamBottle =
          prebuilt.steamBottle ??
          createSteamBottle({
            stores,
            config,
            paths: ctx.paths,
            // Resolve the host's transport at call time.
            crossover: {
              // The synchronous lookup is the twin of Rust's `resolve_bin_dir_sync` (87-56b, D-24).
              resolveCrossoverBinDir: (opts) =>
                crossoverBinDirSync(
                  ctx.paths.userHome,
                  crossoverHintWineBins(opts ?? {})
                ) ?? undefined
            }
          })
      }
    },
    {
      name: 'abort-registry',
      // Builds the abort-controller registry and the Wine window raiser of this boot (D-05, 66.4-13).
      // No I/O, no timer, no handle: the raiser is the Rust shim (88.3-13) and arms nothing here.
      // After 'steam-bottle', before 'command-runner' (which registers its commands in it).
      // Stdin EOF aborts the registry
      // ('rpc-server' wires releaseOnStdinEof) after pausing the download queue.
      run: (_ctx, _io, state) => {
        // An abort of an id no local controller holds is forwarded to Rust's runner (88.2-21, D-02): a runner run's abort id
        // answers there. Read the host lazily, it exists only after boot.
        state.services.aborts =
          prebuilt.aborts ??
          createAbortRegistry({
            forwardAbort: (id) =>
              runnerAbort(
                { requestRustInvoke: requireHost(state).requestRustInvoke },
                id
              ).then(Boolean)
          })
        // The window raiser is Rust's (88.3-13, D-21): the raise loop runs in the shell as a Helper, this is its sidecar end.
        state.services.windowRaiser =
          prebuilt.windowRaiser ??
          createRustWindowRaiser({
            transport: () => requireHost(state),
            warn: (message) => logWarning(message, LogPrefix.Steam)
          })
      }
    },
    {
      name: 'app-runtime',
      // Builds the app runtime of this boot (D-05, 66.4-17): event bus and frontend-ready flag. The launch
      // single-flight glue left it in 90.2-25: the flight table is Rust's (88.3-18, D-04), and so is every
      // launch that enters it.
      // Construction only: no I/O, no timer, no listener. After 'abort-registry', before
      // every consumer of the bus.
      run: (_ctx, _io, state) => {
        state.services.appRuntime = prebuilt.appRuntime ?? createAppRuntime()
      }
    },
    {
      name: 'command-runner',
      run: (ctx, _io, state) => {
        const { aborts } = state.services
        if (!aborts)
          throw new Error('command-runner step ran before abort-registry')
        state.services.runner = prebuilt.runner ?? ctx.runner
        state.services.clock = ctx.clock
        // Every wine command and every spawnAsync child is Rust's (88.2-21, D-02, D-30): both adapters share the one stream
        // table the shell's `runnerOutput` and `runnerSpawned` frames feed (`registerRunnerOutputListener`, handlers.ts). The
        // host is read lazily, it exists only after boot; nothing here starts a timer, a watcher or a child.
        const runnerStreams =
          prebuilt.runnerStreams ??
          createRunnerStreams({
            kill: (streamId) =>
              runnerKill(
                { requestRustInvoke: requireHost(state).requestRustInvoke },
                streamId
              )
          })
        state.services.runnerStreams = runnerStreams
        state.services.commandRunner =
          prebuilt.commandRunner ??
          createRunnerAdapter({
            get requestRustInvoke() {
              return requireHost(state).requestRustInvoke
            },
            streams: runnerStreams,
            flushLogs: flushLogForwarder
          })
        // The same stream table: a spawnAsync caller's `onOutput` and abort ride the same frames and kill as a wine command's.
        state.services.spawnAsync =
          prebuilt.spawnAsync ??
          createSpawnAsync({
            get requestRustInvoke() {
              return requireHost(state).requestRustInvoke
            },
            streams: runnerStreams
          })
      }
    },
    {
      name: 'steam-user',
      // Builds the one Steam session shim of this boot (D-05, D-66.3-16, P-01): the `steamUser` slot
      // name is kept, the class is gone. The shim holds no lease (98.3-14) and reads one config key; the session, token and
      // sign-in policy are Rust's (`gamelib-steamsvc`). Before 'rpc-server'.
      // Construction connects nothing and arms no timer: the Rust CM session is lazy.
      run: (_ctx, _io, state) => {
        const { stores } = state.services
        if (!stores) throw new Error('boot: stores step must run first')
        state.services.steamUser =
          prebuilt.steamUser ?? createSteamSessionShim({ stores })
      }
    },
    {
      name: 'online-monitor-owner',
      // Builds the one monitor of this boot (D-05): since 98-09 a read-only mirror of the Rust connectivity owner. Construction does no I/O:
      // the frame listener and the seed call belong to the 'online-monitor' step (start()), whose position after rpc-server and before
      // READY is load-bearing. ManagerDeps carries the slice.
      run: (_ctx, _io, state) => {
        const host = requireHost(state)
        const monitor: OnlineMonitor =
          prebuilt.onlineMonitor ??
          createOnlineMonitor({ ipc: host.ipc, rust: host })
        state.services.onlineMonitor = monitor
      }
    },
    {
      name: 'steam-launch-runtime',
      // Builds the one Steam launch-path runtime of this boot (D-05, 66.4-06): the DRM / overlay runner
      // registry, the DRM-mode notice latch and the platform-capture chain (the bottle process monitors and
      // the bottled-Steam raise loop are Rust's since 96.3). Construction allocates empty collections only:
      // no I/O, no timer, no handle, so nothing here can hold the sidecar open at stdin EOF. After
      // 'online-monitor-owner' so ManagerDeps carries it.
      run: (_ctx, _io, state) => {
        state.services.steamLaunchRuntime =
          prebuilt.steamLaunchRuntime ?? createSteamLaunchRuntime()
      }
    },
    {
      name: 'steam-install-runtime',
      // Builds the one Steam install runtime of this boot (D-05, 66.4-09): the shared-redist lock table,
      // the unattended-update marker, the notice seq and the adoption push state (S29; the depot appinfo
      // order tap and the Rust depot job registry left with depot/ and depotRust/ in 90.1-26). Construction
      // allocates empty maps and counters only: no I/O, no timer, no handle, so the sidecar exit contract
      // holds. After 'steam-launch-runtime' so ManagerDeps carries it.
      run: (_ctx, _io, state) => {
        state.services.steamInstallRuntime =
          prebuilt.steamInstallRuntime ?? createSteamInstallRuntime()
      }
    },
    {
      name: 'gog-runtime',
      // Builds the one GOG runtime of this boot (D-05, 66.4-10, 92.1-16): the read-only mirror of Rust's GOG library, and
      // nothing else. Construction allocates an empty collection only: no I/O, no timer, no handle, so the sidecar exit
      // contract holds. After 'steam-install-runtime' so ManagerDeps carries it.
      run: (_ctx, _io, state) => {
        state.services.gogRuntime = prebuilt.gogRuntime ?? createGogRuntime()
      }
    },
    {
      name: 'legendary-runtime',
      // Builds the one Legendary runtime of this boot (D-05, 66.4-11): the in-memory library, installed
      // and account-game collections plus the e2e legendary stub slot. Construction allocates empty
      // collections only: no I/O, no timer, no handle. After 'gog-runtime'.
      run: (_ctx, _io, state) => {
        state.services.legendaryRuntime =
          prebuilt.legendaryRuntime ?? createLegendaryRuntime()
      }
    },
    {
      name: 'nile-runtime',
      // Builds the one Nile runtime of this boot (D-05, 66.4-11): the login-data single-flight and the
      // e2e nile stub slot. No I/O, no timer, no handle. After 'legendary-runtime'.
      run: (_ctx, _io, state) => {
        state.services.nileRuntime = prebuilt.nileRuntime ?? createNileRuntime()
      }
    },
    {
      name: 'info-caches',
      // Builds the info caches of this boot (D-05, 66.4-12). None is left in TypeScript: HowLongToBeat credentials are
      // Rust's (86-21) and system information with its pci.ids caches is Rust's (88.1-18), so the record is empty.
      // No I/O, no timer, no handle. After 'nile-runtime'.
      run: (_ctx, _io, state) => {
        state.services.infoCaches = prebuilt.infoCaches ?? {}
      }
    },
    {
      name: 'shell-exe-receipt',
      run: () => {
        // ---- Boot-time receipt logging (Phase 34.5 G-3, plan 34.5-18) -----------
        // Logs the GAMELIB_SHELL_EXE value the SIDECAR ACTUALLY RECEIVED, not what the Rust shell's
        // own `eprintln!` at main.rs:1231 CLAIMS it sent (that line only ever reaches the shell
        // process's own stderr -- the `pnpm tauri:dev` terminal -- never `gamelib.log`). The child's
        // own observation is strictly stronger evidence: it proves what appPaths can actually see,
        // not merely what the parent set on the spawn call. `34.5-LIVE-GATE.md` precondition 5 cites
        // this exact prefix (`GAMELIB_SHELL_EXE received=`) as its evidence source -- the gate's
        // re-run reads it from here, not the terminal.
        //
        // Reads `process.env.GAMELIB_SHELL_EXE` directly rather than the `exe` path accessor,
        // which THROWS on an unset/empty value (T-34.5-01) -- this diagnostic must report an unset
        // value, never crash boot trying to report it. Placement (after `initLogger()` above, before
        // `output.write(READY_SENTINEL)` below) is load-bearing per the standing
        // `sidecar-console-and-logger-are-invisible` finding: anything logged before `initLogger()`
        // throws into a swallowed rejection, and the sidecar's stdout IS the RPC pipe, so `console.*`
        // is invisible too. Wrapped in try/catch -- a diagnostic must never fail boot (T-34.5-G3-02).
        try {
          const shellExeReceived = process.env.GAMELIB_SHELL_EXE
          if (shellExeReceived) {
            logInfo(
              `[bootstrap] GAMELIB_SHELL_EXE received=${shellExeReceived}`,
              LogPrefix.Backend
            )
          } else {
            logWarning(
              '[bootstrap] GAMELIB_SHELL_EXE received=<UNSET>',
              LogPrefix.Backend
            )
          }
        } catch (error) {
          logWarning(
            `[bootstrap] Failed to log GAMELIB_SHELL_EXE receipt: ${error}`,
            LogPrefix.Backend
          )
        }
      }
    },
    {
      name: 'i18n',
      run: (ctx, _io, state) => {
        // Reads the config the 'config' step built (placement rationale lives on that step).
        try {
          const settings = requireServices(state).config.getSettings()
          const localesDir = join(ctx.paths.publicDir, 'locales')
          // Loud-not-silent locale resolution (publicdir-getapppath-chunking gotcha family):
          // under the sidecar, the app root (`GAMELIB_APP_ROOT`) resolves to `process.cwd()`,
          // not a packaged asar root -- so the packaged-build half of this path cannot be
          // proven by jest and is a named deferred-UAT item. If the resolved directory is
          // absent, warn loudly naming the resolved path rather than silently falling back --
          // i18next's own `fallbackLng`/key-return behavior below is still strictly better than
          // the current permanent `undefined`.
          //
          // Phase 34.5 plan 34.5-18 (G-3): this check was, for a long time, the ONLY member of
          // this family in the codebase -- and it stopped short. The implication ("publicDir can
          // be wrong under the sidecar") was known here but never generalised past `locales/` to
          // every other publicDir-relative consumer, most costly `bin/` (the runner binaries) --
          // that gap cost live-gate items 1/2/3 (`spawn ./{legendary,gogdl,nile} ENOENT`,
          // `34.5-LIVE-GATE.md`'s "Root cause" section, the fourth recurrence of this family). The
          // boot-time asset-root self-check above generalises this exact pattern to `publicDir`
          // itself and every bundled runner binary, run earlier in `init()` than this block so it
          // cannot be outrun by a login attempt.
          if (!existsSync(localesDir)) {
            logWarning(
              `[bootstrap] i18next locales directory not found at "${localesDir}" -- backend-side translated strings will fall back to their keys`,
              LogPrefix.Backend
            )
          }
          // Assigned to `i18nReady` (Block F, quick-260908-k3x) -- see that variable's own
          // declaration comment for why the CAUGHT promise, not the raw one, is what's held.
          state.i18nReady = i18next
            .use(Backend)
            .init({
              backend: {
                // quick-260925-bq4: `addPath` used to sit here as
                // join(publicDir,'locales','{{lng}}','{{ns}}'). Nothing in this init
                // sets `saveMissing`, so it was never reached -- and once `{{lng}}`
                // became a BCP-47 tag it would have pointed at a `pt-BR` directory
                // that does not exist. Removed rather than "fixed", for the same
                // reason quick task 260901-b8z removed the renderer's copy: a dead
                // option pointing at a plausible-looking path is a trap.
                allowMultiLoading: false,
                // A function, not '{{lng}}': the resolved code is now the BCP-47 tag
                // while the directory keeps its shipped name. NOTE the signature --
                // i18next-fs-backend 2.6.0 calls loadPath with SCALARS
                // (`loadPath(language, namespace)`, :52-53), whereas
                // i18next-http-backend in the renderer passes ARRAYS. The two call
                // sites are deliberately not identical.
                loadPath: (language: string, namespace: string) =>
                  join(
                    ctx.paths.publicDir,
                    'locales',
                    ...localeFileSegments(language, namespace)
                  )
              },
              debug: false,
              returnEmptyString: false,
              returnNull: false,
              fallbackLng: 'en',
              // `lng` + `supportedLngs` as one unit (quick-260925-bq4) -- see
              // i18nextLanguageOptions' header for why they must stay in step.
              ...i18nextLanguageOptions(settings.language),
              // Plan 34.6-19 (REQ-34.6-05, T-34.6-51): fork strings live in their
              // own `gamelib` namespace (public/locales/{{lng}}/gamelib.json),
              // upstream Heroic strings stay in `translation`.
              //
              // The `supportedLngs` list above is shared with the renderer's own
              // i18next init (`src/frontend/index.tsx`) via `common/languages` --
              // that divergence risk is closed structurally, not by convention.
              // quick-260925-bq4 tightened this further: `lng` and `supportedLngs`
              // now arrive together from `i18nextLanguageOptions()`, so the two
              // inits cannot drift on either half independently, and
              // `languages.realI18next.test.ts` exercises that same function rather
              // than a hand-rolled copy of these options.
              //
              // The `ns`/`defaultNS` pair below is NOT mirrored in the renderer,
              // and that is correct, not a gap: `src/frontend/index.tsx`'s init
              // sets no `ns`/`defaultNS` at all, because the renderer loads the
              // `gamelib` namespace lazily via `useTranslation('gamelib')`
              // (react-i18next's `loadNamespaces`), used at `src/frontend/App.tsx:189`
              // and ~30 further call sites. Do not "fix" this by copying `ns` into
              // the renderer's init.
              ns: ['translation', 'gamelib'],
              defaultNS: 'translation'
            })
            .then(() => undefined)
            .catch((error) => {
              logWarning(
                `[bootstrap] i18next initialization failed: ${error}`,
                LogPrefix.Backend
              )
            })
        } catch (error) {
          logWarning(
            `[bootstrap] Failed to read settings for i18next initialization: ${error}`,
            LogPrefix.Backend
          )
        }
      }
    },
    {
      name: 'register-handlers',
      // Closures only: installs channel handlers, creates no timer, watcher, socket or child.
      run: (ctx, _io, state) => {
        const services = requireServices(state)
        registerHandlers({
          log: ctx.log,
          services
        })
      }
    },
    {
      name: 'rpc-server',
      run: (_ctx, { input, output }, state) => {
        requireRpc(state).start(input, output, requireServices(state).host.ipc)
        const services = requireServices(state)
        const outboundHttp = state.outboundHttp
        if (!outboundHttp)
          throw new Error('outbound-http-tracking step has not run')
        releaseOnStdinEof(input, {
          outboundHttp,
          aborts: services.aborts
        })
      }
    },
    {
      name: 'steam-library-mirror',
      // Phase 89 (89-15, D-01, D-13): the sidecar's Steam library is a read-only mirror of Rust's owner. Frames fill it as the
      // owner changes; this one pull catches it up on what changed before the listener existed. After 'rpc-server', because
      // the answer comes back over the stream that step starts, and after 'steam-session-state', which builds the mirror.
      // One rustInvoke raced against a 5 s bound (timer cleared and unref'd); on a timeout or an error the mirror starts
      // empty and one line is logged. Started, not awaited: a boot step is synchronous and the shell sends a full frame when
      // the sidecar says READY, so a late or lost pull costs nothing.
      run: (_ctx, _io, state) => {
        const services = requireServices(state)
        state.steamLibraryPulled = hydrateSteamLibraryMirror(
          services.host,
          services.steamSession.libraryState.library
        )
      }
    },
    {
      name: 'legendary-library-mirror',
      // Phase 91.1 (91.1-17, D-23): the sidecar's Epic library is a read-only mirror of Rust's owner. Frames fill it as the owner
      // changes; this one pull catches it up on what changed before the listener existed. After 'rpc-server' (the answer comes back
      // over the stream that step starts) and 'legendary-runtime', which builds the mirror. One rustInvoke raced against a 5 s
      // bound (timer cleared and unref'd); on a timeout or an error the mirror starts empty and one line is logged. Started, not
      // awaited, as the Steam pull is: a boot step is synchronous and the shell sends a full frame when the sidecar says READY, so
      // a late or lost pull costs nothing (sidecar exit contract half 2: no unbounded in-flight work at boot).
      run: (_ctx, _io, state) => {
        const services = requireServices(state)
        state.legendaryLibraryPulled = hydrateLegendaryLibraryMirror(
          services.host,
          services.legendaryRuntime.mirror
        )
      }
    },
    {
      name: 'gog-library-mirror',
      // Phase 92.1 (92.1-06, D-14): the sidecar's GOG library is a read-only mirror of Rust's owner. Frames fill it as the owner
      // changes; this one pull catches it up on what changed before the listener existed. After 'rpc-server' (the answer comes
      // back over the stream that step starts) and 'gog-runtime', which builds the mirror. One rustInvoke raced against a 5 s
      // bound (timer cleared and unref'd); on a timeout or an error the mirror starts empty and one line is logged. Started, not
      // awaited, as the Steam and Epic pulls are: a boot step is synchronous and the shell sends a full frame when the sidecar
      // says READY, so a late or lost pull costs nothing (sidecar exit contract half 2: no unbounded in-flight work at boot).
      run: (_ctx, _io, state) => {
        const services = requireServices(state)
        state.gogLibraryPulled = hydrateGogLibraryMirror(
          () => gogLibrarySnapshot(services.host),
          services.gogRuntime.mirror
        )
        // The Amazon mirror's pull (92.3-07, D-14), the same bounded race, started beside it and not awaited either. 'nile-runtime'
        // builds the mirror, and it runs before this step.
        state.nileLibraryPulled = hydrateNileLibraryMirror(
          () => nileLibrarySnapshot(services.host),
          services.nileRuntime.mirror
        )
      }
    },
    {
      name: 'secret-stores',
      run: (_ctx, _io, state) => {
        // Phase 87 (D-06, D-17, 87-31): DXMT's three listeners (`wineVersionInstalled`,
        // `wineVersionUninstalled`, `releasesInfoReady`) are Rust's now. The wine manager calls it after an
        // install and a remove, and `wine_releases_info_ready` starts its bounded boot update, so DXMT has
        // one owner and no boot wiring here.
        //
        // Phase 90 (90-17): the Steam arm is gone. The Steam token store slot, its configure calls and the orphaned
        // `refreshToken` cleanup left with the sidecar's token handling: the refresh token is Rust's alone (D-10,
        // T-90-52).
        //
        // Phase 94 (94-30, D-18): the Humble arm is gone too. The sidecar's keyring-backed Humble secret store and
        // the dev vault's Humble slots are deleted: Rust owns the session cookie and the CSRF token (the keyring, or
        // the `DevVaultHumbleSecretSource` for a dev vault run), and the one-time plaintext migration is Rust's
        // (`humble_secrets::start_humble_migration`, which skips a dev-vault run). SteamGridDB and ITAD (Phase 86,
        // 86-15 and 86-17, D-26) left earlier the same way. The sidecar holds no secret now.
        //
        // What stays is the receipt: the `[bootstrap] secret stores: ` line is what `34.5-UNTESTED-ITEMS.md`'s
        // `U-34.5-01` row keys its retirement condition off, so a live `gamelib.log` can prove which arm a given
        // gate run used (the vault's own file creation and guardrails are in 'secret-vault', local file I/O only).
        // Placement stays after 'rpc-server', as it was when this step read the keyring.
        if (state.secretVault) {
          logInfo('[bootstrap] secret stores: dev-vault', LogPrefix.Backend)
        } else {
          logInfo('[bootstrap] secret stores: keyring', LogPrefix.Backend)
        }
      }
    },
    {
      name: 'online-monitor',
      run: (_ctx, _io, state) => {
        // Placement is load-bearing (fix/steam-native-install-stability, 33-05 live-gate gap): must run AFTER startRpcServer() so the
        // mirror's `connectivityMirror` listener and its seed call have a live transport, and BEFORE the READY_SENTINEL write below.
        // Since 98-09 the monitor is a read-only mirror of the Rust connectivity owner (start() registers one frame listener and sends
        // one bounded seed request; it creates no timer or handle, so exit is still by event-loop drain at stdin EOF). Rust sets the
        // engine's online flag itself, in process, on every change; nothing here writes it any more.
        const { onlineMonitor } = requireServices(state)
        onlineMonitor.start()
      }
    },
    // 91.2-28: the Rust watcher (legendary_watch) is the only installed.json watcher; the TS file goes in 91.2-14.
    // 92.1-10: the stranded GOG playtime lock clear is Rust's (`playtime::clear_stranded_lock`, inside the boot init).
    {
      name: 'legacy-zoom-cleanup',
      run: (ctx) => {
        // Legacy Zoom Platform data removal (quick-261029-toq). After `initLogger()` (it logs).
        // Fire-and-forget: never awaited before READY, never rejects, creates no handle (see the
        // module header for the sidecar exit-contract reasoning).
        void removeLegacyZoomData(ctx.paths.userData)
      }
    },
    // 92.1-10: the queued GOG playtime drain is Rust's (`playtime::drain_when_online`, from the boot task and the online transition).
    // GOG presence is Rust's too, the `disableGOGPresence` change included (98.1-05: the settings write starts it).
    {
      name: 'ready-sentinel',
      run: (_ctx, { output }) => {
        output.write(`${READY_SENTINEL}\n`)
      }
    }
  ]
}
