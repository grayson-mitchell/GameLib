import { isStore } from 'common/storeCapabilities'
import { asStoreGame } from 'common/gameInfoNarrowing'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import {
  GameInfo,
  InstallPlatform,
  Runner,
  WineInstallation
} from 'common/types'
import Anticheat from 'frontend/components/UI/Anticheat'
import {
  DialogFooter,
  DialogHeader,
  DialogContent
} from 'frontend/components/UI/Dialog'
import { install, writeConfig } from 'frontend/helpers'
import { hasAnticheatInfo } from 'frontend/hooks/hasAnticheatInfo'
import useUiState from 'frontend/state/uiState'
import useLibraryState from 'frontend/state/libraryState'
import {
  crossoverRiskDialogOptions,
  resolveCrossoverInstallRisk
} from '../crossoverInstallRisk'
import { settingsSaveFailedDialog } from '../settingsSaveFailed'
import { InstallProgress } from 'frontend/types'
import React, { useCallback } from 'react'
import { useTranslation } from 'react-i18next'
import AllowedIcon from 'frontend/assets/rounded_checkmark_icon.svg?react'
import { AvailablePlatforms } from '..'
import {
  engineInstallConfig,
  installsViaCrossoverForEngine
} from '../WineSelector/engineInstallChoice'
import './index.css'
import { isRunsForMeOn, runsForMeKey } from 'common/runsForMe'

interface Props {
  backdropClick: () => void
  appName: string
  runner: Runner
  platformToInstall: InstallPlatform
  availablePlatforms: AvailablePlatforms
  winePrefix: string
  crossoverBottle: string
  wineVersion: WineInstallation | undefined
  /** Phase 61 D-17: engine id chosen on macOS; replaces the Wine picker. */
  engineOverride?: string
  children: React.ReactNode
  gameInfo: GameInfo
}

export default function ThirdPartyDialog({
  appName,
  runner,
  backdropClick,
  gameInfo,
  availablePlatforms,
  wineVersion,
  children,
  crossoverBottle,
  winePrefix,
  platformToInstall,
  engineOverride
}: Props) {
  const { t } = useTranslation('gamepage')
  const { t: tGamelib } = useTranslation('gamelib')
  const { platform, showDialogModal } = useUiState.keys(
    'platform',
    'showDialogModal'
  )
  const { crossoverRatings, runsForMe } = useLibraryState.keys(
    'crossoverRatings',
    'runsForMe'
  )
  const isWin = platform === 'win32'
  const progress = {} as InstallProgress

  const anticheatInfo = hasAnticheatInfo(gameInfo)

  const proceedInstall = useCallback(async () => {
    // Save only what this dialog chose: every other setting keeps following
    // the global value (D-981-01).
    if (!isWin) {
      try {
        if (engineOverride) {
          await writeConfig({
            appName,
            config: await engineInstallConfig({
              runner,
              appName,
              engineOverride,
              getBottleName: (a) => window.api.getPerGameBottleName(a)
            })
          })
        } else if (wineVersion) {
          await writeConfig({
            appName,
            config: {
              winePrefix,
              wineVersion,
              wineCrossoverBottle: crossoverBottle
            }
          })
        }
      } catch (error) {
        window.api.logError(`Install settings save failed: ${String(error)}`)
        showDialogModal(settingsSaveFailedDialog(gameInfo.title, tGamelib))
        return
      }
    }

    backdropClick()

    return install({
      gameInfo,
      previousProgress: progress,
      progress,
      installPath: 'thirdParty',
      isInstalling: false,
      t,
      platformToInstall,
      showDialogModal: () => backdropClick()
    })
  }, [
    appName,
    runner,
    t,
    winePrefix,
    wineVersion,
    crossoverBottle,
    platformToInstall,
    engineOverride,
    gameInfo,
    showDialogModal,
    tGamelib
  ])

  // Quick 261024-ho4: confirm before a CrossOver install rated below 4 of 5.
  const handleInstall = useCallback(async () => {
    const risk = resolveCrossoverInstallRisk({
      platform,
      installsViaCrossover:
        platformToInstall === 'Windows' &&
        (engineOverride
          ? installsViaCrossoverForEngine(engineOverride)
          : wineVersion?.type === 'crossover'),
      rating: crossoverRatings[appName],
      runsForMe: isRunsForMeOn(runsForMe[runsForMeKey(appName, runner)])
    })
    if (risk.kind === 'confirm') {
      showDialogModal({
        showDialog: true,
        ...crossoverRiskDialogOptions(
          risk,
          gameInfo.title,
          tGamelib,
          () => void proceedInstall()
        )
      })
      return
    }
    await proceedInstall()
  }, [
    platform,
    platformToInstall,
    wineVersion,
    engineOverride,
    crossoverRatings,
    runsForMe,
    runner,
    appName,
    showDialogModal,
    gameInfo,
    tGamelib,
    proceedInstall
  ])

  return (
    <>
      <DialogHeader onClose={backdropClick}>
        {gameInfo.overrides?.title || gameInfo.title}
        {availablePlatforms.map((p) => (
          <FontAwesomeIcon
            className="InstallModal__platformIcon"
            icon={p.icon}
            key={p.value}
          />
        ))}
      </DialogHeader>
      <DialogContent>
        {children}
        {/* Quick 260824-u8b: the platform selector is `children`, passed in by
            InstallModal, and it renders FIRST by contract -- it CHANGES the fields
            below it. `hasWine` (Windows on a non-Windows host) gates the entire Wine
            row, and ImportDialog's `pickFile` decides whether the path picker opens in
            file or directory mode -- a macOS .app bundle is INVISIBLE in directory
            mode, which is what made an import fixture unreachable during the 34.6 live
            gate. A choice that reshapes the form must sit above the form. Gated by
            `InstallModal/__tests__/defaultPlatform.test.ts`. */}
        <div className="thirdPartyNotice">
          <div className="noticeIcon">
            <AllowedIcon />
          </div>
          <div className="noticeInfo">
            <h4>
              {t(
                'third-party-managed.header',
                'This game is managed by a third-party application'
              )}
            </h4>
            <p>
              {t(
                'third-party-managed.notice1',
                'This game is managed by a third-party application: "{{application_name}}"',
                {
                  application_name: asStoreGame(gameInfo, 'legendary')
                    ?.isEAManaged
                    ? 'EA app'
                    : gameInfo.thirdPartyManagedApp
                }
              )}
            </p>
            <p>
              {t(
                'third-party-managed.notice2',
                'After clicking Install, GameLib will run the application in order to complete the installation process'
              )}
            </p>
          </div>
        </div>
        <Anticheat anticheatInfo={anticheatInfo} />
      </DialogContent>
      <DialogFooter>
        <button
          className={`button is-secondary`}
          onClick={handleInstall}
          disabled={!isStore(runner, 'legendary')}
        >
          {t('button.install')}
        </button>
      </DialogFooter>
    </>
  )
}
