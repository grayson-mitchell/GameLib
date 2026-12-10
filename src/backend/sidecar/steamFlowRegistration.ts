/**
 * Curated Steam E2E flow channel registration (Phase 27 Plan 04).
 *
 * Registers exactly the two invoke handlers the skeleton's real Steam flows
 * need onto platformApi's `ipcMain` recorder, importing the REAL backend
 * code paths unchanged (per the plan's own objective — prove the real logic
 * runs behind the new transport, not a reimplementation):
 *
 *   - `refreshLibrary` -> the real `managers.library[runner].refresh()`
 *     (Gap cycle 4, plan 34.5-33 — see below), which for `steam` ALREADY
 *     calls `sendFrontendMessage('pushGameToLibrary', gameInfo)` once per
 *     resolved game (backend/storeManagers/steam/library.ts) — that
 *     existing call is what reaches the renderer as a `SidecarNotification`
 *     once `backend/ipc.ts`'s `sendFrontendMessage` -> the (removed) main-window accessor ->
 *     platformApi's fake `BrowserWindow.webContents.send` is wired to the
 *     RPC transport (27-02). Nothing here re-implements that push.
 *   - `launch` -> runner-aware dispatch through the managers library (GAP
 *     CYCLE 6, plan 34.5-46 — see below). `runner === 'steam'` keeps the
 *     curated native path — `managers.library.steam.getGame(appName)` +
 *     `SteamGame.launch()`'s native branch, which already funnels through
 *     `buildSteamProtocolUrl` (T-27-08's numeric-appId guard) +
 *     `shell.openExternal` (bridged to the Rust opener by platformApi's
 *     `shell.openExternal` forwarder, 27-02). Every other runner delegates
 *     to `launcher.ts`'s `launchEventCallback`, the same dispatch this
 *     module already reproduces for `refreshLibrary` below.
 *
 * Curated-import rule (unchanged in spirit, narrowed in scope by GAP CYCLE
 * 6): this module's import graph is held to exactly what its two flows
 * touch, and nothing is added without a stated reason. `launcher.ts` is
 * ALREADY in this bundle's graph — `wineToolsFlowRegistration.ts:39` imports
 * `runWineCommand`/`validWine` from it, and `handlers.ts` registers that
 * module's flows — so importing `launchEventCallback` from the same module
 * here adds zero new files to the bundle. The `SteamGame` DIRECT import this
 * paragraph used to defend is gone (see GAP CYCLE 6 below); the managers library
 * (already this file's load-bearing first import) is the single source of
 * dispatch truth for every runner, Steam included.
 *
 * GAP CYCLE 4 (34.5-33, Routing item 1): `refreshLibrary` used to be an
 * argument-less Phase 27 walking-skeleton stub that unconditionally called
 * `new SteamLibraryManager().refresh()` regardless of which runner the
 * renderer asked for — so a GOG/legendary/nile refresh request under
 * Tauri silently refreshed Steam instead, with no error and no log line
 * naming the mismatch. The handler below reproduces `main.ts:1051`'s
 * dispatch semantics (single-runner / all-runners / Humble ownership
 * recompute tail) against the SAME the managers library singleton every
 * other store manager consumer in this codebase uses (see the import note
 * immediately below) instead of a locally-constructed, second
 * `SteamLibraryManager` instance.
 *
 * LIVE REGRESSION FIX (2026-08-01, follow-up to 34.5-33): 34.5-33's dispatch
 * gate (`rawRunner !== undefined && rawRunner !== 'all'`) only excluded
 * `undefined`, and a live `pnpm tauri:dev` session proved the mount-time
 * "refresh everything" call arrives here as `rawRunner === null` (JSON
 * transport, not structured clone) — so it fell into the single-runner
 * branch and threw `unknown runner 'null'`, failing the refresh outright.
 * `handleRefreshLibrary`'s gate now excludes `null` alongside `undefined`;
 * see the comment directly above that gate for the full mechanism.
 *
 * GAP CYCLE 6 (34.5-46): `handleLaunch` was runner-BLIND — it unconditionally
 * did `const game = new SteamGame(appName)`, ignoring the `runner` field
 * already present on `LaunchParams`, so ANY runner's launch reached the Steam
 * native path and tried to build a `steam://rungameid/<appName>` URL for it.
 * Live-observed twice in `gamelib.log`: `[Steam]: SteamGame: launching appId
 * 1207659037 via steam://rungameid/1207659037` for a title whose `runner` is
 * `gog`. Structurally the same shape 34.5-33 fixed for `refreshLibrary` above,
 * left behind because that plan's routing item named only the read flow.
 * `handleLaunch` below now dispatches on `runner` through the managers library
 * with the same own-property fail-closed guard as `handleRefreshLibrary`
 * (T-34.5-C4-10 mitigation, restated as T-34.5-46-01) — an unrecognised
 * runner returns `{ status: 'error' }` and is structurally incapable of
 * falling through to the Steam branch.
 */

