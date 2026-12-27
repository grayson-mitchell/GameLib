import './index.css'

import { WineInstallResult, WineVersionInfo } from 'common/types'
import DownIcon from 'frontend/assets/down-icon.svg?react'
import StopIcon from 'frontend/assets/stop-icon.svg?react'
import React, { useMemo, useState } from 'react'
import classNames from 'classnames'
import {
  faRepeat,
  faFolderOpen,
  faTrash
} from '@fortawesome/free-solid-svg-icons'
import { SvgButton } from 'frontend/components/UI'
import { useTranslation } from 'react-i18next'

import { size } from 'frontend/helpers'
import { pushWineInstallFailure } from 'frontend/state/ActionOutcomeNotice'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import useWineManagerState from '../../state'
import { useShallow } from 'zustand/react/shallow'

const WineItem = ({
  version,
  date,
  downsize,
  disksize,
  download,
  checksum,
  isInstalled,
  hasUpdate,
  installDir,
  type,
  release_notes_link
}: WineVersionInfo) => {
  const { t } = useTranslation()
  const state = useWineManagerState(useShallow((state) => state[version]))
  // The last install pressed on this row failed.
  const [installFailed, setInstallFailed] = useState(false)

  const isDownloading = state?.status === 'downloading'
  const unZipping = state?.status === 'unzipping'
  const downloadPercentage =
    state && 'percentage' in state ? state.percentage : 0
  // Keep the progress bar full while unzipping so it doesn't reset to 0%.
  const barPercentage = unZipping ? 100 : downloadPercentage

  const progressStyle = useMemo(() => {
    if (isDownloading || unZipping) {
      return { '--progress': `${barPercentage}%` } as React.CSSProperties
    }
    return {}
  }, [isDownloading, unZipping, barPercentage])

  if (!version || !downsize) {
    return null
  }

  async function openInstallDir() {
    if (installDir) window.api.showItemInFolder(installDir)
  }

  async function install() {
    setInstallFailed(false)
    const failed = (step?: WineInstallResult['step']) => {
      pushWineInstallFailure(version, step)
      setInstallFailed(true)
    }
    // Progress and the OS notification arrive by push from the backend. How the
    // install ended is the answer; a failed one resolves too.
    return window.api
      .installWineVersion({
        version,
        date,
        downsize,
        disksize,
        download,
        checksum,
        isInstalled,
        hasUpdate,
        type,
        installDir,
        release_notes_link
      })
      .then((result) => {
        if (result.outcome === 'error') failed(result.step)
      })
      .catch((error) => {
        window.api.logError(`Installing ${version} failed: ${error}`)
        failed()
      })
  }

  async function remove() {
    // A removed version is not a failed install.
    setInstallFailed(false)
    window.api.removeWineVersion({
      version,
      date,
      downsize,
      disksize,
      download,
      checksum,
      isInstalled,
      hasUpdate,
      installDir,
      type,
      release_notes_link
    })
  }

  const renderStatus = () => {
    if (unZipping) {
      return t('wine.manager.unzipping', 'Unzipping')
    }
    if (isInstalled) {
      return size(disksize)
    }
    if (installFailed && !isDownloading) {
      return t('notify.install.error', 'Installation Failed')
    }
    return size(downsize)
  }

  const openReleaseNotes = () => {
    window.api.openWebviewPage(release_notes_link)
  }

  return (
    <div
      className={classNames('wineItem', {
        downloading: isDownloading || unZipping
      })}
      style={progressStyle}
    >
      <button
        className="version"
        title={t('wine.notes', 'Notes')}
        onClick={() => openReleaseNotes()}
      >
        {version}
      </button>
      <div className="release" title={date}>
        {date}
      </div>
      <div className="size">
        <span className="sizeValue">{renderStatus()}</span>
        {isDownloading && (
          <span className="percentageText">
            {' '}
            {downloadPercentage.toFixed(1)}%
          </span>
        )}
      </div>
      <div className="actions">
        {isDownloading || unZipping ? (
          <SvgButton
            onClick={() => window.api.abort(version)}
            title={t('generic.abort', 'Abort')}
          >
            <StopIcon />
          </SvgButton>
        ) : isInstalled ? (
          <>
            <SvgButton
              title={t('wine.manager.open_folder', 'Open Folder')}
              onClick={openInstallDir}
            >
              <FontAwesomeIcon icon={faFolderOpen} />
            </SvgButton>

            {hasUpdate && (
              <SvgButton
                title={t('wine.manager.update', 'Update')}
                onClick={install}
              >
                <FontAwesomeIcon icon={faRepeat} />
              </SvgButton>
            )}

            <SvgButton
              title={t('generic.uninstall', 'Uninstall')}
              onClick={remove}
              className="uninstall"
            >
              <FontAwesomeIcon icon={faTrash} />
            </SvgButton>
          </>
        ) : (
          <SvgButton onClick={install} title={t('generic.install', 'Install')}>
            <DownIcon className="downIcon" />
          </SvgButton>
        )}
      </div>
    </div>
  )
}

export default WineItem
