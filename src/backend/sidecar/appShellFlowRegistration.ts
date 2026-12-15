/**
 * Curated app-shell channel registration (Phase 34.1 Plan 04,
 * D-03/D-08/D-09/D-13, REQ-34.1-05/REQ-34.1-09/REQ-34.1-12).
 *
 * Registers the 19 sidecar-routed app-shell channels (6 invoke + 13 send) onto platformApi's
 * `ipcMain` recorder, importing the REAL `backend/appshell/*` functions
 * extracted by Plan 34.1-02 unchanged (mirrors `installFlowRegistration.ts`'s
 * / `settingsFlowRegistration.ts`'s own objective — prove the real logic runs
 * behind the new transport, not a reimplementation):
 *
 *   invoke (6, `deps.ipc.handle`):
 *     - `getLoginBackground` -> `appshell/themes.ts` (the custom-theme and
 *       Custom CSS reads beside it were removed in quick 261031-bst)
 *     - `getAppManagementStatus` (quick 261026-b9r) -> `appshell/appManagement.ts`
 *       create-and-unlink probe inside the CrossOver bundle (macOS only)
 *     - `getHeroicVersion` is NOT registered here: the Rust native router
 *       serves it (`src-tauri/src/native_router.rs`, Phase 83 D-01)
 *     - `getLatestReleases`/`getCurrentChangelog` -> `appshell/releases.ts`
 *       (`main.ts:765/767`)
 *     - `getWebviewPreloadPath` -> a declared-empty `''` (D-12: Tauri has no
 *       `<webview>` tag, the login-webview story is Phase 34.4's, Phase 33
 *       D-09 already recorded `session` as an accepted gap)
 *     - `trayResolveRunner` (Phase 35 Plan 06, D-06) -> resolves a bare
 *       appName to its `Runner` for the Tauri tray's recent-game launch.
 *       Called by the RUST SHELL, not the renderer — the same
 *       IPC-registry `handle` direction as `bootstrap.ts`'s `handleProtocolUrl`.
 *       Since Phase 35 Plan 06 persisted `runner` onto `RecentGame`, this is
 *       a LEGACY FALLBACK only: entries written after that change carry their
 *       runner and skip this channel entirely. It is kept because every
 *       pre-existing install's `games.recent` is full of entries that do not
 *       carry one, and stranding those is worse than a probe
 *
 *   send (14, `deps.ipc.on`):
 *     - `openAppManagementSettings` (quick 261026-b9r) -> opens ONLY the
 *       fixed Privacy_AppBundles URL (no renderer-supplied URL); `relaunchApp`
 *       -> `deps.appState.relaunch()` then `deps.appState.quit()`, the same pair `resetHeroic` uses
 *     - `changeLanguage` -> `appshell/language.ts` (`main.ts:526-528`)
 *     - `notify` -> `backend/dialog/dialog`'s `notify()` (`main.ts:538`),
 *       reaching `platformApi.Notification` -> the existing
 *       `notification_show` rustInvoke arm (Phase 33)
 *     - `dialogDisplayed` -> the boot's `dialogs.displayAcks.acknowledge()` (`dialog/displayAck`) (renderer ack that a showDialog frame is on screen)
 *     - `quit` -> `backend/utils`'s `handleExit()` (`main.ts:680`), reaching
 *       `platformApi.app.exit()` -> the existing `app_exit` rustInvoke arm
 *     - `openWebviewPage` -> thin
 *       `platformApi.shell.openExternal` wirings (`openWebviewPage` gated by
 *       `assertOpenableExternalUrl`, Phase 72 D-07), reaching the existing
 *       `open_external` rustInvoke arm
 *     - `abort` -> `callAbortController(id)`, imported directly from
 *       `utils/aborthandler/aborthandler.ts` (`main.ts:15` shape) — NOT via
 *       `utils/ipc_handler.ts` (D-09 below)
 *     - `lock`/`unlock` -> `platformApi.deps.appState.wakeLock.start()`/`.stop()`,
 *       mirroring `main.ts:618-644`'s module-scope `powerId`/`displaySleepId`
 *       guards exactly — an accepted Phase 33 D-08 logged no-op, carried
 *       forward unchanged (D-13)
 *     - `setTitleBarOverlay` -> a logged no-op (D-13): no native overlay
 *       survives D-06's own-buttons-everywhere choice under Tauri
 *     - `frontendReady` (D-11, Plan 05, REQ-34.6-04/07/13) -> a deliberate
 *       subset of `main.ts:560-601`: `logSendHandlerReached` (the send-kind
 *       observable), the `logInfo('Frontend Ready', ...)` equivalent, and the
 *       `isSnap`/`isCLINoGui` branches. Still EXCLUDES `handleProtocol(...)`;
 *       the 5s `initQueue(true)` auto-resume is no longer excluded — it was
 *       PORTED here in Phase 35 plan 11 — see the module docstring's
 *       dedicated D-11 paragraph above. NOT byte-equivalent to `main.ts`'s
 *       registration shape: `main.ts:560` used `addOneTimeListener` (once-
 *       semantics) for the WHOLE handler; this port used a repeating
 *       `deps.ipc.on` and, once plan 35-11 moved boot work inside it, that
 *       divergence became reachable (CR-02, `35-REVIEW.md`, closed by plan
 *       35-21 — see `frontendReadyBootWorkDone`'s doc comment below for the
 *       restored one-shot guarantee, scoped to the boot half only)
 *
 * A `send` channel registered with `deps.ipc.handle` (or the reverse) fails
 * 100% SILENTLY at runtime (Phase 31 Pitfall 2) — every registration below
 * was cross-checked against `main.ts`'s own `addHandler`/`addListener` call
 * for that exact channel before being written.
 *
 *   - `changeTrayColor` (Plan 06, D-11) -> reads `trayIconVariant` from
 *     `GlobalConfig` and forwards `{ variant }` to the real Tauri tray via the
 *     `tray_set_icon` rustInvoke arm -- THE SLICE'S ONLY NEW RUST ARM. Mirrors
 *     `tray_icon.ts:51`'s 500ms settle delay and its own module-level timer
 *     (never stacks unbounded timers, T-34.1-23). `registerAppShellFlows()`
 *     also performs one initial, fully-guarded sync so the tray's startup
 *     light-variant default gets corrected without waiting on a user toggle.
 *
 * Deliberately does NOT register:
 *   - The ten D-01 window-chrome channels (`minimizeWindow`/`maximizeWindow`/
 *     `unmaximizeWindow`/`closeWindow`/`isMaximized`/`isMinimized`/
 *     `isFullscreen`/`setFullscreen`/`isFrameless`/`setZoomFactor`) — D-02:
 *     the sidecar registers nothing for them, the preload short-circuit means
 *     any sidecar registration would be unreachable dead code.
 *   - `createNewWindow`, `showAboutWindow`, and `gamepadAction` — plans
 *     34.1-05/07 own these as from-scratch Tauri work, not extraction.
 *   - `set-connectivity-online` — already live via `bootstrap.ts`'s
 *     `initOnlineMonitor()` call (Phase 33); `platformApi`'s
 *     the IPC registry's listener map holds an ARRAY per channel, so a second
 *     `deps.ipc.on` registration here would make `setStatus('online')` fire
 *     twice per message.
 *
 * D-09 (curated-import discipline, carried forward from Phase 30 D-08): no
 * file under `src/backend/sidecar/` may import the real `electron` module.
 * `abort` currently lives in `utils/ipc_handler.ts`, which ALSO registers
 * slice-6/8 channels (`getLegendaryVersion`, `getSystemInfo`,
 * `hasExecutable`, …) at import time — side-effect-importing that whole file
 * would prematurely drag those import graphs into this slice's sidecar
 * bundle. `callAbortController` is therefore imported directly from its own
 * declaration module instead, and only the one channel this slice owns is
 * re-registered here.
 *
 * D-11 (Phase 34.6 Plan 05, REQ-34.6-04/07/13): `frontendReady` (send-kind,
 * `preload/api/misc.ts:93`'s `makeListenerCaller` — NOT invoke-kind, contrary
 * to `IPC-PORT-INVENTORY.md`'s prior claim) is registered here as
 * `deps.ipc.on`, calling `logSendHandlerReached('frontendReady')`
 * (`./sendChannelObservable.ts`) as its FIRST statement — the only proof
 * available that a send-kind handler ran at all, since a send channel fails
 * silently with no reject and no timeout. The body is a DELIBERATE SUBSET of
 * `main.ts:560-601`'s original: it excludes `handleProtocol(...)` (the
 * sidecar already delivers cold-start deep links via
 * `bootstrap.ts`'s `deliverStartupProtocolUrl` and serves warm ones via
 * `registerProtocolUrlHandler` — re-running it here would double-handle a
 * `gamelib://` link). That exclusion still stands and is proven
 * behaviourally by `appShellFlows.test.ts` (mocked `handleProtocol`,
 * asserted not called) — not merely asserted in this comment.
 *
 * The 5-second `initQueue(true)` boot-time auto-resume was ALSO excluded here
 * until Phase 35 plan 11, deferred by SEAM's Phase 32 D-05 (referred to in
 * the plan text as "Phase 33 D-04"). It is now PORTED, because `main.ts` —
 * the only other carrier of that call — is deleted at plan 35-14, and the
 * two blockers that justified the deferral were both measured CLOSED. The
 * full reasoning, with the documents that establish each status, lives on the
 * call itself in the `frontendReady` body below rather than being duplicated
 * here. It is proven behaviourally by `appShellFlows.test.ts` (mocked
 * `initQueue`, asserted called exactly once with `true` under fake timers --
 * including across TWO `frontendReady` deliveries into the same registration,
 * `frontendReadyBootWorkDone`'s one-shot guard being exactly what makes that
 * true; see CR-02, `35-REVIEW.md`, closed by plan 35-21).
 *
 * `detectVCRedist()` (quick 260922-v2e) is the second, and so far last, member
 * of the boot-work half guarded by `frontendReadyBootWorkDone` -- ported from
 * `main.ts:296`'s `detectVCRedist(mainWindow)` (deleted in 5643c7583^; finding
 * A7, quick 260906-gej). It runs immediately after the `initQueue(true)`
 * `setTimeout` is scheduled, not inside its callback, and is wrapped in its
 * own try/catch (`logSendFailure('frontendReady -> detectVCRedist', error)`)
 * so a synchronous throw from it can never skip the auto-resume scheduling
 * above it. Its own powershell probe is independently bounded (see
 * `VC_REDIST_PROBE_TIMEOUT_MS` in `backend/utils.ts`). Proven behaviourally by
 * `appShellFlows.test.ts`'s `260922-v2e: detectVCRedist wiring` describe block
 * (mocked `detectVCRedist`, asserted called exactly once with no arguments,
 * including across two deliveries into the same isolated registration, and
 * that a synchronous throw from it does not prevent `initQueue(true)` firing).
 *
 * Uses platformApi's own `ipcMain` directly (not `backend/ipc`'s typed
 * `addHandler`/`addListener`) — `backend/ipc.ts` itself imports the real
 * `electron` module.
 *
 * Every `send`-kind body below is wrapped so a rejected/thrown failure logs
 * rather than propagates — an unhandled rejection from a `send` handler
 * crashes the sidecar process. `sidecar/processGuards.ts` (Phase 34.2 Plan
 * 09) now installs a process-level `unhandledRejection` guard, but that is
 * defence-in-depth only — it does not replace this try/catch-at-the-body
 * discipline (see the `sidecar-dialog-reject-crashes` precedent).
 */

