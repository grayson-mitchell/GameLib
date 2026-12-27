import './index.scss'
import { isStore } from 'common/storeCapabilities'
import {
  Dialog,
  DialogContent,
  DialogHeader
} from 'frontend/components/UI/Dialog'
import { UpdateComponent } from 'frontend/components/UI'
import { GameInfo } from 'common/types'
import { LegendaryInstallInfo } from 'common/types/legendary'
import { GogInstallInfo } from 'common/types/gog'
import { NileInstallInfo } from 'common/types/nile'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { RowFailure } from '../GamePage/components/InstallTab/SwitchRow'
import LegendaryModifyInstallModal from './Legendary'
import GOGModifyInstallModal from './GOG'

interface ModifyInstallProps {
  gameInfo: GameInfo
  gameInstallInfo:
    | LegendaryInstallInfo
    | GogInstallInfo
    | NileInstallInfo
    | null
  /** The page's read of the install details failed. */
  installInfoFailed?: boolean
  onRetryInstallInfo?: () => void
  onClose: () => void
}

export default function ModifyInstallModal({
  gameInfo,
  gameInstallInfo,
  installInfoFailed,
  onRetryInstallInfo,
  onClose
}: ModifyInstallProps) {
  const { t } = useTranslation()
  // The GOG form reads the details itself. Clearing this mounts it again.
  const [formReadFailed, setFormReadFailed] = useState(false)

  const failure = (onRetry: () => void) => (
    <RowFailure
      message={t(
        'gamelib:gamepage.installTab.failure.installInfo',
        "Couldn't load the install details. Details are in the log."
      )}
      retryLabel={t('gamelib:gamepage.installTab.retry', 'Retry')}
      onRetry={onRetry}
    />
  )

  return (
    <Dialog
      showCloseButton
      onClose={() => onClose()}
      className={'ModifyInstall__dialog'}
    >
      <DialogHeader onClose={() => onClose()}>
        <div>{t('game.modify', 'Modify Installation')}</div>
      </DialogHeader>
      <DialogContent>
        {formReadFailed ? (
          failure(() => setFormReadFailed(false))
        ) : gameInstallInfo ? (
          <>
            {isStore(gameInfo, 'gog') && (
              <GOGModifyInstallModal
                gameInfo={gameInfo}
                onClose={onClose}
                onLoadFailed={() => setFormReadFailed(true)}
              />
            )}
            {isStore(gameInfo, 'legendary') && (
              <LegendaryModifyInstallModal
                dlcs={(gameInstallInfo as LegendaryInstallInfo)?.game.owned_dlc}
                gameInfo={gameInfo}
                onClose={onClose}
              />
            )}
          </>
        ) : installInfoFailed ? (
          failure(() => onRetryInstallInfo?.())
        ) : (
          <UpdateComponent />
        )}
      </DialogContent>
    </Dialog>
  )
}
