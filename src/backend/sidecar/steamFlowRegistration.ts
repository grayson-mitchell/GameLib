/**
 * Curated Steam E2E flow channel registration (Phase 27 Plan 04).
 *
 * Registers the invoke handler of the skeleton's real Steam read flow onto
 * platformApi's `ipcMain` recorder, importing the REAL backend code path
 * unchanged (per the plan's own objective — prove the real logic runs behind
 * the new transport, not a reimplementation):
 *
 *   - `refreshLibrary` -> the real `managers.library[runner].refresh()`
 *     (Gap cycle 4, plan 34.5-33 — see below), which for `steam` ALREADY
 *     calls `sendFrontendMessage('pushGameToLibrary', gameInfo)` once per
 *     resolved game (backend/storeManagers/steam/library.ts) — that
 *     existing call is what reaches the renderer as a `SidecarNotification`
 *     once `backend/ipc.ts`'s `sendFrontendMessage` -> the (removed) main-window accessor ->
 *     platformApi's fake `BrowserWindow.webContents.send` is wired to the
 *     RPC transport (27-02). Nothing here re-implements that push.
 *
 * `launch`, the action flow this module also registered, is a native invoke
 * of the Rust shell since 98.2-06 (`src-tauri/src/launch_native.rs`).
 *
 * Curated-import rule: this module's import graph is held to exactly what its
 * flows touch, and nothing is added without a stated reason.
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
 */

// 66.1-22: the former load-bearing `import { managers.library } from '../storeManagers'`
// is gone; the managers arrive as `deps.managers` from the boot `store-managers` step, so this
// module cannot re-enter storeManagers/index.ts mid-evaluation.
import type { AppRuntimeSlice } from 'backend/appRuntime'
import type { SendFrontendMessage } from '../host/frontendMessage'
import { isStore } from 'common/storeCapabilities'

import type { IpcRegistry } from './ipcRegistry'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import { recomputeHumbleOwnership } from '../humbleshortcuts/humbleOwnership'
import type { BootServices } from '../services/types'
import { logInfo, logWarning, LogPrefix, RunnerToLogPrefixMap } from '../logger'
import type { Runner } from 'common/types'
// SHELL_WINDOW_FOCUSED: the second channel registerSteamFlows() below owns (quick-260908-ci2).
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
 * Registers `refreshLibrary` (read-flow) and `shellWindowFocused`
 * (install-state refresh trigger), the first as an `ipcMain.handle` invoke
 * handler and the second as an `ipcMain.on` send listener. `launch` is a
 * native invoke of the Rust shell since 98.2-06. Called once from `handlers.ts` — this module owns no side
 * effects at import time beyond registration; the caller decides when
 * registration onto the handler registry happens.
 */
export type SteamFlowDeps = Pick<
  BootServices,
  'managers' | 'stores' | 'steamInstallRuntime'
> &
  AppRuntimeSlice<'events'> & {
    ipc: Pick<IpcRegistry, 'handle' | 'on'>
    notifications: Pick<BootServices['host']['notifications'], 'show'>
    sendFrontendMessage: SendFrontendMessage
    /** The boot-owned auth trigger the refresh dispatch notes into: its label and its one-shot logon grant (D-66.3-13). */
    steamSession: Pick<BootServices['steamSession'], 'authTrigger'>
    /** The Rust transport the Humble ownership recompute after a Steam-inclusive refresh is made over (94-29, D-24). */
    humble: RustInvokeDeps
  }

export function registerSteamFlows(deps: SteamFlowDeps): void {
  deps.ipc.handle('refreshLibrary', (event: unknown, ...args: unknown[]) =>
    handleRefreshLibrary(deps, event, ...args)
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