import type { Dialogs } from '../host/dialogs'
import type { AppRuntimeSlice } from 'backend/appRuntime'
import i18next from 'i18next'

import { isSnap, isCLINoGui, isMac } from '../constants/environment'
import { getLoginBackground } from '../appshell/themes'
import {
  getLatestReleasesForStartup,
  getCurrentChangelogEntry
} from '../appshell/releases'
import { changeLanguage } from '../appshell/language'
import {
  getAppManagementStatus,
  APP_MANAGEMENT_SETTINGS_URL
} from '../appshell/appManagement'
import {
  notify,
  showDialogBoxModalAuto,
  type DialogBoxDeps,
  type NotifyDeps
} from '../dialog/dialog'
import { detectVCRedist } from '../utils'
import { assertOpenableExternalUrl } from './openPolicy'
import type { AbortRegistry } from '../utils/aborthandler/aborthandler'
import type { GlobalConfigSlice } from '../config'
import { logInfo, logWarning, LogPrefix } from '../logger'
import type { MirrorRegistry } from '../stores/mirrorCell'
// Phase 35 plan 11: boot-time download-queue auto-resume, ported from
// `main.ts:613` before that file is deleted at plan 35-14. See the
// `frontendReady` handler below for the full contingency analysis.
import type { DownloadQueue } from '../downloadmanager/downloadqueue'
import type {
  BootServices,
  Stores,
  StoreManagers,
  QuitHandler
} from '../services/types'
import type { IpcRegistry } from './ipcRegistry'
import type { AppState } from '../host/appState'
import type { OpenExternal } from '../host/openExternal'
import type { AppPaths } from '../process/context'
import type { HostServices, RequestRustInvoke } from '../host'
import type { Clock, TimerHandle } from '../process/types'
import {
  RUST_STORE_READ_ONLY_NOTICE,
  RUST_TRAY_SET_ICON
} from '../../common/types/sidecarTransport'
import {
  migrateTrayIconVariant,
  trayIconWireArgs
} from '../../common/trayIconVariant'
import { logSendHandlerReached } from './sendChannelObservable'
import { engineDialogDisplayed } from '../enginewine/launch'
import { steambridgeDialogDisplayed } from '../storeManagers/steam/session/bridgeShims'
import { announceReadoptedGames } from '../launchrust/funnel'

