/**
 * The Steam listener the sidecar still registers (Phase 27 Plan 04, quick-260908-ci2).
 *
 * `shellWindowFocused` is the install-state refresh trigger: the Rust shell sends it when the window
 * gains focus, and the real Steam library manager re-reads the install state.
 *
 * The two flows this module also registered are native invokes of the Rust shell: `launch` since
 * 98.2-06 (`src-tauri/src/launch_native.rs`) and `refreshLibrary` since 98.2-16
 * (`src-tauri/src/refresh_native.rs`).
 *
 * Curated-import rule: this module's import graph is held to exactly what its
 * flow touches, and nothing is added without a stated reason.
 */

// 66.1-22: the former load-bearing `import { managers.library } from '../storeManagers'`
// is gone; the managers arrive as `deps.managers` from the boot `store-managers` step, so this
// module cannot re-enter storeManagers/index.ts mid-evaluation.
import type { IpcRegistry } from './ipcRegistry'
import type { BootServices } from '../services/types'
import { logWarning, LogPrefix } from '../logger'
// SHELL_WINDOW_FOCUSED: the channel registerSteamFlows() below owns (quick-260908-ci2).
import { SHELL_WINDOW_FOCUSED } from 'common/types/sidecarTransport'

/**
 * Registers `shellWindowFocused` (install-state refresh trigger) as an
 * `ipcMain.on` send listener. Called once from `handlers.ts` — this module owns
 * no side effects at import time beyond registration; the caller decides when
 * registration onto the handler registry happens.
 */
export type SteamFlowDeps = Pick<BootServices, 'managers'> & {
  ipc: Pick<IpcRegistry, 'on'>
}

export function registerSteamFlows(deps: SteamFlowDeps): void {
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
  // `handleProtocolUrl` precedent (a channel with no renderer call site),
  // but `send`-kind, and the first of that kind on this transport to
  // originate from the shell.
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
