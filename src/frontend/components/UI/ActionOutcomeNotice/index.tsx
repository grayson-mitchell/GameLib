import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import * as fileSize from 'filesize'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import {
  faCircleCheck,
  faCircleExclamation,
  faCircleInfo,
  faXmark
} from '@fortawesome/free-solid-svg-icons'

import { useActionOutcomeNotice } from 'frontend/state/ActionOutcomeNotice'
import type { QueuedActionOutcome } from 'frontend/state/ActionOutcomeNotice'
import {
  renderNoticeSlot,
  useNoticePhaseFallback
} from 'frontend/components/UI/NoticeStack/noticeSlot'
import type { NoticePhase } from 'frontend/components/UI/NoticeStack/noticeSlot'
import type { VerifyResult, WineInstallResult } from 'common/types'
import './index.scss'

// Quick 261227-hqh: how a Verify or a Wine install ended. No auto-hide, successes
// too: either can run for a long time and the user may be away.

// The same figures as the notification's (`filesize` in gamelib-info).
const formatBytes = fileSize.partial({ base: 2 }) as (arg: unknown) => string

const ROOT_CLASS = 'actionOutcomeNotice'

type Tone = 'success' | 'failed' | 'neutral'

const ICONS = {
  success: faCircleCheck,
  failed: faCircleExclamation,
  neutral: faCircleInfo
}

function toneOf(notice: QueuedActionOutcome): Tone {
  if (notice.kind === 'wineInstall') return 'failed'
  switch (notice.outcome) {
    case 'clean':
    case 'repaired':
    case 'finished':
      return 'success'
    case 'failed':
    case 'notEnoughSpace':
      return 'failed'
    default:
      return 'neutral'
  }
}

function verifyBody(
  t: TFunction,
  { outcome, files, neededBytes }: VerifyResult
): string {
  switch (outcome) {
    case 'clean':
      return t('gamelib:steam.verify.clean', 'All files verified')
    case 'repaired':
      return files === undefined
        ? t('gamelib:steam.verify.repaired', 'Repaired damaged files')
        : t('gamelib:gamepage.installTab.verifyResult.repairedCount', {
            count: files,
            defaultValue_one: 'Repaired {{count}} damaged file',
            defaultValue_other: 'Repaired {{count}} damaged files'
          })
    case 'finished':
      return t('translation:notify.finished.reparing', 'Finished Repairing')
    case 'failed':
      return t(
        'gamelib:gamepage.installTab.failure.verify',
        'Verify failed. Details are in the log.'
      )
    case 'notEnoughSpace':
      return neededBytes === undefined
        ? t(
            'gamelib:gamepage.installTab.verifyResult.noSpace',
            "There isn't enough free disk space to verify this game. The store needs room for the whole game."
          )
        : t(
            'gamelib:gamepage.installTab.verifyResult.noSpaceSize',
            "There isn't enough free disk space to verify this game. The store needs {{size}} free, the size of the whole game.",
            { size: formatBytes(neededBytes) }
          )
    case 'busy':
      return t(
        'gamelib:gamepage.installTab.verifyResult.busy',
        'Another task for this game or store is still running. Try Verify again when it has finished.'
      )
    case 'partlyChecked':
      return t(
        'gamelib:gamepage.installTab.verifyResult.partlyChecked',
        'Only part of this game could be checked. Everything that could be checked is fine now.'
      )
    case 'handedOffToSteam':
      return t(
        'gamelib:gamepage.installTab.verifyResult.steam',
        'Steam is checking the files. Its Downloads page shows the progress.'
      )
    case 'needsSteamRestart':
      return t(
        'gamelib:gamepage.installTab.verifyResult.steamRestart',
        "Steam hasn't picked up this game yet. Choose Restart Steam now on the game's page, then verify again."
      )
    case 'needsSteamSignIn':
      return t(
        'gamelib:gamepage.installTab.verifyResult.steamSignIn',
        'Steam is signed out. Sign in to Steam, then verify again.'
      )
    case 'offline':
      return t(
        'gamelib:gamepage.installTab.verifyResult.offline',
        "You're offline. Verify needs an internet connection."
      )
    // `stopped` is never queued.
    case 'unconfirmed':
    case 'stopped':
      return t(
        'gamelib:gamepage.installTab.verifyResult.unconfirmed',
        "The store's check ended without saying how it went. Verify again to be sure, or see the log."
      )
  }
}

