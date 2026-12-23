import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import {
  faCircleCheck,
  faSpinner,
  faTriangleExclamation,
  faXmark
} from '@fortawesome/free-solid-svg-icons'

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
  resuming: boolean
}

// Quick 261223-ujg: the bottled-Steam setup progress as a stacked notice (sketch 006), replacing the
// self-positioned banner SteamBottleSetup.tsx used to render. The consent step stays the modal Dialog
// there; this shows provisioning, ready and error. No auto-hide and no countdown hairline (like
// ThemeSaveFailedNotice): provisioning is long-running, and ready and error are acknowledged by hand.
export default function SteamBottleSetupNotice() {
  const { t } = useTranslation('gamelib')
  const { isOpen, phase, error, resumeInstall, setPhase, close } =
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
    setShown({ phase, error, resuming })
  }, [visible, phase, error, resuming])

  if (slot === null) return null

  function handleClose() {
    if (slot !== 'in') return
    close()
  }

  function handleRetry() {
    if (slot !== 'in') return
    setPhase('consent')
  }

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
    lines = [
      t(
        'steam.bottle.setupNotice.provisioningBody',
        'Finish the Steam installer that opened. On its last screen, untick "Run Steam", then click Finish.'
      )
    ]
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
          ),
      t(
        'steam.bottle.setupNotice.readyFirstPlay',
        'The first time you play, Steam updates itself and asks you to sign in. That can take a few minutes. Use the same Steam account as in GameLib.'
      )
    ]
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
        </div>
        {trailing}
      </>
    )
  })
}
