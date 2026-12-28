import { Runner } from 'common/types'
import { isInvokeTimeout, reportRowActionFailure } from './rowAction'

// Not exported: used only within this module (same ts-prune precedent as
// `rowAction.ts`).
interface ToggleShortcutsOptions {
  hasShortcuts: boolean
  appName: string
  runner: Runner
  setHasShortcuts: (exists: boolean) => void
  setBusy: (busy: boolean) => void
  /** Phase 100: the Install tab's switch row reports an inline failure. */
  setFailed?: (failed: boolean) => void
  /**
   * D-24: the position the switch shows while the call runs, null once it ends.
   */
  setPending?: (target: boolean | null) => void
}

/**
 * Todo `2026-10-12-gamesubmenu-shows-remove-shortcuts-before-the-write-is-known`
 * (quick 261012-ca6).
 *
 * The old ⋮ menu used to flip `hasShortcuts` the moment it fired the send-kind
 * `addShortcut`/`removeShortcut`, before anyone knew whether the write worked,
 * so a failed add left the menu reading "Remove shortcuts" and a second click
 * ran the remove path against shortcuts that were never written.
 *
 * Both channels are invoke-kind now and resolve whether a shortcut GameLib
 * wrote is on disk once the work has settled. A same-named item GameLib did
 * not write is not one (quick 261204-oyh): Remove would refuse to delete it.
 * That answer, and nothing else, sets the state. It is "do GameLib's
 * shortcuts exist now", not "did the call succeed": a partial
 * write (one of two files written) shows "Remove shortcuts" because a
 * removable shortcut exists, and an add that wrote nothing does not flip.
 * `result === true` keeps a malformed reply from flipping the state.
 *
 * D-24: the switch moves at once. `setPending` carries the requested position
 * while the call runs; the state itself is still set from the answer alone, so
 * a contradiction or a rejection reverts the switch by clearing the pending
 * position. A rejection leaves the state unchanged.
 *
 * An invoke timeout (CR-02) is not a failure: the backend may still be working,
 * so the state is re-read from disk (`shortcutsExists`) and no failure shows.
 *
 * `setBusy(false)` runs in `finally`, so the spinner cannot stick. This never
 * rethrows: React does not await an onClick promise, so a rethrow would become
 * an unhandled rejection.
 *
 * Phase 100 (D-12, D-18): the optional `setFailed` reports the failure rule to
 * the Install tab's switch row. It is cleared when the toggle starts and set
 * when the call rejects or the sidecar's answer contradicts the request (an add
 * that answers "no shortcut exists", a remove that answers "one still exists").
 * The state itself is still set from the answer alone; `setFailed` only drives
 * the inline "couldn't update" text and its Retry link.
 */
export async function toggleShortcuts({
  hasShortcuts,
  appName,
  runner,
  setHasShortcuts,
  setBusy,
  setFailed,
  setPending
}: ToggleShortcutsOptions): Promise<void> {
  setBusy(true)
  setFailed?.(false)
  setPending?.(!hasShortcuts)
  const channel = hasShortcuts ? 'removeShortcut' : 'addShortcut'

  try {
    const result = hasShortcuts
      ? await window.api.removeShortcut(appName, runner)
      : await window.api.addShortcut(appName, runner, true)

    setHasShortcuts(result === true)
    // A removal is only done when no shortcut exists any more; an add only when
    // one does. An answer that contradicts the request is a failure (D-18).
    setFailed?.(hasShortcuts ? result === true : result !== true)
  } catch (error) {
    if (isInvokeTimeout(error)) {
      await rereadShortcuts(channel, appName, runner, setHasShortcuts)
      return
    }

    let errorText = '<unstringifiable error>'
    try {
      errorText =
        error instanceof Error ? (error.stack ?? error.message) : String(error)
    } catch {
      // keep the fallback errorText
    }

    try {
      // `error` is passed as a second ARGUMENT, not interpolated, so the
      // console formats it lazily and a hostile value cannot break the line.
      console.error(`${channel} failed for ${appName}:`, error)
    } catch {
      // the log call below must still run
    }

    try {
      window.api.logError(`${channel} failed for ${appName}: ${errorText}`)
    } catch (logErr) {
      try {
        console.error(
          'logError failed while reporting a shortcut failure:',
          logErr
        )
      } catch {
        // nothing left to try
      }
    }
    setFailed?.(true)
  } finally {
    setPending?.(null)
    setBusy(false)
  }
}

/** CR-02: the outcome of a timed-out call is unknown, so ask the disk. */
async function rereadShortcuts(
  channel: string,
  appName: string,
  runner: Runner,
  setHasShortcuts: (exists: boolean) => void
): Promise<void> {
  try {
    window.api.logInfo(
      `${channel} for ${appName}: the invoke timed out while the backend may still be working, so the switch re-reads the disk`
    )
  } catch {
    // a missing log signal must not stop the re-read
  }

  try {
    const exists = await window.api.shortcutsExists(appName, runner)
    setHasShortcuts(exists === true)
  } catch (probeError) {
    reportRowActionFailure({
      action: 'shortcutsExists',
      appName,
      error: probeError
    })
  }
}