/** The prefix of an ack id Rust's engine dialogs issue (`gamelib-engine` `launch::dialogs`); the TS table's ids never start with it. */
const ENGINE_ACK_PREFIX = 'engine:'

/** The prefix of an ack id the Rust head's dialogs issue (`gamelib-steambridge` `head::prod::HEAD_ACK_PREFIX`); neither the TS table's ids nor the engine's start with it. */
const HEAD_ACK_PREFIX = 'head:'

function logSendFailure(channel: string, error: unknown): void {
  console.warn(
    `[appShellFlowRegistration] ${channel} failed:`,
    error instanceof Error ? error.message : String(error)
  )
}

/**
 * The app-shell registration's per-boot state (66.4-16, D-05): the one-shot guards, the held
 * wake-lock ids and the tray colour settle timer, owned by one boot instead of this module.
 * Built by the 'app-shell-state' boot step; construction arms nothing.
 *
 * Exit contract: the tray timer runs on the boot clock (unref'd by default, D-04). The
 * wake-lock ids name assertions held by the Rust shell (`wakeLock.start` is a rustInvoke), not
 * a handle in this process, so nothing here can keep the sidecar alive and stdin EOF needs no
 * release (the shell that owns the assertion is the one that closed the pipe).
 */
export interface AppShellState {
  /** D-12: logged once, never silent -- see `getWebviewPreloadPath`. True the first time only. */
  claimWebviewPreloadWarning(): boolean
  /**
   * CR-02 (35-REVIEW.md, plan 35-21): `frontendReady`'s boot-time download-queue auto-resume
   * (and, since 260922-v2e, `detectVCRedist`) must run at most once per boot. Returns true to
   * the first caller only; flipped BEFORE the caller schedules anything, so two synchronous
   * deliveries in the same tick cannot both observe `true`. The observability/dialog half of
   * `frontendReady` is allowed to repeat (T-35-107) and does not consult this.
   */
  claimFrontendReadyBootWork(): boolean
  /** Mirrors main.ts:615-617's own guards: the held 'prevent-app-suspension' id, if any. */
  readonly powerId: number | undefined
  /** The held 'prevent-display-sleep' id, if any. */
  readonly displaySleepId: number | undefined
  holdPower(id: number): void
  holdDisplaySleep(id: number): void
  releasePower(): number | undefined
  releaseDisplaySleep(): number | undefined
  /**
   * changeTrayColor's 500ms settle timer (mirrors tray_icon.ts:51): re-arming clears and
   * reschedules so repeated sends never stack timers (T-34.1-23).
   */
  armTrayColorTimer(fn: () => void, ms: number): void
  /** Clears a pending tray colour timer. */
  stop(): void
}

export function createAppShellState(deps: { clock: Clock }): AppShellState {
  let webviewPreloadPathWarned = false
  let frontendReadyBootWorkDone = false
  let powerId: number | undefined
  let displaySleepId: number | undefined
  let trayColorTimer: TimerHandle | undefined
  return {
    claimWebviewPreloadWarning() {
      if (webviewPreloadPathWarned) return false
      webviewPreloadPathWarned = true
      return true
    },
    claimFrontendReadyBootWork() {
      if (frontendReadyBootWorkDone) return false
      frontendReadyBootWorkDone = true
      return true
    },
    get powerId() {
      return powerId
    },
    get displaySleepId() {
      return displaySleepId
    },
    holdPower(id) {
      powerId = id
    },
    holdDisplaySleep(id) {
      displaySleepId = id
    },
    releasePower() {
      const id = powerId
      powerId = undefined
      return id
    },
    releaseDisplaySleep() {
      const id = displaySleepId
      displaySleepId = undefined
      return id
    },
    armTrayColorTimer(fn, ms) {
      if (trayColorTimer) deps.clock.clear(trayColorTimer)
      trayColorTimer = deps.clock.setTimeout(fn, ms)
    },
    stop() {
      if (trayColorTimer) deps.clock.clear(trayColorTimer)
      trayColorTimer = undefined
    }
  }
}

/**
 * Read `trayIconVariant` from `GlobalConfig` (migrated from the legacy `darkTrayIcon` boolean
 * when absent) and forward it as `{ variant }` to the real Tauri tray via the
 * `tray_set_icon` rustInvoke arm (Plan 06, D-11; quick 260930-lyk). Fully guarded: a `GlobalConfig` read
 * failure or a rejected `requestRustInvoke` both log and return — a tray sync must never
 * crash the sidecar (the `sidecar-dialog-reject-crashes` precedent).
 */
