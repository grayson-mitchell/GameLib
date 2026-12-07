import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { ManagerDeps } from 'backend/services/types'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { promptI386Recovery } from '../library/macArch'
import { formatMacArch32KnownFixEntry } from '../macArchKnownFix'

/**
 * The shell-originated, ack-less frame Rust's steam poll sink sends for the state that stays TS-side (Phase 89, D-27).
 * Rust owns the state itself (the install, the arch verdict); what is left here is a prompt, which a lost frame only
 * delays, so there is no ack, retry or outbox. The channel is shell-only (not in the renderer allow-list), is validated
 * again here with its strict schema and is dropped when malformed. The listener is a schedule row, deleted with the TS
 * that consumes it. It creates no timer or handle. The other frame, `steamAdoptionState`, is handled in process by
 * Rust's steamlaunch slice since 90.2-25 (`adoption::on_adoption_state`), which deleted its listener here.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

/**
 * `steamMacArchVerdict`: the Mach-O check proved the arch (D-04). Rust has stored the verdict and updated the entry.
 * A `'32'` verdict logs the paste-ready known-fix entry line (with the title the mirror holds) and starts the i386
 * recovery prompt, never awaited here; a `'64'` verdict needs nothing more from TS.
 */
export function registerSteamMacArchVerdictListener(
  ipc: Pick<IpcRegistry, 'on'>,
  manager: () => ManagerDeps
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.steamMacArchVerdict.safeParse(args)
    if (!parsed.success) return
    const [{ appId, verdict }] = parsed.data
    if (verdict !== '32') return
    const deps = manager()
    logInfo(
      formatMacArch32KnownFixEntry(
        appId,
        deps.steamSession.libraryState.library.get(appId)?.title
      ),
      LogPrefix.Steam
    )
    promptI386Recovery(deps, appId).catch((err: unknown) => {
      logWarning(
        `steamMacArchVerdict: i386 recovery failed for app ${appId} (${err instanceof Error ? err.name : typeof err})`,
        LogPrefix.Steam
      )
    })
  }
  ipc.on('steamMacArchVerdict', listener)
}