// 66.1-22: the former load-bearing `import { managers.library } from '../storeManagers'`
// is gone; the managers arrive as `deps.managers` from the boot `store-managers` step, so this
// module cannot re-enter storeManagers/index.ts mid-evaluation.
import type { AppRuntimeSlice } from 'backend/appRuntime'
import type { SendFrontendMessage } from '../host/frontendMessage'
import { isStore, storeCapabilities } from 'common/storeCapabilities'

import type { IpcRegistry } from './ipcRegistry'
import type { GlobalConfigSlice } from '../config'
import type { AppState } from '../host/appState'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import { recomputeHumbleOwnership } from '../humbleshortcuts/humbleOwnership'
import { isMac } from '../constants/environment'
// launchEventCallback: the real Wine/GameConfig/DownloadManager pipeline
// every non-Steam runner's launch must go through (GAP CYCLE 6, 34.5-46).
// Reasons this is safe to import here: (a) `launcher.ts` is ALREADY in this
// bundle's graph via `wineToolsFlowRegistration.ts:39`'s `runWineCommand`/
// `validWine` import, so this adds no new module; (b) the non-Steam managers
// dereference their `logWriter` argument unconditionally (e.g.
// `gog/games.ts:542,545` — `prepareLaunch`/`logWriter.logError`), and
// `launchEventCallback`'s own `createGameLogWriter(appName, runner)` call is
// the only thing in the tree that produces a real one; (c) it also supplies
// `sendGameStatusUpdate`, the install-path existence precheck, save sync and
// the before/after-launch scripts, all of which the renderer's tile state
// depends on. Steam does NOT go through this path — see the `runner ===
// 'steam'` branch in `handleLaunch` below for why.
// The Steam launch (GAP CYCLE 35-20, D-35-19-06; 90.2-24): the Steam router's Play,
// `getGame(appId).launch(...)`, shared with `protocol.ts`'s `gamelib://` deep-link branch. Rust's
// Play owns the launch, the single flight and the recent-games side effect — see the
// `runner === 'steam'` branch's own comment below.
import type { BootServices } from '../services/types'
import type LogWriter from '../logger/targetWriter'
import { toView } from '../storeManagers/steam/bridge/directLaunchVerdictCore'
// 96-17: the "Play here" kick is Rust's (`steambridge_play_here`), reached through its one shim and narrower.
import { steambridgePlayHere } from '../storeManagers/steam/session/bridgeShims'
import { parsePlayHereReply } from '../storeManagers/steam/session/bridgeReplies'
import type { SteamDirectLaunchView } from 'common/types/steam'
import { logInfo, logWarning, LogPrefix, RunnerToLogPrefixMap } from '../logger'
import type { LaunchParams, Runner, StatusPromise } from 'common/types'
// SHELL_WINDOW_FOCUSED: the third channel registerSteamFlows() below owns (quick-260908-ci2).
// Adds zero new files to this module's curated import graph -- the managers library (the
// consumer below dispatches through it) is already this file's load-bearing FIRST import.
import { SHELL_WINDOW_FOCUSED } from 'common/types/sidecarTransport'

/**
 * The `refreshLibrary` handler body, extracted to a named function (rather
 * than inlined into the `ipcMain.handle` call) so the single registration
 * of this channel in `registerSteamFlows()` below fits on one line,
 * matching this task's own acceptance-criteria grep for a single-line,
 * single-occurrence registration.
 *
 * Reproduces `main.ts:1051`'s dispatch semantics:
 *   - a named runner (not `undefined`/`'all'`) refreshes ONLY that runner's
 *     manager, and rethrows (unsettled) if that refresh rejects;
 *   - `undefined`/`'all'` refreshes every manager via `Promise.allSettled`,
 *     so one rejecting manager never wedges the others;
 *   - a Steam-inclusive refresh (`undefined`/`'all'`/`'steam'`) triggers the
 *     Humble ownership recompute tail (Phase 12, D-47/D-48).
 */
