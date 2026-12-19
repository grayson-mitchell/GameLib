/**
 * Curated install/uninstall/update-check/move channel registration
 * (originally Phase 30 Plan 02, D-05a/D-05b/D-07/D-08/D-12; `install`/`updateGame`
 * re-routed onto the real download queue in Phase 32 Plan 02, D-01; `moveInstall`/
 * `importGame` added Phase 34.6 Plan 06, REQ-34.6-04/REQ-34.6-13, D-02).
 *
 * Registers the invoke handlers the Tauri build's install-slice
 * needs onto platformApi's `ipcMain` recorder, importing the REAL backend
 * code paths unchanged (mirrors `steamFlowRegistration.ts`'s own objective —
 * prove the real logic runs behind the new transport, not a
 * reimplementation):
 *
 *   - `install` -> enqueues via the real `addToQueue()`
 *     (`downloadmanager/downloadqueue.ts`), matching Electron's own
 *     `downloadmanager/ipc_handler.ts` shape exactly (D-01, restoring
 *     Electron parity). Retires the Phase 30 D-05a direct
 *     `SteamGame.install()` bypass this file used to run — that bypass's
 *     hand-rolled `sendGameStatusUpdate('queued'/'installing')` pushes and
 *     the `deferredToSetup`/`wasAborted`/`hadError` try/catch/finally
 *     status-suppression logic are DELETED, not wrapped: `addToQueue()` ->
 *     `initQueue()` -> `installQueueElement()`
 *     (`downloadmanager/utils.ts`) already reproduces every one of those
 *     transitions unmodified, so hand-rolling a second copy here would be a
 *     duplicate implementation, not a port. Resolves `Promise<void>` once
 *     the element is QUEUED (`addToQueue()` has no return value) — NOT once
 *     the install finishes, and NOT a reconstructed `{status}` shape. The
 *     legendary DLC fan-out loop `ipc_handler.ts` also runs is omitted
 *     (not Steam-relevant to this slice); `downloadqueue.ts` itself stays
 *     runner-generic (D-02) — this file does not narrow it to Steam.
 *   - `updateGame` -> the identical re-route shape, deriving
 *     `params.path`/`platformToInstall` from `gameInfo.install` exactly like
 *     `ipc_handler.ts`'s own `updateGame` handler, then `addToQueue()`.
 *   - `uninstall`: native Rust since Phase 98.2 (98.2-11), the `app-shell` slice
 *     (`uninstall_native.rs`); not registered here.
 *   - `getSteamUpdateInfo`: native Rust since Phase 90.1 (90.1-20, D-06), the
 *     `steaminstall` slice (`nativeChannels.json`); not registered here.
 *   - `getSteamOptInDlc`: native Rust since Phase 90.1 (90.1-20, D-06), the same
 *     `steaminstall` slice; not registered here.
 *   - `checkGameUpdates` -> the shared `checkGameUpdates` function
 *     (`backend/utils/checkGameUpdates.ts`) reused UNCHANGED, all runners
 *     (D-12, follows D-05b).
 *   - `listSteamLibraryTargets`, `getSteamInstallAppTargets` and
 *     `getSteamDeleteRoute`: native Rust since Phase 90.2 (90.2-22), the
 *     `steamlaunch` slice (`nativeChannels.json`); not registered here.
 *   - `moveInstall` -> ported byte-equivalently from `main.ts:1112-1158`
 *     (Phase 34.6 Plan 06, D-02). Plan 34.6-11 (REQ-34.6-05) originally
 *     hardened it by containing the renderer-supplied `path` against
 *     `GlobalConfig`'s own `defaultInstallPath` — gap plan 34.6-18 REMOVED
 *     that containment after `34.6-VERIFICATION.md` CR-01 found it rejected
 *     the cross-drive move the feature exists to perform. `T-34.5-C6-49-03`
 *     is now RE-DISPOSITIONED — bounded by the OS-native directory picker
 *     plus a shape check, not discharged — and the live control is
 *     `rendererPathGuard.assertPlausibleAbsolutePath`. See the inline
 *     comment at its registration below.
 *   - `importGame`: native Rust since Phase 98.2 (98.2-13), the `app-shell` slice
 *     (`import_native.rs`); not registered here.
 *
 * `checkGameUpdates`/`addToQueue` both "genuinely span
 * multiple store managers" (checklist step 2's own curated-import carve-out)
 * via the managers library, which each imports for itself — that import is
 * correct, not a discipline violation (RESEARCH Q2 confirmed the cost is
 * already sunk in the sidecar via `steamFlowRegistration.ts`'s load-bearing
 * first import below; RESEARCH D-01 confirms `downloadqueue.ts`'s own
 * import-time side effects are an accepted, already-prepared-for cost —
 * Phase 29 D-15 extracted `downloadManager`'s store declaration for exactly
 * this).
 *
 * Deliberately does NOT register five of `DownloadDialog`'s six channels
 * (`requestAppSettings`, `requestGameSettings`, `getGameOverride`,
 * `getGameSdl`, `getPrivateBranchPassword`) — confirmed unreachable on the
 * Steam depot path. The sixth, `checkDiskSpace`, IS now reachable on the
 * Steam quick-install path as 34.13-08's D-24 local validity probe — but it
 * needs no registration work here: it is already registered by a different
 * module, `sidecar/shellFilesFlowRegistration.ts:317`. The five queue-management channels
 * (`getDMQueueInformation`, `removeFromDMQueue`, `pauseCurrentDownload`,
 * `resumeCurrentDownload`, `cancelDownload`) are not sidecar channels at all: with `install`
 * and `updateGame` they are the Rust shell's `downloads` slice (93-17). Any
 * `DownloadDialog` channel invoke still keeps rejecting non-fatally with
 * `UNPORTED_CHANNEL_MARKER` per SEAM.md Load-Bearing Invariant B.
 *
 * Uses platformApi's own `ipcMain` directly (not `backend/ipc`'s typed
 * `addHandler`) — no file under `src/backend/sidecar/` may import the real
 * `electron` module.
 */

