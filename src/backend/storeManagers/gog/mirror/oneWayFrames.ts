import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { AppRuntime } from 'backend/appRuntime'
import type { ManagerDeps } from 'backend/services/types'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { applySignInVerdict } from 'backend/signInProbe/verdict'
import { offerWindowsReinstall } from 'backend/macArch/recovery'
import type { DMQueueElement } from 'common/types'
import type { z } from 'zod'
import type { gogLibraryChanged } from 'common/types/ipc/sidecarInternal'

/**
 * The shell-originated, ack-less frames Rust's GOG library sends the sidecar (Phase 92.1-06, D-12, D-14, D-22). Each channel is
 * shell-only (not in the renderer allow-list) and is validated again here with its strict schema, so a bad frame is dropped with
 * one fixed line holding nothing from the frame. The listeners are synchronous: they create no timer or handle and do nothing at
 * import (the sidecar exit contract), and they write no GOG store: Rust is the one writer.
 */

/**
 * What the library listener needs of the mirror: the one write it makes. Named here, not imported from the mirror's file, so the
 * listener stays a leaf of the schedule (`gogShimSchedule.test.ts` lists the mirror's callers by import).
 */
interface GogLibraryFrameSink {
  applyFrame(frame: z.infer<typeof gogLibraryChanged>): 'applied' | 'stale'
}

/** The one line a library frame that fails its schema leaves, with nothing from the frame in it. */
const GOG_LIBRARY_FRAME_DROPPED =
  'gogLibraryChanged: dropped a frame that failed its schema'

/** The one line a library delta whose rev is not newer than the mirror's leaves. */
const GOG_LIBRARY_FRAME_STALE =
  'gogLibraryChanged: dropped a frame that is not newer than the mirror'

/**
 * `gogLibraryChanged`: one rev of Rust's GOG library, applied to the read-only mirror. `mirror` is read per frame, because the
 * runtime is built at boot, after the handlers are registered.
 */
export function registerGogLibraryChangedListener(
  ipc: Pick<IpcRegistry, 'on'>,
  mirror: () => GogLibraryFrameSink
): void {
  ipc.on('gogLibraryChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.gogLibraryChanged.safeParse(args)
    if (!parsed.success) {
      logWarning(GOG_LIBRARY_FRAME_DROPPED, LogPrefix.Gog)
      return
    }
    if (mirror().applyFrame(parsed.data[0]) === 'stale') {
      logInfo(GOG_LIBRARY_FRAME_STALE, LogPrefix.Gog)
    }
  })
}

/** The one line an awaiting-user frame that fails its schema leaves, with nothing from the frame in it. */
const GOG_INSTALL_AWAITING_USER_FRAME_DROPPED =
  'gogInstallAwaitingUser: dropped a frame that failed its schema'

/**
 * `gogInstallAwaitingUser`: the install stall watchdog's pause while a GOG install waits on the user (`setup.rs`
 * `AwaitingUser`), `awaiting: true` when the wait begins and `false` when it ends, whatever ended it. Re-emitted as the
 * `installAwaitingUser-<appName>` bus event the watchdog listens on, until Phase 93 deletes both (D-12). One emit per frame.
 */
export function registerGogInstallAwaitingUserListener(
  ipc: Pick<IpcRegistry, 'on'>,
  events: Pick<AppRuntime['events'], 'emit'>
): void {
  ipc.on('gogInstallAwaitingUser', (_event: unknown, ...args: unknown[]) => {
    const parsed =
      sidecarInternalSendArgs.gogInstallAwaitingUser.safeParse(args)
    if (!parsed.success) {
      logWarning(GOG_INSTALL_AWAITING_USER_FRAME_DROPPED, LogPrefix.Gog)
      return
    }
    const { appName, awaiting } = parsed.data[0]
    events.emit(`installAwaitingUser-${appName}`, awaiting)
  })
}

/** The one line a sign-in frame that fails its schema leaves, with nothing from the frame in it. */
const GOG_SIGN_IN_FRAME_DROPPED =
  'gogSignInChanged: dropped a frame that failed its schema'

/**
 * `gogSignInChanged` (D-22): the one ack-less frame Rust's GOG sign-in owner (`auth/frame.rs`) sends when the sign-in changes.
 * The sign-in probe owner (the fence, the outcome map, the persisted `expired` flag) stays TS until Phase 94, so the change is
 * applied here through the same three calls the `steamSignInChanged` listener makes:
 *
 * - `signedIn`: `noteSignInSucceeded('gog')`, which bumps the epoch, records `healthy` and re-publishes.
 * - `signedOut`: `noteSignedOut('gog')`, which bumps the epoch, drops the outcome and re-publishes.
 * - `verdict`: `applySignInVerdict` with the epoch captured at receipt, then record and publish only when the flag moved
 *   (`latched` or `cleared`).
 *
 * The Rust `Verdict` emitter lands with the probe-pass port in 92.2; the listener already handles the kind so 92.2 adds no TS.
 * The payload is labels only (T-92-88) and is validated again here with its strict schema; a malformed frame is dropped with one
 * fixed line. A lost frame costs a status push, never a state. `deps` is read per frame, because ManagerDeps is built from the
 * services after the handlers are registered.
 */
