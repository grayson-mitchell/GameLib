import { useEffect, useState } from 'react'
import type { Runner } from 'common/types'
import {
  isInvokeTimeout,
  optimisticChecked,
  reportRowActionFailure
} from './rowAction'
import { logShowInSteamActivation, type RowActivation } from './rowActivation'

/**
 * Phase 100 (D-01, D-12, D-18): the Show in Steam switch's state and handler,
 * moved here from the ⋮ menu, which Phase 100 removed.
 *
 * D-24: the switch (`steamChecked`) moves at once and shows the requested
 * position while the call runs. `addedToSteam` itself is set only from the
 * backend's answer, so clearing the pending position reverts it. A rejection,
 * or an add or a removal that answers false (which contradicts the request),
 * marks the row failed so it shows fixed text with Retry instead of an error
 * dialog; the raw error reaches only the log (T-100-19). An invoke timeout is not a failure
 * (CR-02): the state is re-read with `isAddedToSteam`. `handleAddToSteam` never
 * rethrows and always clears `steamRefresh`.
 *
 * `enabled` gates the probe: Steam games are already in Steam and never ask.
 */
export function useSteamShortcut(
  appName: string,
  runner: Runner,
  enabled: boolean
) {
  const [addedToSteam, setAddedToSteam] = useState<boolean>(false)
  const [steamRefresh, setSteamRefresh] = useState<boolean>(false)
  const [steamFailed, setSteamFailed] = useState<boolean>(false)
  const [steamPending, setSteamPending] = useState<boolean | null>(null)

  useEffect(() => {
    if (!enabled) return
    let cancelled = false
    // Check for game shortcuts on Steam; this runs for a game that is not
    // installed too, since the shortcut can outlive the install.
    window.api
      .isAddedToSteam(appName, runner)
      .then((added) => {
        if (!cancelled) setAddedToSteam(added)
      })
      .catch((error) =>
        reportRowActionFailure({ action: 'isAddedToSteam', appName, error })
      )
    return () => {
      cancelled = true
    }
  }, [enabled, appName, runner])

  // RF3: `activation` says what pressed the row; the Retry link passes none.
  async function handleAddToSteam(activation?: RowActivation) {
    logShowInSteamActivation({
      appName,
      runner,
      action: addedToSteam ? 'remove' : 'add',
      activation
    })
    setSteamFailed(false)
    setSteamRefresh(true)
    setSteamPending(!addedToSteam)
    try {
      if (addedToSteam) {
        await window.api.removeFromSteam(appName, runner).then((removed) => {
          if (removed) {
            setAddedToSteam(false)
            return
          }
          // WR-15: Steam still lists the game, so the switch stays on.
          reportRowActionFailure({
            action: 'removeFromSteam',
            appName,
            error: new Error('removeFromSteam answered false')
          })
          setSteamFailed(true)
        })
      } else {
        await window.api.addToSteam(appName, runner).then((added) => {
          setAddedToSteam(added)
          if (!added) {
            // D-18: the add answered false, which contradicts the request.
            reportRowActionFailure({
              action: 'addToSteam',
              appName,
              error: new Error('addToSteam answered false')
            })
            setSteamFailed(true)
          }
        })
      }
    } catch (error) {
      if (isInvokeTimeout(error)) {
        await rereadAddedToSteam()
        return
      }
      // A rejection (an unset GAMELIB_SHELL_EXE, a corrupt shortcuts.vdf, the
      // invoke bound) used to leave steamRefresh true until remount.
      reportRowActionFailure({
        action: addedToSteam ? 'removeFromSteam' : 'addToSteam',
        appName,
        error
      })
      setSteamFailed(true)
    } finally {
      setSteamPending(null)
      setSteamRefresh(false)
    }
  }

  // CR-02: the outcome of a timed-out call is unknown, so ask Steam's file.
  async function rereadAddedToSteam() {
    try {
      window.api.logInfo(
        `${addedToSteam ? 'removeFromSteam' : 'addToSteam'} for ${appName}: the invoke timed out while the backend may still be working, so the switch re-reads Steam`
      )
    } catch {
      // a missing log signal must not stop the re-read
    }

    try {
      setAddedToSteam(await window.api.isAddedToSteam(appName, runner))
    } catch (error) {
      reportRowActionFailure({ action: 'isAddedToSteam', appName, error })
    }
  }

  return {
    addedToSteam,
    steamChecked: optimisticChecked(addedToSteam, steamPending),
    steamRefresh,
    steamFailed,
    handleAddToSteam
  }
}
