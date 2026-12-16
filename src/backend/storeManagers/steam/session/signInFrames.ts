import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { ManagerDeps, SteamUserSliceDeps } from 'backend/services/types'
import { logWarning, LogPrefix } from 'backend/logger'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/**
 * The two Steam sign-in frames the sidecar still hears (Phase 92.3, 92.3-14). The shell's Rust sign-in owner
 * (`signin_dispatch.rs`) owns the probe pass, the outcome map and every verdict; what stays here is the half of Steam's
 * sign-in the owner cannot reach, because the Steam session shim and its config store are TypeScript until Phase 98. Both
 * listeners are scheduled for deletion then (`steamServicesShimSchedule.test.ts`, deletedBy 98).
 *
 * - The lease-drop listener: `steamSignInChanged` (Phase 90, 90-15, P-10), the ack-less frame the Rust Steam
 *   services send when a sign-in changes. The shell's owner notes it and applies a verdict itself and still forwards it,
 *   because only the TypeScript shim holds the leases: on `signedOut` the shim drops them (the `rust.reset()` half of the
 *   old logout: Rust has already fenced the session, so nothing is sent). `signedIn` and `verdict` do nothing here.
 * - The credentials-missing listener: `steamCredentialsMissingChanged` (Decision D), the one-way frame the
 *   owner's flag store sends when a verdict latches or clears Steam's `credentialsMissing`. `true` sets the key in the
 *   TypeScript Steam config store and `false` deletes it (never stores `false`, as every flag store here does).
 *
 * Both frames are shell-only (not in the renderer allow-list) and are validated again here with their strict schemas; a
 * malformed one is dropped, and nothing is logged from a payload. A lost lease-drop frame costs a stale lease until the next
 * sign-in; a lost flag frame costs a stale flag until the next verdict, which the next probe pass re-derives. Sidecar exit
 * contract: synchronous, no timer, watcher, socket or child, so nothing to unref() and no in-flight work.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

/** The one line a flag frame that fails its schema leaves, with nothing from the frame in it. */
const STEAM_CREDENTIALS_FRAME_DROPPED =
  'steamCredentialsMissingChanged: dropped a frame that failed its schema'

export function registerSteamLeaseDropListener(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: () => SteamUserSliceDeps<'dropLeases'>
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.steamSignInChanged.safeParse(args)
    if (!parsed.success) return
    const [{ kind }] = parsed.data
    if (kind !== 'signedOut') return
    deps().steamUser.dropLeases()
  }
  ipc.on('steamSignInChanged', listener)
}

export function registerSteamCredentialsMissingListener(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: () => Pick<ManagerDeps, 'stores'>
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed =
      sidecarInternalSendArgs.steamCredentialsMissingChanged.safeParse(args)
    if (!parsed.success) {
      logWarning(STEAM_CREDENTIALS_FRAME_DROPPED, LogPrefix.Steam)
      return
    }
    const [{ credentialsMissing }] = parsed.data
    const { configStore } = deps().stores.steam
    if (credentialsMissing) {
      configStore.set('credentialsMissing', true)
    } else {
      configStore.delete('credentialsMissing')
    }
  }
  ipc.on('steamCredentialsMissingChanged', listener)
}