async function handleRefreshLibrary(
  deps: Pick<SteamFlowDeps, 'managers' | 'steamSession' | 'humble'>,
  _event: unknown,
  ...args: unknown[]
): Promise<void> {
  // LIVE REGRESSION (2026-08-01, fix/34.5-33): `GlobalState.tsx`'s
  // `refreshLibrary()` calls `window.api.refreshLibrary(library)` with
  // `library` genuinely `undefined` for the mount-time "refresh everything"
  // call. Under Electron, structured-clone IPC preserves that `undefined`
  // untouched. Under the Tauri sidecar, RPC request args cross the wire
  // JSON-encoded — `JSON.stringify([undefined])` produces `[null]` — so the
  // SAME call arrives here as `rawRunner === null`, never `undefined`. A
  // strict `!== undefined` gate treats `null` as a "named runner", falls
  // into the single-runner branch below, fails the `hasOwnProperty` check,
  // and throws `unknown runner 'null'` — silently breaking the mount-time
  // refresh under Tauri (live-observed: `~/Library/Logs/GameLib/gamelib.log`
  // 2026-08-01 22:37:44, `refreshLibrary failed runner=null: unknown
  // runner`). `null` must be treated exactly like `undefined` here — do NOT
  // "simplify" this back to a single `!== undefined` check; the JSON
  // transport is the reason both need to be excluded.
  const rawRunner = args[0] as string | undefined | null
  // quick-260817-d61: the SECOND arg is the renderer's `origin` — observability +
  // the Steam keyring deferral trigger only. Read immediately after rawRunner and
  // BEFORE the single-runner branch below so every dispatch shape (single-runner,
  // all-runners, and the null/undefined JSON-transport cases documented above)
  // records its trigger the same way main.ts's own handler does.
  const rawOrigin = args[1] as string | undefined | null
  // 90-18 (D-10, Pitfall 2): the trigger and its one-shot logon grant are Rust's. The arm is AWAITED before the
  // fan-out, so a grant armed by this dispatch exists before the Rust Refresh it triggers starts, is consumed by that
  // Refresh and by no other; Rust arms nothing for a named non-Steam runner (T-d61-03). `null` and `undefined` are
  // passed as the renderer sent them: the shim turns both into the `null` the wire carries.
  await deps.steamSession.authTrigger.noteRefreshTrigger(rawRunner, rawOrigin)

  // Single-runner branch — reproduces main.ts:1051-1053's
  // `library !== undefined && library !== 'all'` gate, extended to also
  // exclude `null` (see comment above).
  if (rawRunner !== undefined && rawRunner !== null && rawRunner !== 'all') {
    // T-34.5-C4-10 mitigation: an own-property check (never `in`, which
    // would also match inherited names like `constructor`/`toString`) — an
    // unknown runner throws naming itself and NEVER falls through to the
    // all-branch, and NEVER silently refreshes Steam. That silent fallback
    // is the exact defect this gap-cycle plan exists to close.
    if (
      !Object.prototype.hasOwnProperty.call(deps.managers.library, rawRunner)
    ) {
      logWarning(
        `refreshLibrary failed runner=${rawRunner}: unknown runner`,
        LogPrefix.Backend
      )
      throw new Error(`refreshLibrary: unknown runner '${rawRunner}'`)
    }

    const runner = rawRunner as Runner

    // T-34.5-C4-11 mitigation: a rejecting single-runner refresh must still
    // log before rethrowing — an un-logged rejection is indistinguishable
    // from a hang. Matches main.ts's own un-settled `await
    // managers.library[library].refresh()` — a throw here exits the
    // handler immediately, so neither the Humble tail below nor a
    // "complete" line ever fires on this path (parity with main.ts, which
    // has no try/catch around this specific await either).
    try {
      await deps.managers.library[runner].refresh()
    } catch (err) {
      logWarning(
        [`refreshLibrary failed runner=${runner}:`, err],
        RunnerToLogPrefixMap[runner]
      )
      throw err
    }

    logInfo(
      `refreshLibrary complete runner=${runner} managers=1`,
      RunnerToLogPrefixMap[runner]
    )

    // Phase 12 (Plan 04, D-47/D-48) tail, ported from main.ts:1070-1079: a
    // Steam-inclusive refresh triggers the Humble ownership recompute.
    // The library is Rust's since Phase 94 (D-04, D-24): one `rustInvoke` through `deps.humble`.
    if (isStore(runner, 'steam')) {
      try {
        await recomputeHumbleOwnership(deps.humble)
      } catch (err) {
        logWarning(
          ['Humble ownership recompute after Steam refresh failed:', err],
          LogPrefix.Backend
        )
      }
    }

    // WR-05 CrossOver rating re-resolve (main.ts:1081-1086) is DELIBERATELY
    // NOT PORTED to this handler. `refreshCrossoverRatingMap()` is a
    // module-PRIVATE function in `main.ts` (never exported), built on
    // `buildCrossoverRatingMap()` — a filesystem/network-scanning helper
    // with its own import graph entirely unrelated to anything already
    // loaded by this sidecar bundle. Porting it would mean either exporting
    // a new cross-cutting helper out of an Electron-only entry file or
    // duplicating its logic here — both are out of scope for a defect fix
    // whose blocking behaviour is "GOG library never lands", not "CrossOver
    // badges go stale by one session". Left as a deliberate,
    // explicitly-recorded follow-up rather than an unexplained omission
    // (per this task's own instruction: never import a module into the
    // sidecar bundle without saying why it is there — the converse holds
    // too, an omission needs the same explicit reasoning).
    return
  }

  // All-runners branch — reproduces main.ts:1054-1060's
  // `Promise.allSettled` fan-out. Runs for `rawRunner === undefined`,
  // `rawRunner === null` (the JSON-transport shape of the same call under
  // Tauri — see the comment above this function), and `rawRunner === 'all'`,
  // matching main.ts's `undefined`/`'all'` semantics.
  const managers = Object.entries(deps.managers.library)
  const results = await Promise.allSettled(
    managers.map(([, manager]) => manager.refresh())
  )

  // T-34.5-C4-14 mitigation: one rejecting manager must never wedge the
  // others — Promise.allSettled already guarantees that; this only logs the
  // count for observability.
  const failedCount = results.filter(
    (result) => result.status === 'rejected'
  ).length
  if (failedCount > 0) {
    logWarning(
      `refreshLibrary: ${failedCount}/${managers.length} manager(s) failed during runner=all refresh`,
      LogPrefix.Backend
    )
  }

  logInfo(
    `refreshLibrary complete runner=all managers=${managers.length}`,
    LogPrefix.Backend
  )

  // Phase 12 (Plan 04, D-47/D-48) tail — undefined/'all' both include Steam
  // via managers.library, so this always runs on this branch, matching
  // main.ts:1070's `library === undefined || library === 'all'`.
  try {
    await recomputeHumbleOwnership(deps.humble)
  } catch (err) {
    logWarning(
      ['Humble ownership recompute after Steam refresh failed:', err],
      LogPrefix.Backend
    )
  }

  // WR-05 CrossOver re-resolve — see the single-runner branch's comment
  // above; the same deliberate-scope decision applies here.
}

