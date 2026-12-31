import { createElement, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { GameInfo } from 'common/types'
import type { SteamInstallCopy } from 'common/types/steam'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import { useRowAction } from './rowAction'
import { deletesBottleByDefault } from './bridgeBottle'
import { removeAllFailed } from './steamInstalls'
import SteamInstallsConfirm from '../components/InstallTab/SteamInstallsConfirm'
import type { SteamInstalls } from './useSteamInstalls'

/**
 * Phase 100 (D-01, D-11, D-13): the danger zone's Uninstall and Remove all
 * Steam installs handlers, moved here from the ⋮ menu, which Phase 100 removed.
 *
 * Both keep their confirmations (D-13, T-100-17, T-100-18). Uninstall always
 * opens UninstallModal, also where Steam's own dialog asks after it: the box is
 * where the user chooses whether the settings go (quick 261231-g7a).
 * Remove all Steam installs asks the list again, then asks "Remove all Steam
 * installs?" with that list in the box, and is the only path to
 * `steamRemoveAllCopies` (quick 261230-l5r). The box never shows an old list,
 * and Yes sends exactly the list it showed.
 *
 * WR-05: the sweep runs through `useRowAction`, so a rejection, an `error`
 * answer or a refused root shows a failure under the danger zone and reaches the
 * log instead of becoming an unhandled rejection. A partial sweep counts as a
 * failure: an install is still on disk (D-18). `removeAllFailed` is the test;
 * a refusal the shell said in a notice shows no second line. Retry goes back
 * through the box
 * (D-13), never straight to the invoke, and opens it for even one remaining
 * install.
 *
 * WR-05: UninstallModal runs its uninstall invoke through `runModalUninstall`,
 * so a rejection shows under the danger zone. Retry opens the box again.
 */
export function useUninstallActions(
  gameInfo: GameInfo,
  steamInstalls: SteamInstalls
) {
  const { t } = useTranslation('gamepage')
  const { t: tGamelib } = useTranslation('gamelib')
  const refresh = useLibraryState((s) => s.refresh)
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const { app_name: appName, runner } = gameInfo

  const [showUninstallModal, setShowUninstallModal] = useState(false)
  const allCopiesRow = useRowAction('steamRemoveAllCopies', appName)
  const uninstallRow = useRowAction('uninstall', appName)

  const startUninstall = () => setShowUninstallModal(true)

  function runModalUninstall(uninstall: () => Promise<void>) {
    return uninstallRow.run(uninstall)
  }

  // quick-260821-le0 (Task 3): sweeps every Steam install of this title in one
  // confirmed action. `installs` is the list the box showed, never a later one.
  async function onRemoveAllCopiesYesClick(
    installs: SteamInstallCopy[],
    keepBottle: boolean
  ) {
    await allCopiesRow.run(async () => {
      const result = await window.api.steamRemoveAllCopies(
        appName,
        installs,
        keepBottle
      )
      await refresh(runner)
      await steamInstalls.refresh()
      return result
    }, removeAllFailed)
  }

  function confirmRemoveAll(installs: SteamInstallCopy[]) {
    // What the box preselects for the bridge bottle; it reports what it shows from then on (quick 261231-cdj).
    const contents = installs.find(
      (install) => install.bottleContents !== null
    )?.bottleContents
    let removeBottle = !!contents && deletesBottleByDefault(contents)
    showDialogModal({
      showDialog: true,
      title: tGamelib(
        'gamelib:steam.uninstall.removeAllInstallsTitle',
        'Remove all Steam installs?'
      ),
      message: createElement(SteamInstallsConfirm, {
        installs,
        onRemoveBottleChange: (value: boolean) => {
          removeBottle = value
        }
      }),
      buttons: [
        {
          text: t('box.yes'),
          onClick: async () =>
            onRemoveAllCopiesYesClick(installs, !removeBottle)
        },
        { text: t('box.no') }
      ]
    })
  }

  // The list is asked before the box opens: a second click must not open two.
  const asking = useRef(false)

  async function askAndRemoveAll(retry: boolean) {
    if (asking.current) return
    asking.current = true
    try {
      const installs = await steamInstalls.refresh()
      // The button needs two installs. Retry after a failure takes one: a
      // partial sweep can leave just that.
      if (installs.length >= (retry ? 1 : 2)) confirmRemoveAll(installs)
      else if (retry && installs.length === 0) allCopiesRow.dismiss()
    } finally {
      asking.current = false
    }
  }

  return {
    startUninstall,
    startRemoveAllCopies: () => askAndRemoveAll(false),
    uninstallFailed: uninstallRow.phase === 'failed',
    uninstallBusy: uninstallRow.phase === 'busy',
    // Retry goes back through the box (D-13).
    retryUninstall: startUninstall,
    runModalUninstall,
    removeAllCopiesFailed: allCopiesRow.phase === 'failed',
    removingAllCopies: allCopiesRow.phase === 'busy',
    // Retry asks the list again and reopens the box (D-13).
    retryRemoveAllCopies: () => askAndRemoveAll(true),
    showUninstallModal,
    closeUninstallModal: () => setShowUninstallModal(false)
  }
}
