import '../index.scss'
import type { GameInfo, InstallInfoFailure } from 'common/types'
import type { BuildItem, GogGameInfo } from 'common/types/gog'
import { isStore } from 'common/storeCapabilities'
import { useEffect, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import useLibraryState from 'frontend/state/libraryState'
import { UpdateComponent } from 'frontend/components/UI'
import {
  Dialog,
  DialogContent,
  DialogHeader
} from 'frontend/components/UI/Dialog'
import BranchSelector from 'frontend/screens/Library/components/InstallModal/DownloadDialog/BranchSelector'
import BuildSelector from 'frontend/screens/Library/components/InstallModal/DownloadDialog/BuildSelector'
import { installInfoFailureText } from '../../GamePage/components/InstallTab/installInfoFailureText'
import { RowFailure } from '../../GamePage/components/InstallTab/SwitchRow'
import { useGogInstallInfo } from './useGogInstallInfo'
import { buildsOfBranch } from './versionChoice'

const lists = (builds: BuildItem[], id: string | undefined) =>
  builds.some((build) => build.build_id === id)

interface VersionFormProps {
  gameInfo: GogGameInfo
  onClose: () => void
  onLoadFailed: (cause?: InstallInfoFailure['failure']) => void
}

/**
 * The beta channel, the version and Apply. A chosen version is a pinned one;
 * none chosen means the newest of the channel.
 */
function VersionForm({ gameInfo, onClose, onLoadFailed }: VersionFormProps) {
  const { t } = useTranslation('gamelib')
  const { t: tr } = useTranslation()
  const installedBuild = gameInfo.install.buildId

  const [branch, setBranch] = useState<string | undefined>(
    gameInfo.install.branch
  )
  const [savedBranchPassword, setSavedBranchPassword] = useState<string>('')
  // The switch and the version are apart: a Linux build is pinned with no build id.
  const [keep, setKeep] = useState(!!gameInfo.install.pinnedVersion)
  const [selectedBuild, setSelectedBuild] = useState<string | undefined>(
    keep ? installedBuild : undefined
  )

  const gameInstallInfo = useGogInstallInfo(
    gameInfo,
    branch,
    onLoadFailed,
    savedBranchPassword
  )

  // A Linux build has no choice: an update always takes GOG's current installer.
  const isLinux = gameInfo.install.platform === 'linux'
  const builds = useMemo(
    () =>
      isLinux
        ? []
        : buildsOfBranch(gameInstallInfo?.manifest.builds || [], branch),
    [gameInstallInfo, branch, isLinux]
  )
  const branches = (!isLinux && gameInstallInfo?.game.branches) || []

  const branchModified = (branch || null) !== (gameInfo.install.branch || null)
  // Nobody can keep a version of another channel that lists none: Apply takes
  // that channel's newest, so the switch reads off.
  const pin = keep && (!!builds.length || !branchModified)

  useEffect(() => {
    async function get() {
      const branchPassword = await window.api.getPrivateBranchPassword(
        gameInfo.app_name
      )
      setSavedBranchPassword(branchPassword)
    }
    void get()
  }, [gameInfo.app_name])

  // A chosen version the list no longer holds moves to the installed one, else
  // to the newest. No choice stays no choice.
  useEffect(() => {
    const newest = builds[0]
    if (!newest) return
    const fallback = lists(builds, installedBuild)
      ? installedBuild
      : newest.build_id
    setSelectedBuild((chosen) =>
      chosen && !lists(builds, chosen) ? fallback : chosen
    )
  }, [builds, installedBuild])

  // Turning the switch on keeps the installed version, when GOG lists it.
  const chooseBuild = (build?: string) => {
    if (!builds.length) {
      // Nothing to choose from: the installed version is kept, or not.
      if (branchModified) return
      setKeep(!pin)
      setSelectedBuild(pin ? undefined : installedBuild)
      return
    }
    const turnedOn = !pin && !!build
    setKeep(!!build)
    setSelectedBuild(
      turnedOn && lists(builds, installedBuild) ? installedBuild : build
    )
  }

  const handleConfirm = () => {
    // A version left over from another channel is not sent with this one.
    const build = (pin && selectedBuild) || undefined
    const target = pin ? build : builds[0]?.build_id

    if ((target && target !== installedBuild) || branchModified) {
      void window.api.updateGame({
        gameInfo,
        appName: gameInfo.app_name,
        runner: gameInfo.runner,
        // Empty leaves the beta channel. An update that names none stays on it.
        branch: branchModified ? (branch ?? '') : branch,
        build
      })
    }

    window.api.changeGameVersionPinnedStatus(
      gameInfo.app_name,
      gameInfo.runner,
      pin
    )
    // The next update check skips a pinned game. Its badge goes now.
    if (pin) {
      useLibraryState
        .getState()
        .dropGameUpdate(gameInfo.app_name, 'versionPinned')
    }

    onClose()
  }

  if (!gameInstallInfo) return <UpdateComponent />

  return (
    <>
      {!!branches.length && (
        <div className="ModifyInstall__branch">
          <BranchSelector
            appName={gameInfo.app_name}
            branches={branches}
            branch={branch}
            setBranch={setBranch}
            savedBranchPassword={savedBranchPassword}
            onPasswordChange={(newPasswd) => setSavedBranchPassword(newPasswd)}
          />
        </div>
      )}

      {!branches.length && !builds.length && (
        <p className="ModifyInstall__version">
          {t(
            'gamelib:gamepage.installTab.noVersions',
            'GOG lists no other version of this game.'
          )}
        </p>
      )}

      {/* A pinned game can be unpinned even when nothing is listed. */}
      {(!!builds.length || !!gameInfo.install.pinnedVersion) && (
        <div className="ModifyInstall__version">
          <BuildSelector
            gameBuilds={builds}
            selectedBuild={selectedBuild}
            keep={pin}
            setSelectedBuild={chooseBuild}
          />
        </div>
      )}

      <button className="button is-success" onClick={handleConfirm}>
        {tr('box.apply', 'Apply')}
      </button>
    </>
  )
}

interface Props {
  gameInfo: GameInfo
  onClose: () => void
}

/**
 * quick 261229-c3f: the version of an installed GOG game, opened from the
 * Version row. Nothing for another store.
 */
export default function GameVersionModal({ gameInfo, onClose }: Props) {
  const { t } = useTranslation()
  // The form reads the details itself. Clearing this mounts it again.
  const [formReadFailure, setFormReadFailure] = useState<{
    cause?: InstallInfoFailure['failure']
  }>()

  if (!isStore(gameInfo, 'gog')) return null

  return (
    <Dialog
      showCloseButton
      onClose={() => onClose()}
      className={'ModifyInstall__dialog'}
    >
      <DialogHeader onClose={() => onClose()}>
        <div>
          {t('gamepage:modifyInstall.versionCollapsable', 'Game Version')}
        </div>
      </DialogHeader>
      <DialogContent>
        {formReadFailure ? (
          <RowFailure
            message={installInfoFailureText(formReadFailure.cause, t)}
            retryLabel={t('gamelib:gamepage.installTab.retry', 'Retry')}
            onRetry={() => setFormReadFailure(undefined)}
          />
        ) : (
          <VersionForm
            gameInfo={gameInfo}
            onClose={onClose}
            onLoadFailed={(cause) => setFormReadFailure({ cause })}
          />
        )}
      </DialogContent>
    </Dialog>
  )
}
