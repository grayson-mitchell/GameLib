import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import {
  faCircleCheck,
  faSpinner,
  faTriangleExclamation,
  faXmark
} from '@fortawesome/free-solid-svg-icons'

import type { SteamBottleFirstRun } from 'common/types/steam'
import { useSteamBottleSetup } from 'frontend/state/SteamBottleSetup'
import type { SteamBottleSetupPhase } from 'frontend/state/SteamBottleSetup'
import { useSuppressStoreEmbedWhile } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import {
  renderNoticeSlot,
  useNoticePhaseFallback
} from 'frontend/components/UI/NoticeStack/noticeSlot'
import type { NoticePhase } from 'frontend/components/UI/NoticeStack/noticeSlot'
import './index.scss'

// What the toast shows. Kept in state so the text survives the exit animation: closing the store
// resets its phase, error and pending install before the toast has left.
interface Shown {
  phase: Exclude<SteamBottleSetupPhase, 'consent'>
  error?: string
  firstRun?: SteamBottleFirstRun
  resuming: boolean
}

// Quick 261223-ujg: the bottled-Steam setup progress as a stacked notice (sketch 006), replacing the
// self-positioned banner SteamBottleSetup.tsx used to render. The consent step stays the modal Dialog
// there; this shows provisioning, ready and error. No auto-hide and no countdown hairline (like
// ThemeSaveFailedNotice): provisioning is long-running, and ready and error are acknowledged by hand.
export default function SteamBottleSetupNotice() {
  const { t } = useTranslation('gamelib')
  const { isOpen, phase, error, firstRun, resumeInstall, setPhase, close } =
    useSteamBottleSetup()
  // `slot` is the toast's exit animation state, never the store's setup `phase`.
  const [slot, setSlot] = useState<NoticePhase | null>(null)
  const [shown, setShown] = useState<Shown>({
    phase: 'provisioning',
    resuming: false
  })
  const showCount = useRef(0)

  const visible = isOpen && phase !== 'consent'
  const resuming = resumeInstall !== undefined

  // Held while on screen, including the exit (matches ReadOnlyStoresNotice).
  useSuppressStoreEmbedWhile(slot !== null)

  const toCollapsing = () => setSlot('collapsing')
  const remove = () => setSlot(null)
  useNoticePhaseFallback(slot, showCount.current, toCollapsing, remove)

  useEffect(() => {
    if (visible) {
      showCount.current += 1
      setSlot('in')
    } else {
      setSlot((current) => (current === 'in' ? 'leaving' : current))
    }
  }, [visible])

  // A phase change between provisioning, ready and error re-renders the same toast.
  useEffect(() => {
    if (!visible) return
    setShown({ phase, error, firstRun, resuming })
  }, [visible, phase, error, firstRun, resuming])

  if (slot === null) return null

  function handleClose() {
    if (slot !== 'in') return
    close()
  }

  function handleRetry() {
    if (slot !== 'in') return
    setPhase('consent')
  }

  // What the setup is doing now, from the backend's phase (quick 261230-bsh).
  function stepText(run?: SteamBottleFirstRun): string {
    switch (run?.phase) {
      case 'starting':
        return t(
          'steam.bottle.setupNotice.stepStarting',
          'Steam is starting for the first time.'
        )
      case 'updating':
        return run.percent === undefined
          ? t(
              'steam.bottle.setupNotice.stepUnpacking',
              'Steam is installing its update. It restarts by itself.'
            )
          : t(
              'steam.bottle.setupNotice.stepDownloading',
              'Steam is downloading its update: {{percent}}%',
              { percent: run.percent }
            )
      case 'signIn':
        return t(
          'steam.bottle.setupNotice.stepSignIn',
          'Sign in to Steam in the window that opened. Use the same Steam account as in GameLib.'
        )
      case 'closing':
      case 'done':
        return t(
          'steam.bottle.setupNotice.stepClosing',
          'You are signed in. GameLib is closing Steam to finish the setup.'
        )
      default:
        return t(
          'steam.bottle.setupNotice.stepInstalling',
          'GameLib is installing Steam in its own bottle. This takes a minute or two.'
        )
    }
  }

  const percent =
    shown.phase === 'provisioning' ? shown.firstRun?.percent : undefined

  const dismiss = (
    <button
      className="noticeStackDismiss steamBottleSetupNoticeDismiss"
      aria-label={t('steam.bottle.setupNotice.dismiss', 'Dismiss')}
      onClick={handleClose}
    >
      <FontAwesomeIcon icon={faXmark} />
    </button>
  )

  let icon = faSpinner
  let title = t(
    'steam.bottle.setupNotice.provisioningTitle',
    'Setting up Steam'
  )
  let lines: string[] = []
  let trailing = dismiss

  if (shown.phase === 'provisioning') {
    lines = [stepText(shown.firstRun)]
    if (shown.resuming) {
      lines.push(
        t(
          'steam.bottle.setupNotice.provisioningContinue',
          'GameLib continues your install once Steam is in place.'
        )
      )
    }
    // One labelled button, no lone X: a bare dismiss read as an acknowledgement while it silently
    // abandoned the install (D-UAT-18).
    trailing = (
      <button
        className="noticeStackAction steamBottleSetupNoticeAction"
        onClick={handleClose}
      >
        {shown.resuming
          ? t('steam.bottle.setupNotice.cancelInstall', 'Cancel install')
          : t('steam.bottle.setupNotice.close', 'Close')}
      </button>
    )
  } else if (shown.phase === 'ready') {
    icon = faCircleCheck
    title = t('steam.bottle.setupNotice.readyTitle', 'Steam is ready')
    lines = [
      shown.resuming
        ? t(
            'steam.bottle.setupNotice.readyBodyResumed',
            'Steam is installed in its bottle. GameLib has started your install.'
          )
        : t(
            'steam.bottle.setupNotice.readyBodyIdle',
            'Steam is installed in its bottle. Windows Steam games can now install and play.'
          )
    ]
    // Said only when it is still ahead: the setup normally ends updated and signed in.
    if (shown.firstRun?.phase !== 'done') {
      lines.push(
        t(
          'steam.bottle.setupNotice.readyFirstPlay',
          'The first time you play, Steam updates itself and asks you to sign in. That can take a few minutes. Use the same Steam account as in GameLib.'
        )
      )
    }
  } else {
    icon = faTriangleExclamation
    title = t('steam.bottle.setupNotice.errorTitle', 'Steam setup stopped')
    lines = [shown.error ?? '']
    trailing = (
      <>
        <button
          className="noticeStackAction steamBottleSetupNoticeAction"
          onClick={handleRetry}
        >
          {t('steam.bottle.setupNotice.retry', 'Try again')}
        </button>
        {dismiss}
      </>
    )
  }

  return renderNoticeSlot({
    slotKey: 'steamBottleSetup',
    toastKey: showCount.current,
    phase: slot,
    toastClassName: 'steamBottleSetupNotice',
    toCollapsing,
    remove,
    children: (
      <>
        <FontAwesomeIcon
          icon={icon}
          spin={shown.phase === 'provisioning'}
          className="noticeStackIcon steamBottleSetupNoticeIcon"
        />
        <div className="noticeStackText steamBottleSetupNoticeText">
          <div className="noticeStackTitle steamBottleSetupNoticeTitle">
            {title}
          </div>
          {lines.map((line, index) => (
            <div
              key={index}
              className="noticeStackBody steamBottleSetupNoticeLine"
            >
              {line}
            </div>
          ))}
          {percent !== undefined && (
            <div
              className="steamBottleSetupNoticeBar"
              role="progressbar"
              aria-label={t(
                'steam.bottle.setupNotice.progressLabel',
                'Steam update download'
              )}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
            >
              <div
                className="steamBottleSetupNoticeBarFill"
                style={{ width: `${percent}%` }}
              />
            </div>
          )}
        </div>
        {trailing}
      </>
    )
  })
}
