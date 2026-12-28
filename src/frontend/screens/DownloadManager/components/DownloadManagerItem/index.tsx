import './index.css'

import { useEffect, useState } from 'react'

import { DMQueueElement, DownloadManagerState, Runner } from 'common/types'
import StopIcon from 'frontend/assets/stop-icon.svg?react'
import { CachedImage, SvgButton } from 'frontend/components/UI'
import { handleStopInstallation } from 'frontend/helpers/library'
import { getGameInfo, getStoreName } from 'frontend/helpers'
import { useTranslation } from 'react-i18next'
import { hasProgress } from 'frontend/hooks/hasProgress'
import useUiState from 'frontend/state/uiState'
import {
  useAmazonAccount,
  useEpicAccount,
  useGogAccount,
  useSteamAccount
} from 'frontend/state/accountHooks'
import { useNavigate } from 'react-router-dom'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { faRepeat } from '@fortawesome/free-solid-svg-icons'
import PlayIcon from 'frontend/assets/play-icon.svg?react'
import PauseIcon from 'frontend/assets/pause-icon.svg?react'
import {
  classifyDMItemStatus,
  classifyWaitingRow,
  offersRetry,
  retryParams
} from './status'
import { isStore } from 'common/storeCapabilities'

type Props = {
  element?: DMQueueElement
  current: boolean
  state?: DownloadManagerState
  handleClearItem?: (appName: string, runner: Runner) => void
  /** The same game of the same store is queued or downloading. */
  inQueue?: boolean
}

const options: Intl.DateTimeFormatOptions = {
  hour: 'numeric',
  minute: 'numeric'
}

function convertToTime(time: number) {
  const date = time ? new Date(time) : new Date()
  const hour = new Intl.DateTimeFormat(undefined, options).format(date)
  return {
    hour,
    date: date.toLocaleDateString(),
    fullDate: date.toLocaleString()
  }
}

