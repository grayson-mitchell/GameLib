import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { ManagerDeps, SteamUserSliceDeps } from 'backend/services/types'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { applySignInVerdict } from 'backend/signInProbe/verdict'

/**
 * `steamSignInChanged` (Phase 90, 90-15, P-10): the one ack-less frame the Rust Steam services (`gamelib-steamsvc`'s
 * `SignInSink`, through the shell's `ShellSignInSink`) send the sidecar when a sign-in changes. The sign-in probe owner
 * (the fence, the outcome map, the persisted `credentialsMissing` flag) stays TS until Phase 94, so the change is
 * applied here, through the same three calls the TypeScript `SteamUser` made itself:
 *
 * - `signedIn`: `noteSignInSucceeded('steam')`, which bumps the epoch, records `healthy` and re-publishes.
 * - `signedOut`: the shim drops its TS-held leases (the `rust.reset()` half of the old logout: Rust has already fenced
 *   the session, so nothing is sent), then `noteSignedOut('steam')`, which bumps the epoch, drops the outcome and
 *   re-publishes.
 * - `verdict`: `applySignInVerdict` with the epoch captured at receipt, then record and publish only when the flag
 *   moved (`latched` or `cleared`), the `reportLogonVerdict` body.
 *
 * The epoch is captured when the frame is received, not when Rust decided: Rust's own sign-in epoch has already fenced
 * a stale verdict before it sent one, and frames arrive in the order Rust sent them, so a verdict that follows a
 * `signedOut` frame is the current account's and is applied.
 *
 * The frame is shell-only (not in the renderer allow-list) and is validated again here with its strict schema; a
 * malformed one is dropped. A lost frame costs a status push, never a state: the verdict is re-derived by the next
 * probe. Nothing is logged from the payload. Sidecar exit contract: synchronous, no timer, watcher, socket or child,
 * so nothing to unref() and no in-flight work. The listener is a schedule row, deleted in Phase 94 with the probe
 * state it feeds.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

export function registerSteamSignInChangedListener(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: () => Pick<ManagerDeps, 'signIn' | 'stores' | 'sendFrontendMessage'> &
    SteamUserSliceDeps<'dropLeases'>
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.steamSignInChanged.safeParse(args)
    if (!parsed.success) return
    const [{ kind, outcome }] = parsed.data
    const { signIn, stores, sendFrontendMessage, steamUser } = deps()
    if (kind === 'signedIn') {
      signIn.outcomes.noteSignInSucceeded('steam')
      return
    }
    if (kind === 'signedOut') {
      steamUser.dropLeases()
      signIn.outcomes.noteSignedOut('steam')
      return
    }
    // A verdict always carries an outcome (the schema's refinement), so this is for the type only.
    if (outcome === undefined) return
    const result = applySignInVerdict(
      { stores, epochs: signIn.epochs, sendFrontendMessage },
      'steam',
      outcome,
      signIn.epochs.capture('steam')
    )
    if (result !== 'latched' && result !== 'cleared') return
    signIn.outcomes.record('steam', outcome)
    signIn.outcomes.publish()
  }
  ipc.on('steamSignInChanged', listener)
}
