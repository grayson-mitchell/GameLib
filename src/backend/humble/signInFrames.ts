import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { ManagerDeps } from 'backend/services/types'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/**
 * `humbleSignInChanged` (Phase 94, 94-28, D-24): the one ack-less frame Rust's Humble sign-in owner
 * (`gamelib-humble`'s `user::sign_in`) sends the sidecar when a sign-in completes or a disconnect finishes. The sidecar's
 * sign-in probe owner (the epoch fence and the outcome map) is still TS until the Humble switch (94-29), so the two notes
 * are applied here through the same two calls the TypeScript `HumbleUser` made itself:
 *
 * - `signedIn`: `noteSignInSucceeded('humble')`, which bumps the epoch, records `healthy` and re-publishes.
 * - `signedOut`: `noteSignedOut('humble')`, which bumps the epoch, drops the outcome and re-publishes.
 * - a null note is a state change that is neither: nothing is applied (the store flag is Rust's to write).
 *
 * Nothing sends the frame until 94-29 registers the Humble channels in Rust, so until then the listener is idle. It is
 * shell-only (not in the renderer allow-list) and the payload is validated again here with its strict schema; a malformed
 * frame is dropped. Nothing is logged from the payload. Sidecar exit contract: synchronous, no timer, watcher, socket or
 * child, so nothing to unref() and no in-flight work.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

export function registerHumbleSignInChangedListener(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: () => Pick<ManagerDeps, 'signIn'>
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.humbleSignInChanged.safeParse(args)
    if (!parsed.success) return
    const [{ note }] = parsed.data
    if (note === 'signedIn') {
      deps().signIn.outcomes.noteSignInSucceeded('humble')
    } else if (note === 'signedOut') {
      deps().signIn.outcomes.noteSignedOut('humble')
    }
  }
  ipc.on('humbleSignInChanged', listener)
}
