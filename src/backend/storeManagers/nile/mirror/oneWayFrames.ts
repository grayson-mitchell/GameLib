import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { AppRuntime } from 'backend/appRuntime'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import type { z } from 'zod'
import type { nileLibraryChanged } from 'common/types/ipc/sidecarInternal'

/**
 * The shell-originated, ack-less frames Rust's Amazon library sends the sidecar (Phase 92.3, 92.3-07, D-12, D-14). Each channel is
 * shell-only (not in the renderer allow-list) and is validated again here with its strict schema, so a bad frame is dropped with
 * one fixed line holding nothing from the frame. The listeners are synchronous: they create no timer or handle and do nothing at
 * import (the sidecar exit contract), and they write no nile store: Rust is the one writer.
 *
 * There is no sign-in listener here: `nileSignInChanged` is consumed by the shell's sign-in owner, not the sidecar (Decision B).
 */

/**
 * What the library listener needs of the mirror: the one write it makes. Named here, not imported from the mirror's file, so the
 * listener stays a leaf of the schedule (`nileShimSchedule.test.ts` lists the mirror's callers by import).
 */
interface NileLibraryFrameSink {
  applyFrame(frame: z.infer<typeof nileLibraryChanged>): 'applied' | 'stale'
}

/** The one line a library frame that fails its schema leaves, with nothing from the frame in it. */
const NILE_LIBRARY_FRAME_DROPPED =
  'nileLibraryChanged: dropped a frame that failed its schema'

/** The one line a library delta whose rev is not newer than the mirror's leaves. */
const NILE_LIBRARY_FRAME_STALE =
  'nileLibraryChanged: dropped a frame that is not newer than the mirror'

/**
 * `nileLibraryChanged`: one rev of Rust's Amazon library, applied to the read-only mirror. `mirror` is read per frame, because the
 * runtime is built at boot, after the handlers are registered.
 */
export function registerNileLibraryChangedListener(
  ipc: Pick<IpcRegistry, 'on'>,
  mirror: () => NileLibraryFrameSink
): void {
  ipc.on('nileLibraryChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.nileLibraryChanged.safeParse(args)
    if (!parsed.success) {
      logWarning(NILE_LIBRARY_FRAME_DROPPED, LogPrefix.Nile)
      return
    }
    if (mirror().applyFrame(parsed.data[0]) === 'stale') {
      logInfo(NILE_LIBRARY_FRAME_STALE, LogPrefix.Nile)
    }
  })
}

/** The one line an awaiting-user frame that fails its schema leaves, with nothing from the frame in it. */
const NILE_INSTALL_AWAITING_USER_FRAME_DROPPED =
  'nileInstallAwaitingUser: dropped a frame that failed its schema'

/**
 * `nileInstallAwaitingUser`: the install stall watchdog's pause while an Amazon install waits on the user (`setup.rs`
 * `AwaitingUser`), `awaiting: true` when the wait begins and `false` when it ends, whatever ended it. Re-emitted as the
 * `installAwaitingUser-<appName>` bus event the watchdog listens on, the same event and the same path GOG's frame takes
 * (`registerGogInstallAwaitingUserListener`), until Phase 93 deletes both (D-12). One emit per frame.
 */
export function registerNileInstallAwaitingUserListener(
  ipc: Pick<IpcRegistry, 'on'>,
  events: Pick<AppRuntime['events'], 'emit'>
): void {
  ipc.on('nileInstallAwaitingUser', (_event: unknown, ...args: unknown[]) => {
    const parsed =
      sidecarInternalSendArgs.nileInstallAwaitingUser.safeParse(args)
    if (!parsed.success) {
      logWarning(NILE_INSTALL_AWAITING_USER_FRAME_DROPPED, LogPrefix.Nile)
      return
    }
    const { appName, awaiting } = parsed.data[0]
    events.emit(`installAwaitingUser-${appName}`, awaiting)
  })
}