import type { IpcRegistry } from './ipcRegistry'
// Load-bearing FIRST import (mirrors steamFlowRegistration.ts's / plan
// 30-01's steamAuthFlowRegistration.ts's Phase 27 Plan 05 circular-dep fix):
// force `storeManagers/index.ts` to be the INITIALIZATION ENTRY before the
// direct `steam/installLocation` import below resolves.
// `storeManagers/index.ts` imports `steam/library` at its OWN top (which
// transitively pulls in `steam/games`) and only THEN constructs its eager
// the managers library (`new SteamLibraryManager()` ...), so entering through
// it lets every steam/* module finish defining its class export first.
// Entering through `steam/installLocation` DIRECTLY (as this file's own
// import below does) risks the same re-entrant `index.ts` mid-evaluation
// crash `steamFlowRegistration.ts`'s docstring documents
// (`SteamLibraryManager is not a constructor`, esbuild-bundle-only, ts-jest's
// init order differs) — this fix is per-file, not "once is enough", because
// each curated registration module is its own independent entry point into
// the bundle's module graph.
import { checkGameUpdates } from '../utils/checkGameUpdates'
import type { ManagerDepsSource } from '../services/managerDeps'
import { resolveGameTitle } from '../utils/gameTitle'
// Plan 34.6-06 (REQ-34.6-04): byte-equivalent port of moveInstall
// (main.ts:1112-1158, D-02). sendGameStatusUpdate is the same `backend/utils.ts` export main.ts itself imports for this
// handler.
import { sendGameStatusUpdate } from '../utils'
import { notify, showDialogBoxModalAuto } from '../dialog/dialog'
// Gap plan 34.6-18 (REQ-34.6-05, T-34.5-C6-49-03, 34.6-VERIFICATION.md
// CR-01): `moveInstall` validates its renderer-supplied `path`
// with `assertPlausibleAbsolutePath` -- shape/plausibility only, no
// containment root. Plan 34.6-11's `defaultInstallPath` containment is
// REMOVED: it was circular against the T-34.5-C6-49-03 adversary (the root
// is renderer-writable via `setSetting`) and it rejected the cross-drive
// move the feature exists to perform.
import {
  assertPlausibleAbsolutePath,
  PathShapeError
} from './rendererPathGuard'
import type { StatusUpdateDeps } from '../appRuntime'
import { logError, logInfo, LogPrefix } from '../logger'
import i18next from 'i18next'
import type { MoveGameArgs } from 'common/types'