// Each reason gives advice for its own cause only.
function wineBody(t: TFunction, step: WineInstallResult['step']): string {
  switch (step) {
    case 'download':
      return t(
        'gamelib:wineManager.installFailed.download',
        'The download failed. Try again, and check your internet connection if it keeps failing.'
      )
    case 'noLink':
      return t(
        'gamelib:wineManager.installFailed.noLink',
        'This version has no usable download link. Refresh the list or choose another version.'
      )
    case 'checksum':
      return t(
        'gamelib:wineManager.installFailed.checksum',
        'The downloaded file is damaged. Try again.'
      )
    case 'unpack':
      return t(
        'gamelib:wineManager.installFailed.unpack',
        "The downloaded file couldn't be unpacked. It may be damaged, or the disk may be full."
      )
    case 'files':
      return t(
        'gamelib:wineManager.installFailed.files',
        "GameLib couldn't read or write the files. Check the free disk space and the access to the install folder."
      )
    default:
      return t(
        'gamelib:wineManager.installFailed.other',
        'Details are in the log.'
      )
  }
}

function ActionOutcomeToast({ notice }: { notice: QueuedActionOutcome }) {
  const { t } = useTranslation('gamelib')
  const dismiss = useActionOutcomeNotice((s) => s.dismiss)
  const [phase, setPhase] = useState<NoticePhase | null>('in')

  const toCollapsing = () => setPhase('collapsing')
  // The store entry goes only when the exit finishes, so the toast stays mounted through it.
  const remove = () => {
    setPhase(null)
    dismiss(notice.id)
  }
  useNoticePhaseFallback(phase, notice.id, toCollapsing, remove)

  if (phase === null) return null

  function handleDismiss() {
    if (phase !== 'in') return
    setPhase('leaving')
  }

  const tone = toneOf(notice)

  return renderNoticeSlot({
    slotKey: ROOT_CLASS,
    toastKey: notice.id,
    phase,
    toastClassName: `${ROOT_CLASS} ${ROOT_CLASS}--${tone}`,
    toCollapsing,
    remove,
    children: (
      <>
        <FontAwesomeIcon
          icon={ICONS[tone]}
          className="noticeStackIcon actionOutcomeNoticeIcon"
        />
        <div className="noticeStackText actionOutcomeNoticeText" role="alert">
          <div className="noticeStackTitle actionOutcomeNoticeTitle">
            {notice.kind === 'verify'
              ? notice.title
              : t(
                  'gamelib:wineManager.installFailed.title',
                  "Couldn't install {{version}}",
                  { version: notice.version }
                )}
          </div>
          <div className="noticeStackBody actionOutcomeNoticeBody">
            {notice.kind === 'verify'
              ? verifyBody(t, notice)
              : wineBody(t, notice.step)}
          </div>
        </div>
        <button
          className="noticeStackDismiss actionOutcomeNoticeDismiss"
          aria-label={t('gamelib:removalRefused.dismiss', 'Dismiss')}
          onClick={handleDismiss}
        >
          <FontAwesomeIcon icon={faXmark} />
        </button>
      </>
    )
  })
}

export default function ActionOutcomeNotice() {
  const notices = useActionOutcomeNotice((s) => s.notices)
  return (
    <>
      {notices.map((notice) => (
        <ActionOutcomeToast key={notice.id} notice={notice} />
      ))}
    </>
  )
}