const DownloadManagerItem = ({
  element,
  current,
  state,
  handleClearItem,
  inQueue = false
}: Props) => {
  const amazon = useAmazonAccount()
  const epic = useEpicAccount()
  const gog = useGogAccount()
  const steam = useSteamAccount()
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const { t } = useTranslation('gamepage')
  const { t: t2 } = useTranslation('translation')
  const { t: tGamelib } = useTranslation('gamelib')
  const isPaused = state && ['idle', 'paused'].includes(state)

  const navigate = useNavigate()

  if (!element) {
    return (
      <h5 style={{ paddingTop: 'var(--space-xs' }}>
        {t2('queue.label.empty', 'Nothing to download')}
      </h5>
    )
  }

  const library = [
    ...epic.library,
    ...gog.library,
    ...amazon.library,
    ...steam.library
  ]

  const { params, addToQueueTime, endTime, type, startTime } = element
  const {
    appName,
    runner,
    path,
    gameInfo: DmGameInfo,
    size,
    platformToInstall
  } = params
  const currentApp = library.find(
    (val) => val.app_name === appName && val.runner === runner
  )

  const [gameInfo, setGameInfo] = useState(DmGameInfo)

  useEffect(() => {
    const getNewInfo = async () => {
      const newInfo = await getGameInfo(appName, runner)
      if (newInfo && !isStore(newInfo, 'sideload')) {
        setGameInfo(newInfo)
      }
    }
    getNewInfo()
  }, [element])

  // A history entry can hold `{}` as its game info.
  const { art_cover, art_square, install } = gameInfo || {}
  const is_dlc = install?.is_dlc

  const [progress] = hasProgress(appName, runner)
  const { status } = element
  // A failure and a cancel are told apart, for every store.
  const { finished, failed, canceled } = classifyDMItemStatus(status, current)
  const retry = offersRetry(element, {
    inQueue,
    installed: currentApp?.is_installed === true,
    pinned:
      !!currentApp &&
      isStore(currentApp, 'gog') &&
      currentApp.install.pinnedVersion === true
  })
  // Only the rows of the finished list can be cleared.
  const { paused, offersResume, confirmRemove } = classifyWaitingRow(
    element,
    current,
    handleClearItem !== undefined
  )
  // Finished, but the store never said that every file arrived.
  const unconfirmed = status === 'done' && element.unconfirmed === true

  const stopInstallation = async () => {
    if (!gameInfo) {
      return
    }
    // NOTE: do not gate cancel on gameInfo.folder_name. Steam GameInfo never
    // populates folder_name (Steam uses the steamapps model, not Heroic's
    // per-game folder), so requiring it silently no-oped every Steam cancel.
    // The backend removeDownloaded path keeps its own `if (folder_name)` guard,
    // so dropping this check cannot trigger a destructive removeFolder().
    return handleStopInstallation(
      appName,
      path,
      t,
      progress,
      runner,
      showDialogModal,
      gameInfo.title,
      type === 'update'
    )
  }

  const goToGamePage = () => {
    if (is_dlc) {
      return
    }
    return navigate(`/gamepage/${runner}/${appName}`, {
      state: { gameInfo }
    })
  }

  const queueAgain = () => {
    const request = retryParams(element)
    const sent =
      type === 'update'
        ? window.api.updateGame(request)
        : window.api.install(request)
    // The refusal can quote the params, so it is not logged.
    sent.catch(() =>
      window.api.logError(`Retry of ${appName} (${runner}) was refused`)
    )
  }

  // using one element for the different states so it doesn't
  // lose focus from the button when using a game controller
  const handleMainActionClick = () => {
    if (finished) {
      return goToGamePage()
    }

    // MUST return: the queue holds one entry per game, so the removeFromDMQueue
    // below would cancel the download that was just asked for.
    if (retry) {
      queueAgain()
      return
    }

    // A row of the finished list is only cleared. The queue can hold a new
    // download of the same game, which must go on.
    if (handleClearItem) {
      handleClearItem(appName, params.runner)
      return
    }

    if (current || confirmRemove) stopInstallation()
    else window.api.removeFromDMQueue(appName)
  }

  // using one element for the different states so it doesn't
  // lose focus from the button when using a game controller
  const handleSecondaryActionClick = () => {
    if (isPaused) {
      window.api.resumeCurrentDownload()
    } else if (state === 'running') {
      window.api.pauseCurrentDownload()
    }
  }

  // The second button of a row that offers Retry: it dismisses without queuing.
  const handleRemoveClick = () => {
    if (handleClearItem) {
      handleClearItem(appName, params.runner)
    }
  }

  const mainActionIcon = () => {
    if (finished) {
      if (is_dlc) {
        return <>-</>
      }
      return <PlayIcon className="playIcon" />
    }

    if (retry) {
      return <FontAwesomeIcon icon={faRepeat} size="2x" className="retryIcon" />
    }

    if (canceled) {
      return <StopIcon className="installIcon" />
    }

    return <StopIcon className="cancelIcon" />
  }

  const secondaryActionIcon = () => {
    if (isPaused) {
      return <PlayIcon className="playIcon" />
    } else if (state === 'running') {
      return <PauseIcon className="pauseIcon" />
    } else {
      return <></>
    }
  }

  const getTime = () => {
    if (finished) {
      return convertToTime(endTime)
    }
    if (current) {
      return convertToTime(startTime)
    }
    return convertToTime(addToQueueTime)
  }

  const mainIconTitle = () => {
    if (retry) {
      return tGamelib('queue.label.retry', 'Retry')
    }
    // "Open" makes no sense for a download that failed.
    if (finished) {
      return t('Open')
    }

    return current
      ? t('button.cancel', 'Cancel')
      : t('queue.label.remove', 'Remove from Downloads')
  }

  const secondaryIconTitle = () => {
    if (isPaused) {
      return t('queue.label.resume', 'Resume download')
    } else if (state === 'running') {
      return t('queue.label.pause', 'Pause download')
    } else {
      return ''
    }
  }

  const getStatusColor = () => {
    if (element.status === 'done') {
      return unconfirmed ? 'var(--status-warning)' : 'var(--success)'
    }

    if (canceled || failed) {
      return 'var(--cancel-button, var(--danger))'
    }

    return current ? 'var(--text-default)' : 'var(--accent)'
  }

  if (!currentApp) {
    return null
  }

  const { title } = currentApp
  const cover = art_cover || art_square

  const translatedTypes = {
    install: t2('download-manager.install-type.install', 'Install'),
    update: t2('download-manager.install-type.update', 'Update')
  }

  const { fullDate, hour, date } = getTime()

  return (
    <div className="downloadManagerListItem">
      <span
        role="button"
        onClick={() => goToGamePage()}
        className="downloadManagerTitleList"
        style={{
          color: getStatusColor(),
          cursor: is_dlc ? 'default' : 'pointer'
        }}
      >
        {cover && <CachedImage src={cover} alt={title} />}
        <span className="titleSize">
          {title}
          <span title={path}>
            {size ?? ''} |{' '}
            {platformToInstall === 'osx' ? 'Mac' : platformToInstall}
            {paused
              ? ` (${tGamelib('downloadManager.progressPaused', 'Paused')})`
              : ''}
            {failed
              ? ` (${tGamelib('queue.label.failed', 'Failed')})`
              : canceled
                ? ` (${t('queue.label.canceled', 'Canceled')})`
                : ''}
            {unconfirmed
              ? ` (${tGamelib('queue.label.unconfirmed', 'Not confirmed, use Verify to check')})`
              : ''}
          </span>
        </span>
      </span>
      <span title={fullDate}>
        {date} {hour}
      </span>
      <span>{translatedTypes[type]}</span>
      <span>{getStoreName(runner, t2('Other'))}</span>
      <span className="icons">
        <SvgButton onClick={handleMainActionClick} title={mainIconTitle()}>
          {mainActionIcon()}
        </SvgButton>
        {current && (
          <SvgButton
            onClick={handleSecondaryActionClick}
            title={secondaryIconTitle()}
          >
            {secondaryActionIcon()}
          </SvgButton>
        )}
        {offersResume && (
          <SvgButton
            onClick={() => window.api.resumeCurrentDownload(appName, runner)}
            title={t('queue.label.resume', 'Resume download')}
          >
            <PlayIcon className="playIcon" />
          </SvgButton>
        )}
        {retry && handleClearItem && (
          <SvgButton
            onClick={handleRemoveClick}
            title={t('queue.label.remove', 'Remove from Downloads')}
          >
            <StopIcon className="cancelIcon" />
          </SvgButton>
        )}
      </span>
    </div>
  )
}

export default DownloadManagerItem
