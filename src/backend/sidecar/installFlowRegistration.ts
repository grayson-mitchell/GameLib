/**
 * Curated install-slice channel registration (originally Phase 30 Plan 02, D-05a/D-05b/D-07/D-08/D-12). `checkGameUpdates`
 * is the one channel the sidecar still registers; the rest went native.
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
 *   - `moveInstall`: native Rust since Phase 98.2 (98.2-20), the `app-shell` slice
 *     (`move_native.rs`); not registered here.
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

export type InstallFlowDeps = ManagerDepsSource & {
  ipc: Pick<IpcRegistry, 'handle'>
}

/**
 * Registers the one install-slice invoke handler, `checkGameUpdates`. Called once from `handlers.ts` — this module owns no
 * side effects at import time beyond the imports above; the caller decides when registration onto the handler registry
 * happens.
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

  // 98.2-13 and 98.2-20: `importGame` and `moveInstall` are native invokes of the Rust `app-shell` slice
  // (`nativeChannels.json`; `import_native.rs`, `move_native.rs`). The sidecar registers neither.
}