function syncTrayIcon(
  config: Pick<GlobalConfigSlice, 'getSettings'>,
  requestRustInvoke: RequestRustInvoke
): void {
  try {
    const variant = migrateTrayIconVariant(config.getSettings())
    requestRustInvoke(RUST_TRAY_SET_ICON, trayIconWireArgs(variant)).catch(
      (error) => logSendFailure('changeTrayColor', error)
    )
  } catch (error) {
    logSendFailure('changeTrayColor', error)
  }
}

/** How long `quit` waits for the shell to answer the store flush (85-11): the one budget for it. */
const STORE_FLUSH_AT_QUIT_MS = 2000

/** Narrow dependency slice for `registerAppShellFlows` (66.1, D-01). */
export interface AppShellFlowDeps
  extends DialogBoxDeps, NotifyDeps, AppRuntimeSlice<'events' | 'protocol'> {
  managers: Pick<StoreManagers, 'library'>
  /** The boot's in-app dialog display-ack table the `dialogDisplayed` channel resolves (66.4-18). */
  dialogs: Pick<Dialogs, 'showErrorBox' | 'showMessageBox' | 'displayAcks'>
  /** The boot's store mirrors: `quit` waits for the shell to have applied their writes (85-11). */
  storeMirrors: Pick<MirrorRegistry, 'flushStores'>
  /** The boot-owned abort registry the `abort` channel signals (66.4-13). */
  aborts: Pick<AbortRegistry, 'call'>
  downloadQueue: Pick<DownloadQueue, 'initQueue'>
  quit: Pick<QuitHandler, 'handleExit'>
  stores: Pick<Stores, 'kvs' | 'legendary'>
  config: Pick<GlobalConfigSlice, 'getSettings' | 'setSetting'>
  ipc: Pick<IpcRegistry, 'handle' | 'on'>
  paths: Pick<AppPaths, 'publicDir'>
  /** This boot's app-shell state instance ('app-shell-state' step, 66.4-16). */
  appShell: AppShellState
  openExternal: Pick<OpenExternal, 'openExternal'>
  /** The boot's sidecar -> Rust request leg (tray icon sync, 66.4-15). */
  requestRustInvoke: RequestRustInvoke
  appState: Pick<
    AppState,
    'raiseMainWindowForInAppDialog' | 'relaunch' | 'quit' | 'wakeLock'
  >
  /** The boot process runner (66.2); consumers converted by 66.2-11. */
  runner: BootServices['runner']
  /** Default `false`; handlers.ts sets it under Jest (see the docstring above). */
  skipInitialTraySync?: boolean
}

/**
 * Registers the app-shell channels, 6 invoke and 13 send (19; the census total of this file is one higher
 * since Phase 94 plan 22 moved the `processShortcut` hotkey here, see `registerProcessShortcut`). Called once from
 * `handlers.ts` — this
 * module owns no side effects at import time beyond the imports above; the
 * caller decides when registration onto the handler registry happens.
 *
 * `deps.skipInitialTraySync` (sidecar-init-rustinvoke-leak, default `false`): lets
 * `handlers.ts`'s own top-level, import-time-triggered call suppress the one-shot boot-time
 * `tray_set_icon` correction under Jest, without changing this function's behavior for any
 * caller that invokes it directly (see the call site below for the full rationale).
 */
