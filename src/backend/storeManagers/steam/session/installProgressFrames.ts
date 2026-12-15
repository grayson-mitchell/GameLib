import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { AppRuntimeSlice } from 'backend/appRuntime'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/**
 * `steamInstallProgress` (Phase 90.1, 90.1-20, Headline 4, Pitfall 1): the ack-less, ordered frame the Rust Steam install
 * path (`gamelib-steaminstall`'s `ProgressMapper`, through the shell's `ShellFrontend::bus`) sends the sidecar for every
 * progress payload of a Rust install. The download manager's stall watchdog (`withStallTimeout` in
 * `downloadmanager/installStallWatchdog.ts`) stays TS until Phase 93 and listens on the sidecar's own event bus for
 * `progressUpdate-<appName>`, re-arming its no-progress window on an advance. The TS install path emitted that event
 * itself (`utils.ts` `sendProgressUpdate`); a Rust install emits nothing in the sidecar, so without this frame every
 * Rust install longer than the window is aborted. The listener re-emits the payload, unchanged, on
 * `appRuntime.events`, once per frame.
 *
 * The shell frames only a progress advance (`sidecar_progress_frame` in `steaminstall_dispatch.rs`, 95.2-18). Nothing on
 * the bus consumes `gameStatusUpdate` (90.1-RESEARCH A4), and the cancel-delete's settling frame reaches the renderer only.
 *
 * The frame is shell-only (not in the renderer allow-list) and is validated again here with its strict schema: the event
 * is `progressUpdate-<numeric app id>`, the payload is the mapper's bounded progress shape and names the same game. A
 * malformed frame is dropped; a lost one costs one watchdog tick, never a state. Nothing is logged from the payload.
 * Sidecar exit contract: synchronous, no timer, watcher, socket or child, so nothing to unref() and no in-flight work.
 * The listener is a schedule row, deleted in Phase 93 with the download manager's watchdog it feeds.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

export function registerSteamInstallProgressListener(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: () => AppRuntimeSlice<'events'>
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.steamInstallProgress.safeParse(args)
    if (!parsed.success) return
    const [{ payload }] = parsed.data
    // The schema holds the frame's event equal to this name, the watchdog's own (`utils.ts` `sendProgressUpdate`).
    deps().appRuntime.events.emit(`progressUpdate-${payload.appName}`, payload)
  }
  ipc.on('steamInstallProgress', listener)
}
