import {
  readSteamDeleteRoute,
  type BridgeBottle
} from 'frontend/screens/Game/GamePage/actions/steamUninstallConfirm'
import { deletesBottleByDefault } from 'frontend/screens/Game/GamePage/actions/bridgeBottle'
import './index.scss'
import React, { useEffect, useState } from 'react'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader
} from 'frontend/components/UI/Dialog'
import { useTranslation } from 'react-i18next'
import { Runner } from 'common/types'
import ToggleSwitch from '../ToggleSwitch'
import BridgeBottleChoice from '../BridgeBottleChoice'
import type { BridgeBottleContents } from 'common/types/steam'
import { useNavigate, useLocation } from 'react-router-dom'
import useLibraryState, {
  selectInstallingEpicGame
} from 'frontend/state/libraryState'
import { hasCapability, isStore } from 'common/storeCapabilities'

interface UninstallModalProps {
  appName: string
  runner: Runner
  onClose: () => void
  isDlc: boolean
  /**
   * How the caller runs the uninstall invoke. The game page's danger zone
   * passes its row runner so a rejection shows in the row (WR-05). Without it
   * the modal catches and logs the rejection itself.
   */
  runUninstall?: (uninstall: () => Promise<void>) => Promise<void>
}

const UninstallModal: React.FC<UninstallModalProps> = function ({
  appName,
  runner,
  onClose,
  isDlc,
  runUninstall
}) {
  const [isNative, setIsNative] = useState(true)
  const [winePrefix, setWinePrefix] = useState('')
  // 87-67 (F5 UI): the game's own CrossOver bottle, set only when the stored `wineCrossoverBottle`
  // equals the name the engine layer computes for this game (the same two-fact rule as the Rust op,
  // 87-66). It labels the toggle; the backend recomputes the target, so no name is ever sent (T-87-123).
  const [bottleName, setBottleName] = useState('')
  const [deletePrefixChecked, setDeletePrefixChecked] = useState(false)
  const [deleteSettingsChecked, setDeleteSettingsChecked] = useState(true)
  const [disableDeleteWine, setDisableDeleteWine] = useState(false)
  const { t } = useTranslation('gamepage')
  const [showUninstallModal, setShowUninstallModal] = useState(false)
  const navigate = useNavigate()
  const location = useLocation()
  const installingEpicGame = useLibraryState(selectInstallingEpicGame)
  const libraryStatus = useLibraryState((s) => s.libraryStatus)
  const [gameTitle, setGameTitle] = useState('')
  // quick 261106-s3n: GameLib deletes this Steam game itself (setting ON)
  const [gamelibDelete, setGamelibDelete] = useState(false)
  // quick 261231-g7a: Steam uninstalls this game, and asks in its own window after this box
  const [steamAsksNext, setSteamAsksNext] = useState(false)
  // quick 261231-cdj: set for a bridge install, whose whole bottle the uninstall deletes unless the user keeps it
  const [bridgeBottle, setBridgeBottle] = useState<BridgeBottle | null>(null)
  const [removeBridgeBottle, setRemoveBridgeBottle] = useState(false)
  const [installSize, setInstallSize] = useState('')
  // For a Steam game the box says who deletes the files only once the route has
  // answered, so Yes waits for that.
  const [factsRead, setFactsRead] = useState(
    !hasCapability(runner, 'installHandOffToClient')
  )

  const isGameRunning = libraryStatus.find(
    (st) =>
      st.appName === appName && st.runner === runner && st.status === 'playing'
  )

  const checkIfIsNative = async () => {
    // This assumes native games are installed should be changed in the future
    // if we add option to install windows games even if native is available

    setShowUninstallModal(true)

    // Asked before anything about the game is read, so that a box that cannot read the game still says what
    // the bridge bottle holds.
    const route =
      !isDlc && hasCapability(runner, 'installHandOffToClient')
        ? await readSteamDeleteRoute(appName)
        : null
    setSteamAsksNext(route?.delegated === true && !route.gamelibDelete)
    const bottle = route?.bridgeBottle ?? null
    setBridgeBottle(bottle)
    setRemoveBridgeBottle(
      bottle !== null && deletesBottleByDefault(bottle.contents)
    )

    const gameInfo = await window.api.getGameInfo(appName, runner)

    const isNative = await window.api.isNative({
      runner,
      appName
    })
    setIsNative(isNative)

    if (isDlc) {
      return
    }

    if (!gameInfo) {
      return
    }

    setGameTitle(gameInfo.overrides?.title || gameInfo.title)

    const { install } = gameInfo
    if (route) {
      // Backend-authoritative: true only for a native-root install with the
      // "Delete Steam games directly in GameLib" setting ON.
      setGamelibDelete(route.gamelibDelete)
      setInstallSize(install?.install_size ?? '')
    }
    if (install.platform?.toLowerCase() !== 'windows') {
      return
    }

    const gameSettings = await window.api.getGameSettings(appName, runner)
    if (!gameSettings) {
      return
    }

    const defaultSettings = await window.api.requestGameSettings('default')

    // Steam titles never show the toggle (quick 261112-90h), so they never ask for a name.
    let perGameBottle = ''
    if (!hasCapability(runner, 'installHandOffToClient')) {
      try {
        const name = await window.api.getPerGameBottleName({ runner, appName })
        if (name && gameSettings.wineCrossoverBottle === name) {
          perGameBottle = name
        }
      } catch (error) {
        // Fall back to the prefix branch: an unanswered name query never offers a bottle removal.
        window.api.logError(
          `getPerGameBottleName failed for ${appName}: ${
            error instanceof Error
              ? (error.stack ?? error.message)
              : String(error)
          }`
        )
      }
    }

    setWinePrefix(gameSettings.winePrefix)
    setBottleName(perGameBottle)
    // A bottle-backed game keeps the default prefix on purpose; its bottle is what the toggle removes.
    setDisableDeleteWine(
      perGameBottle === '' &&
        gameSettings.winePrefix === defaultSettings.winePrefix
    )
  }

  useEffect(() => {
    void checkIfIsNative().finally(() => setFactsRead(true))
  }, [])

  const storage: Storage = window.localStorage
  const uninstallGame = async () => {
    onClose()

    // What this box showed about the bridge bottle, and whether it stays. A bottle that holds more by now is not
    // deleted.
    const shown: [
      bridgeBottle?: { contents: BridgeBottleContents; keep: boolean }
    ] = bridgeBottle
      ? [{ contents: bridgeBottle.contents, keep: !removeBridgeBottle }]
      : []

    const uninstall = async () => {
      await window.api.uninstall(
        appName,
        runner,
        deletePrefixChecked,
        deleteSettingsChecked && !isDlc,
        // What lets GameLib delete a Steam game: the user accepted a box that did not say that Steam will.
        !steamAsksNext,
        ...shown
      )
      if (isStore(runner, 'sideload') && location.pathname.match(/gamepage/)) {
        navigate('/#library')
      }
      storage.removeItem(appName)
    }

    if (runUninstall) {
      await runUninstall(uninstall)
      return
    }
    // WR-05: without a caller-supplied runner the rejection would be an
    // unhandled one that never reaches gamelib.log.
    try {
      await uninstall()
    } catch (error) {
      window.api.logError(
        `uninstall failed for ${appName}: ${
          error instanceof Error
            ? (error.stack ?? error.message)
            : String(error)
        }`
      )
    }
  }

  // quick 261112-90h: never offer "Remove prefix" for Steam. A bottle-eligible
  // Steam title's winePrefix is the shared CrossOver Steam bottle, and the
  // bridge/bottle routes remove their own per-game bottles.
  const isSteamHandOff = hasCapability(runner, 'installHandOffToClient')
  const showWineCheckbox = !isNative && !isDlc && !isSteamHandOff

  // disallow uninstalling epic games if an epic game is being installed
  if (installingEpicGame && isStore(runner, 'legendary')) {
    return (
      <>
        {showUninstallModal && (
          <Dialog onClose={onClose} showCloseButton className="uninstall-modal">
            <DialogHeader onClose={onClose}>
              {t('gamepage:box.uninstall.title')}
            </DialogHeader>
            <DialogContent>
              {t(
                'gamepage:box.uninstall.cannotUninstallEpic',
                'Epic games cannot be uninstalled while another Epic game is being installed.'
              )}
            </DialogContent>
            <DialogFooter>
              <button onClick={onClose} className={`button outline`}>
                {t('box.close', 'Close')}
              </button>
            </DialogFooter>
          </Dialog>
        )}
      </>
    )
  }

  if (isGameRunning) {
    return (
      <>
        {showUninstallModal && (
          <Dialog onClose={onClose} showCloseButton className="uninstall-modal">
            <DialogHeader onClose={onClose}>
              {t('gamepage:box.uninstall.title')}
            </DialogHeader>
            <DialogContent>
              {t('gamepage:box.uninstall.gameIsRunning', {
                defaultValue:
                  '{{title}} is running. Close the game to uninstall it.',
                title: gameTitle
              })}
            </DialogContent>
            <DialogFooter>
              <button onClick={onClose} className={`button outline`}>
                {t('box.close', 'Close')}
              </button>
            </DialogFooter>
          </Dialog>
        )}
      </>
    )
  }

  // normal dialog to uninstall a game
  return (
    <>
      {showUninstallModal && (
        <Dialog onClose={onClose} showCloseButton className="uninstall-modal">
          <DialogHeader onClose={onClose}>
            {t('gamepage:box.uninstall.title')}
          </DialogHeader>
          <DialogContent>
            <div className="uninstallModalMessage">
              {isDlc
                ? t('gamepage:box.uninstall.dlc', {
                    defaultValue: 'Do you want to uninstall "{{title}}" (DLC)?',
                    title: gameTitle
                  })
                : gamelibDelete
                  ? installSize
                    ? t('gamelib:steam.uninstall.directConfirm', {
                        defaultValue:
                          'Uninstall "{{title}}"? This deletes its files from your Steam library and frees {{size}}.',
                        title: gameTitle,
                        size: installSize
                      })
                    : t('gamelib:steam.uninstall.directConfirmNoSize', {
                        defaultValue:
                          'Uninstall "{{title}}"? This deletes its files from your Steam library.',
                        title: gameTitle
                      })
                  : t('gamepage:box.uninstall.message', {
                      defaultValue: 'Do you want to uninstall "{{title}}"?',
                      title: gameTitle
                    })}
            </div>
            {gamelibDelete && !isDlc && (
              <div className="uninstallModalMessage">
                {t(
                  'gamelib:steam.uninstall.cloudSavesKept',
                  'Steam Cloud saves are not touched.'
                )}
              </div>
            )}
            {steamAsksNext && (
              <div className="uninstallModalMessage">
                {t(
                  'gamelib:steam.uninstall.steamAsksNext',
                  'Steam asks you to confirm next. If you cancel there, nothing is erased.'
                )}
              </div>
            )}
            {bridgeBottle && !isDlc && (
              <BridgeBottleChoice
                name={bridgeBottle.name}
                contents={bridgeBottle.contents}
                value={removeBridgeBottle}
                onChange={setRemoveBridgeBottle}
              />
            )}
            {showWineCheckbox && (
              <ToggleSwitch
                htmlId="uninstallCheckbox"
                value={deletePrefixChecked}
                title={
                  bottleName
                    ? t('gamelib:uninstall.removeBottle', {
                        defaultValue: "Remove this game's bottle: {{bottle}}",
                        bottle: bottleName
                      })
                    : t('gamepage:box.uninstall.checkbox', {
                        defaultValue:
                          "Remove prefix: {{prefix}}{{newLine}}Note: This can't be undone and will also remove not backed up save files.",
                        prefix: winePrefix,
                        newLine: '\n'
                      })
                }
                disabled={disableDeleteWine}
                handleChange={() => {
                  setDeletePrefixChecked(!deletePrefixChecked)
                }}
              />
            )}
            {showWineCheckbox && bottleName && deletePrefixChecked && (
              <p className="uninstallModal__riskWarning">
                {t(
                  'gamelib:uninstall.removeBottleWarning',
                  "This can't be undone. Saves kept inside the bottle are deleted."
                )}
              </p>
            )}
            {showWineCheckbox && disableDeleteWine && (
              <p className="default-wine-warning">
                {t(
                  'gamepage:box.uninstall.prefix_warning',
                  'The Wine prefix for this game is the default prefix. If you really want to delete it, you have to do it manually.'
                )}
              </p>
            )}
            {!isDlc && (
              <ToggleSwitch
                htmlId="uninstallsettingCheckbox"
                value={deleteSettingsChecked}
                title={t('gamepage:box.uninstall.settingcheckbox', {
                  defaultValue:
                    "Erase settings and remove log{{newLine}}Note: This can't be undone. Any modified settings will be forgotten and log will be deleted.",
                  newLine: '\n'
                })}
                handleChange={() => {
                  setDeleteSettingsChecked(!deleteSettingsChecked)
                }}
              />
            )}
          </DialogContent>
          <DialogFooter>
            <button
              onClick={uninstallGame}
              disabled={!factsRead}
              className={`button is-secondary outline`}
            >
              {t('box.yes')}
            </button>
            <button onClick={onClose} className={`button is-secondary outline`}>
              {t('box.no')}
            </button>
          </DialogFooter>
        </Dialog>
      )}
    </>
  )
}

export default UninstallModal
