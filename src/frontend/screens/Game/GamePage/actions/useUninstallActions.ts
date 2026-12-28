import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { hasCapability } from 'common/storeCapabilities'
import type { GameInfo } from 'common/types'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import { useRowAction } from './rowAction'
// The route classifier stays where the ⋮ menu keeps it; plan 09 moves it.
import { uninstallNeedsConfirm } from './steamUninstallConfirm'

/**
 * Phase 100 (D-01, D-11, D-13): the danger zone's Uninstall and Remove all
 * handlers, moved here from the ⋮ menu, which Phase 100 removed.
 *
 * Both keep their confirmations (D-13, T-100-17, T-100-18). A non-Steam game
 * always opens UninstallModal. For a Steam game `uninstallNeedsConfirm` decides
 * between UninstallModal and Steam's own dialog; a rejected or malformed route
 * reply fails closed, so the modal opens.
 * Remove all copies asks "Remove all copies?" and is the only path to
 * `steamRemoveAllCopies`.
 *
 * WR-05: Remove all copies runs through `useRowAction`, so a rejection, an
 * `error` answer or a refused root shows a failure under the danger zone and
 * reaches the log instead of becoming an unhandled rejection. A partial sweep
 * counts as a failure: a copy is still on disk (D-18). Retry goes back through
 * "Remove all copies?" (D-13), never straight to the invoke.
 *
 * WR-05: Uninstall runs through a row on both routes. The delegated Steam
 * `window.api.uninstall` is awaited inside it, and UninstallModal runs its own
 * invoke through `runModalUninstall`. Retry is `startUninstall`, which asks
 * the route again.
 */
export function useUninstallActions(gameInfo: GameInfo) {
  const { t } = useTranslation('gamepage')
  const { t: tGamelib } = useTranslation('gamelib')
  const refresh = useLibraryState((s) => s.refresh)
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const { app_name: appName, runner } = gameInfo
  const isSteam = !hasCapability(runner, 'winePrefixToolsAvailable')

  const [showUninstallModal, setShowUninstallModal] = useState(false)
  const allCopiesRow = useRowAction('steamRemoveAllCopies', appName)
  const uninstallRow = useRowAction('uninstall', appName)

  // The route query can take seconds (it looks for the Steam client), and the row
  // is not busy before its answer: a second click must not start a second uninstall.
  const starting = useRef(false)

  async function startUninstall() {
    if (starting.current) return
    starting.current = true
    try {
      await askAndUninstall()
    } finally {
      starting.current = false
    }
  }

  async function askAndUninstall() {
    // D-05 (no GameLib confirm) applies only to the delegated steam://uninstall
    // route, where Steam shows its own dialog. GameLib itself deletes the rest,
    // so it must confirm them first (66.3 UAT test 5, quick 261112-90h). This
    // call carries no confirmation: the user gave none.
    if (isSteam && !(await uninstallNeedsConfirm(appName, runner))) {
      await uninstallRow.run(() =>
        window.api.uninstall(appName, runner, false, false)
      )
    } else {
      setShowUninstallModal(true)
    }
  }

  // The confirm-modal route runs its uninstall invoke through the same row, so
  // its rejection shows under the danger zone too (WR-05).
  function runModalUninstall(uninstall: () => Promise<void>) {
    return uninstallRow.run(uninstall)
  }

  // quick-260821-le0 (Task 3): sweeps EVERY recorded install root for this
  // Steam title in one confirmed action.
  async function onRemoveAllCopiesYesClick() {
    await allCopiesRow.run(
      async () => {
        const result = await window.api.steamRemoveAllCopies(appName)
        await refresh(runner)
        return result
      },
      (result) => Boolean(result.error) || result.refused > 0
    )
  }

  function startRemoveAllCopies() {
    showDialogModal({
      showDialog: true,
      title: tGamelib(
        'gamelib:steam.uninstall.removeAllCopiesConfirmTitle',
        'Remove all copies?'
      ),
      message: tGamelib(
        'gamelib:steam.uninstall.removeAllCopiesConfirmMessage',
        'This removes every installed copy of this game across all install locations. This cannot be undone.'
      ),
      buttons: [
        { text: t('box.yes'), onClick: onRemoveAllCopiesYesClick },
        { text: t('box.no') }
      ]
    })
  }

  return {
    startUninstall,
    startRemoveAllCopies,
    uninstallFailed: uninstallRow.phase === 'failed',
    uninstallBusy: uninstallRow.phase === 'busy',
    // Retry asks the route again, so the modal still opens unless Steam's own
    // dialog confirms (D-13).
    retryUninstall: startUninstall,
    runModalUninstall,
    removeAllCopiesFailed: allCopiesRow.phase === 'failed',
    removingAllCopies: allCopiesRow.phase === 'busy',
    // Retry re-asks "Remove all copies?" (D-13).
    retryRemoveAllCopies: startRemoveAllCopies,
    showUninstallModal,
    closeUninstallModal: () => setShowUninstallModal(false)
  }
}