// Plan 34.6-19 (REQ-34.6-05): the title of moveInstall's rejection dialog.
// `gamelib:installFlows.pathRejectedTitle` (and its inline default) is
// declared here for the catalogue extraction.
function rejectedPathDialogTitle(): string {
  return i18next.t(
    'gamelib:installFlows.pathRejectedTitle',
    "Can't use that location"
  )
}

export type InstallFlowDeps = ManagerDepsSource & {
  ipc: Pick<IpcRegistry, 'handle'>
}

/** The renderer push plus the boot's event bus, for the status helpers. */
function statusDeps(
  deps: Pick<InstallFlowDeps, 'host' | 'appRuntime'>
): StatusUpdateDeps {
  return {
    sendFrontendMessage: deps.host.sendFrontendMessage,
    appRuntime: deps.appRuntime
  }
}

/**
 * Registers the two install-slice invoke handlers, `checkGameUpdates` and `moveInstall` (`install` and `updateGame` are not among
 * them: they are native invokes of the Rust `downloads` slice). Called once from
 * `handlers.ts` — this module owns no side effects at import time beyond the
 * imports above; the caller decides when registration onto the handler
 * registry happens.
 */
export function registerInstallFlows(deps: InstallFlowDeps): void {
  // Phase 90.1 (90.1-20, D-06, D-15): `getSteamUpdateInfo` and `getSteamOptInDlc` are native invokes of the Rust
  // `steaminstall` slice (`nativeChannels.json`, `steaminstall_dispatch.rs`), with the same replies. The sidecar
  // registers neither, so each channel has one owner (no fallback).

  deps.ipc.handle('checkGameUpdates', async () =>
    checkGameUpdates({ managers: deps.managers, config: deps.config })
  )

  // 90.2-22: listSteamLibraryTargets, getSteamInstallAppTargets and getSteamDeleteRoute are native invokes of the
  // Rust `steamlaunch` slice (`nativeChannels.json`, `steamlaunch_dispatch.rs`), with the same replies and the same
  // closed reply on every failure. The sidecar registers none of them, so each channel has one owner (no fallback).

  // T-34.5-C6-49-03 (Tampering, mitigate — RE-DISPOSITIONED, gap plan 34.6-18,
  // REQ-34.6-05, 34.6-VERIFICATION.md CR-01): `path` is renderer-supplied and
  // reaches a real filesystem move. Mitigation is now picker-bounded +
  // shape-validated: in normal operation `path` originates from an OS-native
  // directory picker (`window.api.openDialog({ properties: ['openDirectory'] })`
  // in `GameSubMenu/index.tsx`'s `onMoveInstallYesClick`) -- the user's own
  // selection is the grant -- and at this boundary
  // `rendererPathGuard.assertPlausibleAbsolutePath` rejects a non-string,
  // empty/whitespace, NUL-bearing, relative, or `..`-segment-bearing value
  // as the FIRST statement of this handler, before any status update or
  // filesystem call. Plan 34.6-11's PRIOR mitigation -- containment against
  // `GlobalConfig`'s `defaultInstallPath` -- was REMOVED because it was
  // circular against the adversary this threat names (`defaultInstallPath`
  // is renderer-writable via `setSetting`, `settingsFlowRegistration.ts:160`
  // -- a renderer that can call `moveInstall` could first widen its own root
  // via `setSetting` and then move anywhere) AND because it rejected the
  // cross-drive move this feature exists to perform (`34.6-VERIFICATION.md`
  // CR-01). Surviving sub-contracts, UNCHANGED: the validator is a GATE -- a
  // legitimate `path` is passed downstream UNCHANGED (never a resolved/
  // rewritten variant), so byte-equivalence holds; on rejection the terminal
  // `done` status is still emitted (so the renderer never wedges on `moving`,
  // T-34.6-31) and the named `PathShapeError` is then rethrown to the invoke
  // caller -- never silently substituted with a fallback path (REQ-37-06's
  // split); the logged message deliberately never includes the rejected path
  // itself (T-34.6-32 -- this is a public fork whose users paste logs).
  // ACCEPTED RESIDUAL (T-34.5-C6-49-03-R, declared): a compromised renderer
  // can still call this channel directly with any absolute, non-traversing
  // path, bypassing the picker entirely -- the same exposure every other
  // filesystem-touching sidecar channel carries. Accepted at ASVS L1 for a
  // local desktop launcher.
  deps.ipc.handle(
    'moveInstall',
    async (_event: unknown, ...args: unknown[]): Promise<void> => {
      const { appName, path, runner } = (args[0] ?? {}) as MoveGameArgs

      try {
        assertPlausibleAbsolutePath(path, 'moveInstall')
      } catch (error) {
        if (error instanceof PathShapeError) {
          logError(
            'moveInstall: rejected a renderer-supplied path that is not a plausible absolute filesystem path',
            LogPrefix.Backend
          )
          // Plan 34.6-19 (REQ-34.6-05, 34.6-VERIFICATION.md gap): the
          // rejection was previously silent to the user -- only the
          // logError above plus the terminal 'done' status below, which
          // reads as the app doing nothing. Surface it. No `event`
          // property, same rationale as the existing error-branch dialog
          // below: every sidecar invoke handler's `_event` is always
          // `undefined` at runtime. Neither string interpolates `path`
          // (T-34.6-32).
          showDialogBoxModalAuto(deps.host, {
            title: rejectedPathDialogTitle(),
            message: i18next.t(
              'gamelib:installFlows.pathRejectedBodyMove',
              `GameLib couldn't move this game there. The destination has to be a full folder path with no ".." steps in it. Pick the destination folder again.`
            ),
            type: 'ERROR'
          })
          sendGameStatusUpdate(statusDeps(deps), {
            appName,
            runner,
            status: 'done'
          })
        }
        throw error
      }

      sendGameStatusUpdate(statusDeps(deps), {
        appName,
        runner,
        status: 'moving'
      })

      // Quick task 260905-luf: was a bare, unguarded destructure -- a Steam
      // GameInfo double cache miss (games.ts's `{}` sentinel) made `title`
      // `undefined` here, notifying with a nameless subject. No queue
      // element is in scope at this call site (unlike downloadqueue.ts's
      // processNotification), so the chain is `live.title || appName`.
      const title = resolveGameTitle(deps.managers.library, runner, appName)
      notify(deps.host, {
        title,
        body: i18next.t('notify.moving', 'Moving Game')
      })

      const moveRes = await deps.managers.library[runner]
        .getGame(appName)
        .moveInstall(path)
      if (moveRes.status === 'error') {
        notify(deps.host, {
          title,
          body: i18next.t('notify.error.move', 'Error Moving Game')
        })
        logError(
          `Error while moving ${appName} to ${path}: ${moveRes.error} `,
          LogPrefix.Backend
        )

        // No `event` property (sidecar invoke handlers never have a real one — this handler's
        // own `_event` is always `undefined` at runtime, per sidecarRpc.ts's dispatchInvoke,
        // exactly like every handler here): takes
        // `showDialogBoxModalAuto`'s `sendFrontendMessage('showDialog', ...)` branch
        // (`dialog.ts:23-31`), which never throws. `main.ts`'s own `event` argument was always
        // the real invoke event; omitting it here is the same mechanical, non-semantic
        // adaptation `clearCache` already uses in `shellFilesFlowRegistration.ts`.
        showDialogBoxModalAuto(deps.host, {
          title: i18next.t('box.error.title', 'Error'),
          message: i18next.t(
            'box.error.moving',
            'Error Moving Game {{error}}',
            { error: moveRes.error }
          ),
          type: 'ERROR'
        })
      }

      if (moveRes.status === 'done') {
        notify(deps.host, { title, body: i18next.t('notify.moved') })
        logInfo(`Finished moving ${appName} to ${path}.`, LogPrefix.Backend)
      }

      sendGameStatusUpdate(statusDeps(deps), {
        appName,
        runner,
        status: 'done'
      })
    }
  )

  // 98.2-13: `importGame` is a native invoke of the Rust `app-shell` slice (`nativeChannels.json`,
  // `import_native.rs`), with the same reply, dialogs and statuses. The sidecar no longer registers it.
}