export function registerGogSignInChangedListener(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: () => Pick<ManagerDeps, 'signIn' | 'stores' | 'sendFrontendMessage'>
): void {
  ipc.on('gogSignInChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.gogSignInChanged.safeParse(args)
    if (!parsed.success) {
      logWarning(GOG_SIGN_IN_FRAME_DROPPED, LogPrefix.Gog)
      return
    }
    const [{ kind, outcome }] = parsed.data
    const { signIn, stores, sendFrontendMessage } = deps()
    if (kind === 'signedIn') {
      signIn.outcomes.noteSignInSucceeded('gog')
      return
    }
    if (kind === 'signedOut') {
      signIn.outcomes.noteSignedOut('gog')
      return
    }
    // A verdict always carries an outcome (the schema's refinement), so this is for the type only.
    if (outcome === undefined) return
    const result = applySignInVerdict(
      { stores, epochs: signIn.epochs, sendFrontendMessage },
      'gog',
      outcome,
      signIn.epochs.capture('gog')
    )
    if (result !== 'latched' && result !== 'cleared') return
    signIn.outcomes.record('gog', outcome)
    signIn.outcomes.publish()
  })
}

/** The one line a redistributables frame that fails its schema leaves, with nothing from the frame in it. */
const GOG_REDIST_QUEUED_FRAME_DROPPED =
  'gogRedistQueued: dropped a frame that failed its schema'

/** The one line a redistributables element the download queue refused leaves, with nothing from the element or the error in it. */
const GOG_REDIST_QUEUE_FAILED =
  'gogRedistQueued: the download queue refused the redistributables update'

/**
 * `gogRedistQueued` (D-17, Decision 4 of 92-20): the redistributables update Rust's GOG boot found due, as the download-queue
 * element `createRedistDMQueueElement` built. It is added to the download queue unless an element with the same app name
 * (`gog-redist`) is already queued, the TS `pushRedistUpdateToQueue` rule. The add is not awaited (the frame has no reply); a
 * queue that refuses it leaves one fixed line. `manager` is read per frame, because ManagerDeps is built from the services after
 * the handlers are registered. The listener creates no timer or handle and does nothing at import.
 */
export function registerGogRedistQueuedListener(
  ipc: Pick<IpcRegistry, 'on'>,
  manager: () => Pick<ManagerDeps, 'getDownloadQueue'>
): void {
  ipc.on('gogRedistQueued', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.gogRedistQueued.safeParse(args)
    if (!parsed.success) {
      logWarning(GOG_REDIST_QUEUED_FRAME_DROPPED, LogPrefix.Gog)
      return
    }
    // The strict schema holds the element to the shape the download queue's own builder makes; its `gameInfo` is the library's
    // own entry, which the schema only checks to be an object.
    const element = parsed.data[0] as unknown as DMQueueElement
    const queue = manager().getDownloadQueue()
    const queued = queue
      .getQueueInformation()
      .elements.some((e) => e.params.appName === element.params.appName)
    if (queued) return
    queue.addToQueue(element).catch(() => {
      logWarning(GOG_REDIST_QUEUE_FAILED, LogPrefix.Gog)
    })
  })
}

/** The one line a 32-bit verdict frame that fails its schema leaves, with nothing from the frame in it. */
const GOG_MAC_ARCH_VERDICT_FRAME_DROPPED =
  'gogMacArchVerdict: dropped a frame that failed its schema'

/**
 * `gogMacArchVerdict` (D-17, Decision 3 of 92-18): Rust's GOG sweep recorded a native Mac title as 32-bit; queue the "install the
 * Windows version" offer on the same prompt chain the legendary listener and the TS sweep use (so two offers never stack their
 * dialogs), never awaited here. Rust owns the verdict (recorded and applied before the frame); a lost frame only costs the offer.
 * `manager` is read per frame; the listener creates no timer or handle.
 */
export function registerGogMacArchVerdictListener(
  ipc: Pick<IpcRegistry, 'on'>,
  manager: () => ManagerDeps
): void {
  ipc.on('gogMacArchVerdict', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.gogMacArchVerdict.safeParse(args)
    if (!parsed.success) {
      logWarning(GOG_MAC_ARCH_VERDICT_FRAME_DROPPED, LogPrefix.Gog)
      return
    }
    const [{ appName }] = parsed.data
    const deps = manager()
    let title: string | undefined
    try {
      title = deps.libraryManagers.gog.getGameInfo(appName)?.title
    } catch {
      title = undefined
    }
    deps.miscRuntime.macArchPrompts.enqueue(() =>
      offerWindowsReinstall(deps, 'gog', appName, title)
    )
  })
}
