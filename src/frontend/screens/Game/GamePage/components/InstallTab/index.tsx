import { useContext } from 'react'
import type { GameInfo } from 'common/types'
import { hasCapability } from 'common/storeCapabilities'
import GameContext from '../../../GameContext'
import { installActionGates } from '../../actions/installActionGates'
import { useInstallLocationActions } from '../../actions/useInstallLocationActions'
import { useSteamInstalls } from '../../actions/useSteamInstalls'
// Imported by file path, not through the components barrel, to avoid an import
// cycle (the barrel is imported by GamePage, which imports this).
import PlatformSupport from '../PlatformSupport'
import CloudSavesSync from '../CloudSavesSync'
import HumbleOriginInfo from '../HumbleOriginInfo'
import NativePortInfo from '../NativePortInfo'
import DangerZone from './DangerZone'
import EngineRow from './EngineRow'
import IntegrationRows from './IntegrationRows'
import NotInstalledFacts from './NotInstalledFacts'
import OptInDlcRows from './OptInDlcRows'
import LocationRow from './LocationRow'
import InterruptedMoves from './InterruptedMoves'
import { OnlineRequiredRow, ThirdPartyRow } from './StaticFactRows'
import SizeRow from './SizeRow'
import VersionRow from './VersionRow'
import './index.css'

interface Props {
  gameInfo: GameInfo
  platform: string
  handleUpdate: () => void
  hasUpdate: boolean
}

/**
 * Phase 100: the right panel's Install tab. It holds only the new rows; the
 * Apple compatibility block moved to the Ratings tab (D-04).
 */
const InstallTab = ({ gameInfo, platform, handleUpdate, hasUpdate }: Props) => {
  const { is, gameSettings, gameExtraInfo, runner } = useContext(GameContext)
  const locationActions = useInstallLocationActions(gameInfo)
  // quick 261230-l5r: only a Mac has bottles, so only there can a title have more than one Steam install.
  const steamInstalls = useSteamInstalls(gameInfo, {
    enabled:
      is.mac &&
      !hasCapability(runner, 'winePrefixToolsAvailable') &&
      gameInfo.is_installed,
    busy: Boolean(
      is.installing ||
      is.updating ||
      is.moving ||
      is.reparing ||
      is.uninstalling
    )
  })

  const gates = installActionGates({
    is,
    runner,
    isInstalled: gameInfo.is_installed,
    isThirdPartyManaged: !!gameInfo.thirdPartyManagedApp,
    hasWinePrefix:
      !is.win &&
      !is.native &&
      gameSettings?.wineVersion.type !== 'crossover' &&
      !!gameSettings?.winePrefix,
    hasChangelog: !!gameExtraInfo?.changelog?.length,
    cloudSavesAvailable:
      gameInfo.is_installed &&
      hasCapability(runner, 'supportsCloudSaves') &&
      !!gameInfo.cloud_save_enabled &&
      !is.linuxNative,
    settingFolder: locationActions.settingFolder,
    steamInstallCount: steamInstalls.installs.length
  })

  return (
    <>
      <div className="installFacts">
        {gameInfo.is_installed ? (
          <>
            <LocationRow
              gameInfo={gameInfo}
              gates={gates}
              actions={locationActions}
            />
            <InterruptedMoves gameInfo={gameInfo} gates={gates} />
            <SizeRow gameInfo={gameInfo} gates={gates} />
            <VersionRow
              gameInfo={gameInfo}
              gates={gates}
              handleUpdate={handleUpdate}
              hasUpdate={hasUpdate}
            />
            <EngineRow gameInfo={gameInfo} gates={gates} />
            <CloudSavesSync gameInfo={gameInfo} gates={gates} />
            <PlatformSupport gameInfo={gameInfo} />
            <OnlineRequiredRow gameInfo={gameInfo} />
            <ThirdPartyRow gameInfo={gameInfo} />
          </>
        ) : (
          <NotInstalledFacts gameInfo={gameInfo} gates={gates} />
        )}
      </div>
      <div className="installNotes">
        <HumbleOriginInfo gameInfo={gameInfo} />
        <NativePortInfo gameInfo={gameInfo} platform={platform} />
      </div>
      <OptInDlcRows gameInfo={gameInfo} gates={gates} />
      <IntegrationRows gameInfo={gameInfo} platform={platform} />
      {gameInfo.is_installed && (
        <DangerZone
          gameInfo={gameInfo}
          gates={gates}
          steamInstalls={steamInstalls}
        />
      )}
    </>
  )
}

export default InstallTab