export function registerAppShellFlows(deps: AppShellFlowDeps): void {
  // ── invoke (6) ─────────────────────────────────────────────────────────
  // Was 8 under the original Phase 34.1 D-01 set; `getLoginBackground` is a
  // later addition (user-selectable Manage Accounts background artwork), and
  // `getHeroicVersion` moved to the Rust native router in Phase 83 (83-03).
  // `getCustomThemes`/`getThemeCSS`/`getCustomCSS` removed in quick 261031-bst.

  deps.ipc.handle('getLoginBackground', async () => getLoginBackground(deps))

  // Quick 261026-b9r: the probe only runs when invoked (never at boot).
  deps.ipc.handle('getAppManagementStatus', async () =>
    getAppManagementStatus({ requestRustInvoke: deps.requestRustInvoke })
  )

  deps.ipc.handle('getLatestReleases', async () =>
    getLatestReleasesForStartup(deps)
  )

  deps.ipc.handle('getCurrentChangelog', async () =>
    getCurrentChangelogEntry(deps)
  )

  deps.ipc.handle('getWebviewPreloadPath', async () => {
    if (deps.appShell.claimWebviewPreloadWarning()) {
      console.warn(
        "[appShellFlowRegistration] getWebviewPreloadPath(): declared-empty return (D-12) -- Tauri has no <webview> tag; the login-webview story is Phase 34.4's"
      )
    }
    return ''
  })

  // ── send (14) ─────────────────────────────────────────────────────────

  deps.ipc.on('changeLanguage', (_event: unknown, ...args: unknown[]) => {
    changeLanguage(deps, args[0] as string).catch((error) =>
      logSendFailure('changeLanguage', error)
    )
  })

  deps.ipc.on('notify', (_event: unknown, ...args: unknown[]) => {
    try {
      notify(deps, args[0] as { title: string; body: string })
    } catch (error) {
      logSendFailure('notify', error)
    }
  })

  // The renderer echoes the correlation id of a showDialog frame once the dialog is on screen
  // (see ../dialog/displayAck.ts). An unknown or repeated id is ignored. An id that starts with
  // `engine:` is one Rust's engine dialogs issued (87-50), and one that starts with `head:` is one the Rust head issued
  // (97.3-05): each is forwarded to Rust, which logs the display; every other id is the TS table's own and is acknowledged there.
  deps.ipc.on('dialogDisplayed', (_event: unknown, ...args: unknown[]) => {
    try {
      const ackId = args[0]
      if (typeof ackId === 'string' && ackId.startsWith(ENGINE_ACK_PREFIX)) {
        engineDialogDisplayed(deps, ackId).catch((error) =>
          logSendFailure('dialogDisplayed', error)
        )
        return
      }
      if (typeof ackId === 'string' && ackId.startsWith(HEAD_ACK_PREFIX)) {
        steambridgeDialogDisplayed(deps, ackId).catch((error) =>
          logSendFailure('dialogDisplayed', error)
        )
        return
      }
      deps.dialogs.displayAcks.acknowledge(ackId)
    } catch (error) {
      logSendFailure('dialogDisplayed', error)
    }
  })

  deps.ipc.on('quit', () => {
    // Live-gate marker (todo 2026-10-05 cmd-q-and-red-x): proves the shell's routed quit frame
    // landed in the sidecar, before handleExit() can block on the pending-operations confirm.
    logSendHandlerReached('quit')
    // Durability parity at quit (Phase 85): every store write the sidecar has sent is applied by
    // the shell before the exit is asked for. `flushStores` never rejects and its deadline timer
    // is unref'd, so a missing peer costs at most STORE_FLUSH_AT_QUIT_MS and never holds the
    // sidecar open (sidecar exit contract).
    deps.storeMirrors
      .flushStores(STORE_FLUSH_AT_QUIT_MS)
      .then(() => deps.quit.handleExit())
      .catch((error) => logSendFailure('quit', error))
  })

  // Quick 261026-b9r (T-b9r-02): takes NO argument; only the constant is ever opened.
  deps.ipc.on('openAppManagementSettings', () => {
    if (!isMac) return
    try {
      void Promise.resolve(
        deps.openExternal.openExternal(APP_MANAGEMENT_SETTINGS_URL)
      ).catch((error) => logSendFailure('openAppManagementSettings', error))
    } catch (error) {
      logSendFailure('openAppManagementSettings', error)
    }
  })

  // Quick 261026-b9r: platformApi owns the relaunch-vs-quit ordering race
  // (platform/index.ts), so use the same pair resetHeroic does.
  deps.ipc.on('relaunchApp', () => {
    try {
      deps.appState.relaunch()
      deps.appState.quit()
    } catch (error) {
      logSendFailure('relaunchApp', error)
    }
  })

  deps.ipc.on('openWebviewPage', (_event: unknown, ...args: unknown[]) => {
    try {
      void Promise.resolve(
        deps.openExternal.openExternal(
          assertOpenableExternalUrl(args[0], 'openWebviewPage')
        )
      ).catch((error) => logSendFailure('openWebviewPage', error))
    } catch (error) {
      logSendFailure('openWebviewPage', error)
    }
  })

  deps.ipc.on('abort', (_event: unknown, ...args: unknown[]) => {
    try {
      deps.aborts.call(args[0] as string)
    } catch (error) {
      logSendFailure('abort', error)
    }
  })

  // D-13/D-08: mirrors main.ts:618-631. Phase 35 Plan 08 (REQ-35-06) closed the D-08 gap here
  // as well as in platformApi -- these two calls previously passed NO kind at all, because the
  // Phase 33 stub took no argument and held nothing, so there was nothing for a kind to select.
  // Now that the stub takes real, DISTINCT OS assertions, the kind is load-bearing and the two
  // branches must pass the same strings main.ts:650/655 passes: a download blocks system sleep,
  // a running game blocks display sleep. Passing one kind for both would be threat T-35-32.
  deps.ipc.on('lock', (_event: unknown, ...args: unknown[]) => {
    try {
      const playing = args[0] as boolean
      const isSleepBlocked = deps.appShell.powerId !== undefined
      const isDisplaySleepBlocked = deps.appShell.displaySleepId !== undefined

      if (!playing && !isSleepBlocked) {
        deps.appShell.holdPower(
          deps.appState.wakeLock.start('prevent-app-suspension')
        )
      }

      if (playing && !isDisplaySleepBlocked) {
        deps.appShell.holdDisplaySleep(
          deps.appState.wakeLock.start('prevent-display-sleep')
        )
      }
    } catch (error) {
      logSendFailure('lock', error)
    }
  })

  // D-13/D-08: mirrors main.ts:633-644. Phase 35 Plan 08 (REQ-35-06): each stop now passes the
  // id its own start returned, which is the whole point of the id -- the Phase 33 stub took no
  // id, so it could not have released a specific assertion even if it had held one. The
  // D-08-tagged "logged no-op" warnings that used to sit here are gone with the no-op they
  // described: releasing a real assertion is not something to warn about.
  //
  // Releasing the WRONG id, or never releasing at all, is threat T-35-31: an assertion that
  // outlives the app keeps the machine awake with no UI left to stop it.
  deps.ipc.on('unlock', () => {
    try {
      const powerId = deps.appShell.powerId
      if (powerId !== undefined) {
        deps.appState.wakeLock.stop(powerId)
        deps.appShell.releasePower()
      }
      const displaySleepId = deps.appShell.displaySleepId
      if (displaySleepId !== undefined) {
        deps.appState.wakeLock.stop(displaySleepId)
        deps.appShell.releaseDisplaySleep()
      }
    } catch (error) {
      logSendFailure('unlock', error)
    }
  })

  // D-13: setTitleBarOverlay has no native overlay left to target under D-06
  // (GameLib's own titlebar buttons render on every platform when frameless)
  // -- a declared, logged no-op. Never throws.
  deps.ipc.on('setTitleBarOverlay', () => {
    console.warn(
      "[appShellFlowRegistration] setTitleBarOverlay(): logged no-op (D-13) -- no native titlebar overlay survives under Tauri once D-06 puts GameLib's own buttons on every platform when frameless"
    )
  })

  // D-11 (Phase 34.6 Plan 05, REQ-34.6-04/07/13): frontendReady, send-kind.
  // `logSendHandlerReached` is the FIRST statement -- the only proof this
  // handler ran, since a send channel fails silently. Body is a deliberate
  // SUBSET of main.ts:560-601 -- see this module's own docstring for the two
  // exclusions (handleProtocol, initQueue) and why each is preserved, not a
  // regression.
  deps.ipc.on('frontendReady', () => {
    try {
      logSendHandlerReached('frontendReady')
      logInfo('Frontend Ready', LogPrefix.Backend)
      // Cold-start vs warm discriminator for gamelib:// links (quick 261108-kpc).
      deps.appRuntime.protocol.markFrontendReady()

      // Phase 88.3 (88.3-12, D-19, Pitfall 9): tell Rust the renderer is listening, so it re-sends `Playing` for each game it
      // re-adopted at boot (and announces a later adoption at once). OUTSIDE the one-shot boot-work guard below: a renderer
      // reload delivers `frontendReady` again and its status listeners start empty. A quick bounded call, no timer or handle
      // (sidecar exit contract); its own try/catch and one fixed warning, so a failed announce never skips the work below.
      try {
        void Promise.resolve(announceReadoptedGames(deps)).catch(() =>
          console.warn(
            '[appShellFlowRegistration] frontendReady -> announceReadoptedGames failed'
          )
        )
      } catch {
        console.warn(
          '[appShellFlowRegistration] frontendReady -> announceReadoptedGames failed'
        )
      }

      if (isSnap) {
        const showSnapWarning = deps.stores.kvs.configStore.get(
          'showSnapWarning',
          true
        )
        if (showSnapWarning) {
          // 260919-sch: moved off the native dialog's checkbox onto the
          // in-app path -- the native shim hard-codes `checkboxChecked:
          // false` on every return path, so `configStore.set('showSnapWarning',
          // false)` could never actually run. `showDialogBoxModalAuto` is
          // synchronous and never throws (it carries its own internal
          // try/catch, dialog.ts's showDialogBoxModalAuto), so no
          // `.then`/`.catch` is needed here -- this handler's own outer
          // try/catch (this function's body) still satisfies this module's
          // "every send-kind body is wrapped" discipline.
          showDialogBoxModalAuto(deps, {
            type: 'MESSAGE',
            title: i18next.t(
              'box.warning.snap.title',
              'GameLib is running as a Snap'
            ),
            message: i18next.t('box.warning.snap.message', {
              defaultValue:
                'Some features are not available in the Snap version of the app for now and we are trying to fix it.{{newLine}}Current limitations are: {{newLine}}GameLib will not be able to find Proton from Steam or Wine from Lutris.{{newLine}}{{newLine}}Gamescope, GameMode and MangoHud will also not work since GameLib cannot have access to them.{{newLine}}{{newLine}}To have access to this feature please install GameLib as a Flatpak, DEB or from the AppImage.',
              newLine: '\n'
            }),
            buttons: [
              { text: i18next.t('box.ok', 'OK') },
              {
                text: i18next.t('box.warning.snap.checkbox', {
                  defaultValue: 'Do not show this message again'
                }),
                action: 'snapWarningSuppress'
              }
            ]
          })
        }
      }

      if (isCLINoGui) {
        return
      }

      // EXCLUDED (deliberate, see module docstring): handleProtocol([...]) --
      // the sidecar already delivers cold-start deep links via
      // bootstrap.ts's deliverStartupProtocolUrl(process.argv) and serves
      // warm ones via registerProtocolUrlHandler(); re-running it here would
      // double-handle a gamelib:// link.
      //
      // PORTED IN PHASE 35 PLAN 11 (SEAM Phase 32 D-05 / "Phase 33 D-04"):
      // the 5-second boot-time download-queue auto-resume, carried across
      // from `main.ts:603-614`. Previously EXCLUDED here and deferred to
      // Phase 35; `main.ts` is deleted at plan 35-14, so this was the last
      // point at which the capability could survive the cutover.
      //
      // `main.ts:611-613`'s own comment, carried across verbatim in intent:
      //   debug/steam-install-slow-start (Thread B): isStartup=true -- the
      //   only call site that must NOT auto-start a persisted Steam queue
      //   head (see initQueue's doc comment in downloadqueue.ts).
      //   GOG/Epic/Amazon keep auto-resuming here unchanged.
      //
      // Why `isStartup=true` is the SAFE argument rather than the risky one,
      // and why the two blockers that justified the original suppression do
      // not reach this call: `isStartup` is ITSELF the Steam suppression.
      // `downloadqueue.ts:116`'s loop breaks before `installQueueElement()`
      // for any `runner === 'steam'` head, surfacing it as resumable instead.
      // Both blockers named by the suppression are Steam-only and therefore
      // structurally unreachable from here:
      //   - G-30-02 (Steam install-hang) -- CLOSED, resolved 2026-07-24,
      //     hardware-proven by the Phase 33 plan 33-05 D-13 live gate
      //     (.planning/debug/steam-install-spinner-hangs-tauri-live-g3002.md).
      //   - The CrossOver-bottle startup-resume auto-launch -- CLOSED, fixed
      //     2026-08-16 (quick task 260816-i8a); `library.ts:818` now surfaces
      //     an interrupted install as resumable and never auto-drives it
      //     (.planning/todos/completed/
      //      steam-startup-download-resume-autoopens-crossover.md).
      // Defence in depth for the non-Steam runners this DOES auto-resume:
      // `installQueueElement`'s stall watchdog (downloadmanager/utils.ts)
      // force-terminates a never-settling install rather than hanging.
      //
      // CR-02 (35-REVIEW.md, plan 35-21): the sidecar OUTLIVES the renderer, so a renderer
      // reload (devtools reload, webview crash-recovery, a future in-app reload path)
      // re-delivers `frontendReady` into this SAME process. the IPC registry's `on`
      // has no once-semantics of its own (unlike Electron's real `ipcMain`, which the
      // original `main.ts:560` reached via `addOneTimeListener` -> `ipcMain.once`), so a
      // second delivery would schedule a SECOND `initQueue(true)` against the same queue
      // head with no re-entrancy guard on `initQueue` itself. `frontendReadyBootWorkDone`
      // (module-scoped, declared above) restores that one-shot guarantee for just this
      // block, without also silencing the observability/dialog logic above, which is
      // allowed to repeat (see that flag's own doc comment).
      if (deps.appShell.claimFrontendReadyBootWork()) {
        // `.unref()` (the one intentional difference from `main.ts:613`): under
        // Electron this timer lived in a process the app itself kept alive, so
        // holding the event loop open was harmless. The sidecar is a plain
        // `node` process, and a ref'd 5s timer here keeps the loop alive for 5
        // seconds after all work is done — which showed up immediately as
        // "Jest did not exit one second after the test run has completed" in
        // `appShellFlows.test.ts`. The sidecar's own RPC stdin stream keeps the
        // process alive in production, so the timer still fires normally there;
        // `.unref()` only removes its claim on the loop, never its scheduling.
        setTimeout(() => {
          logInfo('Starting the Download Queue', LogPrefix.Backend)
          void deps.downloadQueue.initQueue(true)
        }, 5000).unref()

        // Quick task 260922-v2e: ports old `main.ts:296` `detectVCRedist(mainWindow)`
        // (deleted in 5643c7583^; finding A7, quick 260906-gej) into the Tauri-era
        // sidecar. WHY HERE and not `bootstrap.ts`'s `init()` (D1): the in-app dialog
        // path (`showDialogBoxModalAuto` -> `sendFrontendMessage('showDialog')`) is
        // one-way and is silently dropped if no renderer listener is mounted yet
        // (`preload/tauriTransport.ts`'s `listen()` has no buffer/replay) -- a call in
        // `init()` would run the probe before the webview has even loaded and the
        // dialog would vanish. `frontendReady` is the same hook the Snap warning above
        // already uses for exactly this reason. WHY AFTER the `initQueue` scheduling
        // (D2): a synchronous throw from `detectVCRedist` must never skip the
        // download-queue auto-resume -- ordering matters, not just presence. WHY
        // ONE-SHOT (D2): matches the old semantics (`createWindow()` ran once per
        // process) and stops a renderer reload from re-spawning powershell; reusing
        // `frontendReadyBootWorkDone` (already `true` at this point in this branch)
        // is exactly the same guard `initQueue` above relies on. The powershell probe
        // itself is bounded inside `detectVCRedist` (`VC_REDIST_PROBE_TIMEOUT_MS`,
        // CLAUDE.md "The sidecar's exit contract", half 2, in-flight work) -- this
        // call site adds no additional bound of its own. No-op off Windows via
        // `detectVCRedist`'s own `!isWindows` early return -- costs one function call
        // on macOS/Linux and spawns nothing. Wrapped in its OWN try/catch (rather than
        // relying solely on this handler's outer one) so a future refactor that
        // reorders this block still cannot let a `detectVCRedist` throw skip the
        // `initQueue` scheduling above it.
        try {
          // Async since 66.2-11 (the probe runs through the runner): a rejection is logged,
          // never unhandled. `Promise.resolve` also tolerates a mocked synchronous return.
          void Promise.resolve(detectVCRedist(deps)).catch((error: unknown) =>
            logSendFailure('frontendReady -> detectVCRedist', error)
          )
        } catch (error) {
          logSendFailure('frontendReady -> detectVCRedist', error)
        }

        // Phase 68 D-05: deliver the read-only stores notice. WHY HERE: stores are checked
        // at boot, long before a renderer listener exists, and `listen()` has no replay, so a
        // push at detection time would be dropped. WHY ONE-SHOT: this block runs once per
        // process, giving one notice per launch. Creates no timer or handle (sidecar exit
        // contract); own try/catch so it can never skip the work above.
        // Phase 85 (85-16, D-12; 85-24): Rust raises the notice from its own host's read-only
        // stores, the only ones there are since the TS engine went (D-03), so TS reports no entries.
        try {
          deps
            .requestRustInvoke(RUST_STORE_READ_ONLY_NOTICE, [{ tsEntries: [] }])
            .catch((error: unknown) =>
              logSendFailure('frontendReady -> readOnlyStoresNotice', error)
            )
        } catch (error) {
          logSendFailure('frontendReady -> readOnlyStoresNotice', error)
        }
      }
    } catch (error) {
      logSendFailure('frontendReady', error)
    }
  })

  // ── Phase 35 Plan 06 (D-06, REQ-35-04): tray recent-game runner resolution ──
  //
  // `trayResolveRunner` is INVOKE-kind and is called by the RUST SHELL, not by the renderer --
  // the same direction and the same IPC-registry `handle` path `bootstrap.ts`'s `handleProtocolUrl`
  // already uses for the single-instance deep-link delivery. It is therefore NOT a
  // `RUST_INVOKE_CHANNELS` member (that list is the opposite, sidecar->Rust, direction).
  //
  // Why it exists at all: a tray recent-games entry is a `RecentGame`, which carries only
  // `{ appName, title }` (`common/types.ts:623`). The `launch` channel requires a `runner` and
  // deliberately refuses to guess one -- `steamFlowRegistration.ts`'s `handleLaunch` returns
  // `{ status: 'error' }` for an absent/unrecognised runner rather than falling through to
  // Steam (T-34.5-46-03's confused-deputy guard). Under Electron the tray dodged this by
  // handing a deep-link URL to `handleProtocol`, whose `findGame` did the resolution; Phase 35
  // forbids routing an internal tray click out through a URL scheme (T-35-21), so the
  // resolution is exposed here as a plain in-process lookup and the shell then calls the
  // ordinary, already-hardened `launch` handler with the resolved runner.
  //
  // MUST be registered with `deps.ipc.handle`, never `deps.ipc.on` -- this channel has a return
  // value the shell blocks on, and a send-kind registration would fail 100% silently
  // (Phase 31 Pitfall 2).
  //
  // Resolution order mirrors `protocol.ts`'s own `RUNNERS` enum exactly
  // (legendary, gog, nile, sideload) so a cross-store appName collision resolves the SAME way
  // the Electron tray resolved it, with `steam` appended -- it is absent from
  // that enum, which is why the Electron tray could never launch a Steam recent game at all.
  // Appending rather than prepending keeps the existing order authoritative and makes this
  // strictly more capable than what it replaces.
  deps.ipc.handle(
    'trayResolveRunner',
    (_event: unknown, ...args: unknown[]) => {
      const appName = args[0]
      if (typeof appName !== 'string' || appName.length === 0) {
        // Never echoes the rejected value, mirroring `handleProtocolUrl`'s own T-34.5-G6-25
        // discipline -- the shell logs a reason, never a payload.
        throw new Error('trayResolveRunner: rejected a non-string appName')
      }

      const searchOrder = [
        'legendary',
        'gog',
        'nile',
        'sideload',
        'steam'
      ] as const

      for (const runner of searchOrder) {
        try {
          // Own-property form, never a bare index: the manager record is a plain object
          // literal, so a bare lookup resolves through `Object.prototype` (the same
          // T-34.5-46-01 reasoning `handleLaunch`'s own guard carries).
          if (
            !Object.prototype.hasOwnProperty.call(deps.managers.library, runner)
          )
            continue
          const info = deps.managers.library[runner]
            .getGame(appName)
            .getGameInfo()
          if (info?.app_name) return runner
        } catch (error) {
          // A manager that throws for an unknown appName must not abort the search -- the next
          // runner may still own this game.
          logSendFailure(`trayResolveRunner:${runner}`, error)
        }
      }

      // A `null` return is a normal outcome, not an error: the game may have been uninstalled
      // and removed from its library since it entered the recent list. The shell logs and does
      // NOT launch anything.
      return null
    }
  )

  // D-11: swap the real Tauri tray's icon via the `tray_set_icon` rustInvoke arm.
  // Mirrors tray_icon.ts:51 exactly -- log immediately (safe: only reachable at
  // runtime, well after the sidecar has booted and initLogger() has run), then a
  // 500ms settle delay before the actual sync so a rapid theme-setting change
  // doesn't race a still-updating `trayIconVariant` value.
  deps.ipc.on('changeTrayColor', () => {
    logInfo('Changing Tray icon Color...', LogPrefix.Backend)
    deps.appShell.armTrayColorTimer(
      () => syncTrayIcon(deps.config, deps.requestRustInvoke),
      500
    )
  })

  // Initial sync: correct the tray's startup image (main.rs's `.setup()` builds the tray with
  // the RESOLVED Auto variant) to the user's stored `trayIconVariant` mode. Deferred via `setImmediate` (Rule 3 fix, same shape as
  // `downloadQueueFlowRegistration.ts`'s D-05 precedent): `registerAppShellFlows()`
  // runs synchronously at `handlers.ts`'s top-level `import './handlers'`
  // (`bootstrap.ts` Step 2), BEFORE `initLogger()` (Step 3) has run -- and
  // the config slice's first-ever read in this process can itself synchronously
  // call `logInfo`/`logError` on the config-version-upgrade path (`config.ts:145/
  // 152`), which would throw before the sidecar ever reaches READY if not deferred.
  // `syncTrayIcon()`'s own try/catch additionally covers the same third path this
  // codebase's precedent already documented (a test file that imports `./handlers`
  // directly, without ever calling `init()`/`initLogger()`).
  //
  // Guarded (sidecar-init-rustinvoke-leak, fix/steam-native-install-stability): this call is
  // UNCONDITIONAL and UNTRACKED (`.catch()` only, never awaited, no drain hook). In
  // production `registerAppShellFlows()` runs exactly ONCE per process, so there is no
  // ambiguity about which transport it targets. Under Jest, `handlers.ts` (and therefore
  // this function) also runs exactly ONCE per test FILE -- Jest resets the module registry
  // per file, and `handlers.ts`'s own top-level `registerAppShellFlows()` call
  // (`handlers.ts`) fires unconditionally at import time -- but `bootstrap.test.ts` /
  // `*Flows.test.ts` call `init()` MANY times per file with FRESH `stream.PassThrough`
  // pairs. Because `sidecarRpc.ts`'s `outputStream` is a single module-level mutable
  // rebound by every `startRpcServer()` call, this deferred write used to land on whichever
  // `it` block happened to be running when the Node "check" phase reached it -- typically
  // the first test in the file -- injecting an unexpected extra `rustInvoke` frame into that
  // test's output stream, and (via that test's own assertion throwing before it could settle
  // ITS OWN pending rustInvoke calls) leaving a real, unref'd `RUST_INVOKE_TIMEOUT_MS` timer
  // running that later rejected into an arbitrary later suite under `jest --runInBand`.
  //
  // `skipInitialTraySync` is opt-in, defaulting to `false` (fire, exactly as before) so a
  // DIRECT call to `registerAppShellFlows()` -- e.g. `appShellFlows.test.ts`'s own
  // REQ-34.1-07 `jest.isolateModules` coverage, which proves this exact sync fires with the
  // right args -- is completely unaffected. Only `handlers.ts`'s own top-level,
  // import-time-triggered call (the actual leak source, decoupled from any specific `init()`
  // invocation) passes `true` under Jest.
  if (!deps.skipInitialTraySync) {
    setImmediate(() => syncTrayIcon(deps.config, deps.requestRustInvoke))
  }
}