/**
 * The `launch` handler body, extracted for the same one-line-registration
 * reason as `handleRefreshLibrary` above.
 *
 * GAP CYCLE 6 (34.5-46): dispatches on `runner` through the managers library
 * — the map, not `new SteamGame(...)`, so the map is the single source of
 * dispatch truth for every runner, matching `handleRefreshLibrary`'s own
 * pattern. Guards `runner` FIRST, before touching the map at all: an
 * unrecognised, absent, or prototype-chain runner returns `{ status: 'error'
 * }` and is structurally incapable of reaching the Steam branch — silently
 * launching Steam for an unrecognised runner is the exact confused-deputy
 * shape (T-34.5-46-03) this fix exists to close.
 */
async function handleLaunch(
  deps: SteamFlowDeps,
  _event: unknown,
  ...args: unknown[]
): Promise<Awaited<StatusPromise>> {
  const params = (args[0] ?? {}) as Partial<LaunchParams>
  const {
    appName,
    runner: rawRunner,
    launchArguments,
    args: launchArgs,
    skipVersionCheck
  } = params

  // Guard first, dispatch second (T-34.5-46-01 mitigation — own-property
  // form only, never `in` and never a bare index truth test; see the
  // identical reasoning at `handleRefreshLibrary`'s T-34.5-C4-10 guard
  // above). A bare `managers.library[rawRunner]` index resolves through
  // `Object.prototype`, so `constructor`/`toString`/`valueOf`/
  // `hasOwnProperty` come back as FUNCTIONS rather than `undefined` and
  // would slip past a truthiness check.
  if (
    typeof appName !== 'string' ||
    appName.length === 0 ||
    typeof rawRunner !== 'string' ||
    !Object.prototype.hasOwnProperty.call(deps.managers.library, rawRunner)
  ) {
    logWarning(
      `launch failed runner=${rawRunner} appName=${appName}: unknown runner`,
      LogPrefix.Backend
    )
    return { status: 'error' }
  }

  const runner = rawRunner

  // Steam keeps TODAY'S curated behaviour byte-for-byte: SteamGame.launch()'s
  // native branch already funnels through buildSteamProtocolUrl (T-27-08's
  // numeric-appId guard) + shell.openExternal. The LogWriter parameter is
  // unused by that branch (retained only for the shared Game interface
  // signature) — a headless sidecar has no per-game log-file lifecycle,
  // which belongs to launcher.ts's full pipeline. This is now load-bearing
  // in a SECOND way: it documents exactly why the OTHER branch (below)
  // cannot reuse this `undefined` LogWriter — the non-Steam managers
  // dereference it unconditionally and would throw.
  //
  // Steam deliberately does NOT go through `launchEventCallback`: the Steam
  // native path hands off to the Steam client via `steam://rungameid`
  // instead of running a local binary, so `launchEventCallback`'s
  // `existsSync(gameInfo.install.install_path)` precheck and its
  // `askForceUninstall` branch would abort a perfectly valid Steam launch.
  // That branch is live-proven working and is preserved on purpose, not by
  // omission.
  //
  // GAP CYCLE 35-20 (D-35-19-06, live-gate criteria 6/10): this branch used
  // to call `game.launch()` directly and return, which meant a Steam launch
  // through this handler wrote NO `games.recent` entry — the recent-games
  // side effect every other runner gets from `launchEventCallback`.
  // The Steam router's Play (90.2-24: Rust's `steamlaunch_play`, and the TS
  // bridge branch inside the flight Rust adopted) now owns both the launch
  // and that side effect, shared with `protocol.ts`'s deep-link branch so the
  // two paths cannot drift again.
  if (storeCapabilities[runner].launchHandedToClient) {
    // "Hide GameLib for every launch" (quick 261108-kpc). Done here, not inside
    // the Play: protocol.ts also calls that and owns its own (shortcut) decision.
    // macOS restores from the Dock, so it needs no tray icon; elsewhere the tray is the way back.
    const { minimizeOnLaunch, noTrayIcon } = deps.config.getSettings()
    if (minimizeOnLaunch && (isMac || !noTrayIcon)) {
      deps.appState.hideMainWindow()
    }
    // 90.2-24 (SC3): the Steam router's Play is one Rust call (the single flight, the route, the recent game) and,
    // for a bridge or bottle route, the TS bridge branch inside the flight Rust adopted.
    // 90.2-24: a Play Rust refuses (a non-numeric appId fails its u32 parse, T-90.2-55) or a lost rustInvoke rejects;
    // the renderer still gets the error status every other runner's failed launch answers, never a rejected invoke.
    try {
      const launched = await deps.managers.library.steam
        .getGame(appName)
        .launch(undefined as unknown as LogWriter)
      return { status: launched ? 'done' : 'error' }
    } catch (err) {
      logWarning(
        [`launch failed runner=${runner} appName=${appName}:`, err],
        RunnerToLogPrefixMap[runner]
      )
      return { status: 'error' }
    }
  }

  // Every other runner delegates to launchEventCallback — see the import
  // comment above for why this is safe and what it supplies beyond a bare
  // Game.launch() call. Caught here (T-34.5-46-04 mitigation) so an
  // unhandled rejection inside a sidecar invoke handler — the exact shape
  // `sidecarRejectionGuard.test.ts` exists to catch — cannot escape this
  // handler.
  try {
    return await deps.launcher.launchEventCallback({
      appName,
      runner,
      launchArguments,
      args: launchArgs,
      skipVersionCheck
    })
  } catch (err) {
    logWarning(
      [`launch failed runner=${runner} appName=${appName}:`, err],
      RunnerToLogPrefixMap[runner]
    )
    return { status: 'error' }
  }
}

