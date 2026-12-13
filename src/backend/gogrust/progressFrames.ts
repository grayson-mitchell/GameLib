import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { GameStatus } from 'common/types'
import { logWarning, LogPrefix } from 'backend/logger'
import type { AppRuntime } from 'backend/appRuntime'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/** The one line a progress frame that fails its schema leaves, with nothing from the frame in it. */
export const GOG_PROGRESS_FRAME_DROPPED =
  'gogProgress: dropped a frame that failed its schema'

/**
 * Wires the shell's `gogProgress` frame into the backend event bus (Phase 92.1-06, D-12). The Rust GOG install, update and
 * repair send each parsed progress block to the renderer themselves (`progressUpdate`) and, as this frame, to the sidecar, so the
 * TypeScript install-stall watchdog (`installStallWatchdog.ts`) keeps seeing the advance it re-arms on: this emits the bus half
 * of `sendProgressUpdate`, `progressUpdate-<appName>`, and nothing else (the frontend half is already sent).
 *
 * The frame is shell-originated (not in the renderer allow-list) and is validated again here, so a malformed frame is dropped
 * with one fixed line, not delivered. A number the parser could not read arrives as `null` and leaves the payload as an absent
 * field. One call at boot; it creates no timer or handle (sidecar exit contract). Phase 93 deletes it with the watchdog.
 */
export function registerGogProgressListener(
  ipc: Pick<IpcRegistry, 'on'>,
  events: Pick<AppRuntime['events'], 'emit'>
): void {
  ipc.on('gogProgress', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.gogProgress.safeParse(args)
    if (!parsed.success) {
      logWarning(GOG_PROGRESS_FRAME_DROPPED, LogPrefix.Gog)
      return
    }
    const { appName, runner, status, progress } = parsed.data[0]
    const payload: GameStatus = {
      appName,
      runner,
      status,
      progress: {
        bytes: progress.bytes,
        eta: progress.eta,
        ...(progress.percent !== null && { percent: progress.percent }),
        ...(progress.diskSpeed !== null && { diskSpeed: progress.diskSpeed }),
        ...(progress.downSpeed !== null && { downSpeed: progress.downSpeed })
      }
    }
    events.emit(`progressUpdate-${appName}`, payload)
  })
}
