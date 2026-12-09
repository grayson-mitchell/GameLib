import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { logWarning, LogPrefix } from 'backend/logger'
import type { ManagerDeps } from 'backend/services/types'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { offerWindowsReinstall } from 'backend/macArch/recovery'

/**
 * The shell-originated, ack-less frame Rust's Epic library sends when a native Mac title settles on a 32-bit verdict (91.2-08,
 * D-48 bits32). Rust owns the verdict (it is recorded and applied before the frame is sent); what is left here is the "install the
 * Windows version" offer, which a lost frame only costs, so there is no ack, retry or outbox. The channel is shell-only, is
 * validated again here with its strict schema and a bad frame is dropped with one fixed line. The listener creates no timer or
 * handle and does nothing at import.
 */

type Listener = (event: unknown, ...args: unknown[]) => void

/** The one line a frame that fails its schema leaves, with nothing from the frame in it. */
export const LEGENDARY_MAC_ARCH_VERDICT_DROPPED =
  'legendaryMacArchVerdict: dropped a frame that failed its schema'

/**
 * `legendaryMacArchVerdict`: queue the Windows reinstall offer for a 32-bit Mac Epic title, on the same prompt chain the TS sweep
 * used (so two offers never stack their dialogs), never awaited here. The frame only queues the offer: the user's answer to the
 * prompt starts any reinstall. `manager` is read per frame, because ManagerDeps is built from the services after the handlers are
 * registered; a frame that arrives before then is not replayed.
 */
export function registerLegendaryMacArchVerdictListener(
  ipc: Pick<IpcRegistry, 'on'>,
  manager: () => ManagerDeps
): void {
  const listener: Listener = (_event, ...args) => {
    const parsed =
      sidecarInternalSendArgs.legendaryMacArchVerdict.safeParse(args)
    if (!parsed.success) {
      logWarning(LEGENDARY_MAC_ARCH_VERDICT_DROPPED, LogPrefix.Legendary)
      return
    }
    const [{ appName }] = parsed.data
    const deps = manager()
    let title: string | undefined
    try {
      title = deps.libraryManagers.legendary.getGameInfo(appName)?.title
    } catch {
      title = undefined
    }
    deps.miscRuntime.macArchPrompts.enqueue(() =>
      offerWindowsReinstall(deps, 'legendary', appName, title)
    )
  }
  ipc.on('legendaryMacArchVerdict', listener)
}