const DIRECT_LAUNCH_APP_ID = /^\d{1,10}$/

/**
 * quick 261117-p38 / q1t: the "Launch without Steam" verdict for a game's settings toggle. The
 * appId is renderer input, so it is validated first; any failure is 'error' (toggle hidden).
 */
async function handleDirectLaunchVerdict(
  deps: SteamFlowDeps,
  appId: unknown
): Promise<SteamDirectLaunchView> {
  if (typeof appId !== 'string' || !DIRECT_LAUNCH_APP_ID.test(appId)) {
    return { applies: false, reason: 'error' }
  }
  try {
    return toView(
      await deps.managers.library.steam.getGame(appId).getDirectLaunchVerdict()
    )
  } catch (err) {
    logWarning(
      [`steamDirectLaunchVerdict failed appId=${appId}:`, err],
      LogPrefix.Steam
    )
    return { applies: false, reason: 'error' }
  }
}

/**
 * Phase 81 D-05: the one-shot "Launch without Steam" from the refused-restart notice. The appId is
 * renderer input, so it is re-validated here (T-81-23); the backend re-derives the verdict inside
 * the dispatch (T-81-24). Any failure answers false.
 */
async function handleLaunchWithoutSteamOnce(
  deps: SteamFlowDeps,
  appId: unknown
): Promise<boolean> {
  if (typeof appId !== 'string' || !DIRECT_LAUNCH_APP_ID.test(appId)) {
    return false
  }
  try {
    // 90.2-24: the router's one-shot, in Rust (the shared flight, the verdict at click time, T-81-24).
    return await deps.managers.library.steam.getGame(appId).launchWithoutSteam()
  } catch (err) {
    logWarning(
      [`steamLaunchWithoutSteamOnce failed appId=${appId}:`, err],
      LogPrefix.Steam
    )
    return false
  }
}

