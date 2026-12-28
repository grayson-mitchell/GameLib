import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import {
  faTriangleExclamation,
  faXmark
} from '@fortawesome/free-solid-svg-icons'

import { useHumbleRefreshFailedNotice } from 'frontend/state/HumbleRefreshFailedNotice'
import useAuthState from 'frontend/state/authState'
import { useSuppressStoreEmbedWhile } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import {
  renderNoticeSlot,
  useNoticePhaseFallback
} from 'frontend/components/UI/NoticeStack/noticeSlot'
import type { NoticePhase } from 'frontend/components/UI/NoticeStack/noticeSlot'
import './index.scss'

// 98.5-25 (gap `test: 50`): shown when a Humble Refresh the person pressed ends in a failure. Like
// ThemeSaveFailedNotice there is no auto-hide and no countdown hairline: the person pressed the
// button and must be told it did not work, and the stale-data banner on the Keys screen is easy to
// miss. The text is fixed catalog words and carries no data.
export default function HumbleRefreshFailedNotice() {
  const { t } = useTranslation('gamelib')
  const { visible, seq, dismiss } = useHumbleRefreshFailedNotice()
  // Before any refresh has succeeded there is no older data to speak of.
  const neverRefreshed = useAuthState(
    (state) => (state.humble.syncedAt ?? null) === null
  )
  const [phase, setPhase] = useState<NoticePhase | null>(null)
  const showCount = useRef(0)

  // Held while on screen, including the exit (matches ReadOnlyStoresNotice).
  useSuppressStoreEmbedWhile(phase !== null)

  const toCollapsing = () => setPhase('collapsing')
  const remove = () => setPhase(null)
  useNoticePhaseFallback(phase, showCount.current, toCollapsing, remove)

  // `seq` is a dependency so a repeat failure re-shows a dismissed notice.
  useEffect(() => {
    if (!visible) return
    showCount.current += 1
    setPhase('in')
  }, [visible, seq])

  if (phase === null) return null

  function handleDismiss() {
    if (phase !== 'in') return
    dismiss()
    setPhase('leaving')
  }

  return renderNoticeSlot({
    slotKey: 'humbleRefreshFailed',
    toastKey: showCount.current,
    phase,
    toastClassName: 'humbleRefreshFailedNotice',
    toCollapsing,
    remove,
    children: (
      <>
        <FontAwesomeIcon
          icon={faTriangleExclamation}
          className="noticeStackIcon humbleRefreshFailedNoticeIcon"
        />
        <div className="noticeStackText humbleRefreshFailedNoticeText">
          <div className="noticeStackTitle humbleRefreshFailedNoticeTitle">
            {t(
              'humbleKeys.refreshFailedTitle',
              "Couldn't refresh your Humble library"
            )}
          </div>
          <div className="noticeStackBody humbleRefreshFailedNoticeBody">
            {neverRefreshed
              ? t(
                  'humbleKeys.refreshFailedBodyNoData',
                  'No refresh has succeeded yet. Try again in a moment.'
                )
              : t(
                  'humbleKeys.refreshFailedBody',
                  'Showing the data from your last successful refresh. Try again in a moment.'
                )}
          </div>
        </div>
        <button
          className="noticeStackDismiss humbleRefreshFailedNoticeDismiss"
          aria-label={t('humbleKeys.refreshFailedDismiss', 'Dismiss')}
          onClick={handleDismiss}
        >
          <FontAwesomeIcon icon={faXmark} />
        </button>
      </>
    )
  })
}
