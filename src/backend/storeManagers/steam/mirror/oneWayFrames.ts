import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { ManagerDeps } from 'backend/services/types'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { promptI386Recovery } from '../library/macArch'
import { formatMacArch32KnownFixEntry } from '../macArchKnownFix'
import { clearAndUnwatchPendingAdoption } from '../adoptionWatch'
import { noteAdoptionSignedIn } from '../adoptionStatus'

/**
 * The two shell-originated, ack-less frames Rust's steam poll sink sends for the state that stays TS-side (Phase 89,
 * D-27). Rust owns the state itself (the install, the arch verdict, the adoption record); what is left here is a
 * status push and a prompt, both of which a lost frame only delays, so there is no ack, retry or outbox. Each
 * channel is shell-only (not in the renderer allow-list), is validated again here with its strict schema and is
 * dropped when malformed. Each listener is a schedule row, deleted in Phase 90 with the TS that consumes it. Neither
 * creates a timer or handle.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

/**
 * `steamAdoptionState`: Steam adopted (or has not adopted) a GameLib-written install (Phase 81 D-03, D-07). An adopted
 * install is done, so the pending-adoption record is cleared and the watch dropped; otherwise the latest signed-in
 * reading is stored and the page status pushed once, so the note switches between "restart once" and "Sign in to
 * Steam" without a reload. Clearing an absent record, and unwatching an entry Rust already dropped, are no-ops.
 */
export function registerSteamAdoptionStateListener(
  ipc: Pick<IpcRegistry, 'on'>,
  manager: () => ManagerDeps
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed = sidecarInternalSendArgs.steamAdoptionState.safeParse(args)
    if (!parsed.success) return
    const [{ appId, adopted, signedIn }] = parsed.data
    if (adopted) {
      clearAndUnwatchPendingAdoption(manager(), appId)
      logInfo(`steamAdoptionState appId=${appId} adopted`, LogPrefix.Steam)
    } else {
      noteAdoptionSignedIn(manager(), appId, signedIn)
    }
  }
  ipc.on('steamAdoptionState', listener)
}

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