/**
 * Registers `refreshLibrary` (read-flow), `launch` (action-flow), and
 * `shellWindowFocused` (install-state refresh trigger) — the first two as
 * `ipcMain.handle` invoke handlers, the last as an `ipcMain.on` send
 * listener. Called once from `handlers.ts` — this module owns no side
 * effects at import time beyond registration; the caller decides when
 * registration onto the handler registry happens.
 */
export type SteamFlowDeps = Pick<
  BootServices,
  'managers' | 'stores' | 'steamInstallRuntime'
> &
  AppRuntimeSlice<'events'> & {
    ipc: Pick<IpcRegistry, 'handle' | 'on'>
    config: Pick<GlobalConfigSlice, 'getSettings'>
    appState: Pick<AppState, 'hideMainWindow'>
    notifications: Pick<BootServices['host']['notifications'], 'show'>
    sendFrontendMessage: SendFrontendMessage
    /** `requestRustInvoke` is the launcher's own Rust leg: the recent-games shim reads it from here (86-09). */
    launcher: Pick<
      BootServices['launcher'],
      'launchEventCallback' | 'requestRustInvoke'
    >
    /** The boot-owned auth trigger the refresh dispatch notes into: its label and its one-shot logon grant (D-66.3-13). */
    steamSession: Pick<BootServices['steamSession'], 'authTrigger'>
    /** The Rust transport the Humble ownership recompute after a Steam-inclusive refresh is made over (94-29, D-24). */
    humble: RustInvokeDeps
  }

/**
 * The `steamPlayHere` handler body behind the "Playing on another device" dialog's "Play here" button (96-17). The
 * appId is renderer input: only a string of one to ten digits reaches Rust (zod and the crate check it again), anything
 * else answers false with no call. The answer is the kick's `ok`: true means the other device's play claim is gone and
 * the renderer may press Play again, false means the dialog stays. It never launches anything, and a rejection answers
 * false.
 */