/** Narrow dependency slice for `registerProcessShortcut`: the registry, the quit handler and the frontend push. */
export interface ProcessShortcutDeps {
  ipc: Pick<IpcRegistry, 'on'>
  quit: Pick<QuitHandler, 'handleExit'>
  sendFrontendMessage: HostServices['sendFrontendMessage']
}

/**
 * The app-shell hotkey channel `processShortcut` (`main.ts:1465`, ctrl+q/k/j/l), moved here UNCHANGED from the
 * deleted `shortcutsFlowRegistration.ts` (Phase 94 plan 22, D-27). It is not a game-shortcut channel and is not
 * ported: it quits through the quit path or asks the renderer to open a screen, so it lives with the quit path
 * and goes with it in Phase 98 (`humbleShortcutsShimSchedule.test.ts`, a `relocated` row).
 *
 * A `send` channel's rejection reaches NO caller (no reject, no timeout, no console line to the renderer), so
 * the body is the `void (async () => { try {...} catch {...} })()` fire-and-forget shape. `ctrl+r` (reload) and
 * `ctrl+shift+i` (devtools) are DECLARED DEGRADED under Tauri (T-34.5-27) and have no case. Called once from
 * `handlers.ts` (single-run is owned by the 'register-handlers' boot step).
 */
export function registerProcessShortcut(deps: ProcessShortcutDeps): void {
  deps.ipc.on('processShortcut', (_event: unknown, ...args: unknown[]) => {
    void (async () => {
      try {
        const combination = args[0] as string
        switch (combination) {
          // hotkey to quit the app
          case 'ctrl+q':
            await deps.quit.handleExit()
            break
          // hotkey to open the settings on frontend
          case 'ctrl+k':
            deps.sendFrontendMessage('openScreen', '/settings/general')
            break
          // hotkey to open the downloads screen on frontend
          case 'ctrl+j':
            deps.sendFrontendMessage('openScreen', '/download-manager')
            break
          // hotkey to open the library screen on frontend
          case 'ctrl+l':
            deps.sendFrontendMessage('openScreen', '/library')
            break
        }
      } catch (error) {
        logWarning(
          [
            '[shortcutsFlowRegistration] processShortcut failed:',
            error instanceof Error ? error.message : String(error)
          ],
          LogPrefix.Backend
        )
      }
    })()
  })
}