async function handlePlayHere(
  deps: Pick<SteamFlowDeps, 'launcher'>,
  appId: unknown
): Promise<boolean> {
  if (typeof appId !== 'string' || !/^\d{1,10}$/.test(appId)) return false
  try {
    return parsePlayHereReply(
      await steambridgePlayHere(deps.launcher, { appId })
    )
  } catch (err) {
    logWarning(['steamPlayHere failed:', err], LogPrefix.Steam)
    return false
  }
}

export function registerSteamFlows(deps: SteamFlowDeps): void {
  deps.ipc.handle('refreshLibrary', (event: unknown, ...args: unknown[]) =>
    handleRefreshLibrary(deps, event, ...args)
  )
  deps.ipc.handle('launch', (event: unknown, ...args: unknown[]) =>
    handleLaunch(deps, event, ...args)
  )
  deps.ipc.handle(
    'steamDirectLaunchVerdict',
    (_event: unknown, ...args: unknown[]) =>
      handleDirectLaunchVerdict(deps, args[0])
  )
  deps.ipc.handle(
    'steamLaunchWithoutSteamOnce',
    (_event: unknown, ...args: unknown[]) =>
      handleLaunchWithoutSteamOnce(deps, args[0])
  )
  // Phase 90.2 (90.2-22, D-06): `steamAdoptionStatus`, `steamAdoptionRestartNow` and `steamAdoptionOpenSteam` are
  // native invokes of the Rust `steamlaunch` slice (`nativeChannels.json`, `steamlaunch_dispatch.rs`), with the same
  // replies. The sidecar registers none of them, so each channel has one owner (no fallback).
  deps.ipc.handle('steamPlayHere', (_event: unknown, ...args: unknown[]) =>
    handlePlayHere(deps, args[0])
  )

  // Restores the install-badge reconciliation trigger dropped in the
  // Electron to Tauri cutover (D-01/D-02): Electron's
  // `mainWindow.on('focus', ...)` (`src/backend/main.ts:272-274`, deleted
  // in `5643c7583`) called `managers.library['steam']?.refreshInstallState
  // ?.()` directly from the focus listener. Under the sidecar transport
  // that listener lives in the Rust shell instead (`.setup()`'s
  // `WindowEvent::Focused(true)` handler, `src-tauri/src/main.rs`), which
  // writes a `send`-kind `SHELL_WINDOW_FOCUSED` frame; this is that frame's
  // consumer.
  //
  // `ipcMain.on`, NEVER `ipcMain.handle` — this is fire-and-forget, no
  // response frame is written back, mirroring the `logoutSteam` guard shape
  // at `steamAuthFlowRegistration.ts:197`.
  //
  // The PRODUCER is the Rust shell, not the renderer: there is no preload
  // export for this channel and no `IPC-PORT-INVENTORY.md` line — the
  // `trayResolveRunner` precedent (a channel with no renderer call site),
  // but `send`-kind rather than `rustInvoke`-kind, and the first channel on
  // this transport to originate from the shell in that direction.
  //
  // Both optional chains are preserved from the Electron original:
  // `refreshInstallState` is declared optional on the shared
  // `LibraryManager` interface (`src/common/types/game_manager.ts:125`) —
  // only Steam implements it. `.catch()` guards the returned promise
  // (mirroring `logoutSteam`'s guard, not decorative): `refreshInstallState`
  // does real ACF disk I/O and can reject on a bad library root, and an
  // unguarded fire-and-forget rejection can crash the sidecar.
  //
  // SILENT-FAILURE HAZARD: an unregistered or misnamed `send` channel
  // produces nothing at all — no error, no timeout, no log line — which is
  // why `steamFocusRefreshWire.test.ts` pins this listener's channel name
  // to the exact string literal the Rust producer writes.
  deps.ipc.on(SHELL_WINDOW_FOCUSED, () => {
    deps.managers.library['steam']
      ?.refreshInstallState?.()
      .catch((error) =>
        logWarning(
          ['shellWindowFocused: refreshInstallState failed:', error],
          LogPrefix.Backend
        )
      )
  })
}
