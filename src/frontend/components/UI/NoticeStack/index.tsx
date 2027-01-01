import { useEffect, useRef, useState } from 'react'
import type { ReactNode, RefObject } from 'react'

import SteamEngineLaunchNotice from 'frontend/components/UI/SteamEngineLaunchNotice'
import SteamBottleSetupNotice from 'frontend/components/UI/SteamBottleSetupNotice'
import ReadOnlyStoresNotice from 'frontend/components/UI/ReadOnlyStoresNotice'
import ThemeSaveFailedNotice from 'frontend/components/UI/ThemeSaveFailedNotice'
import RemovalRefusedNotice from 'frontend/components/UI/RemovalRefusedNotice'
import HumbleRefreshFailedNotice from 'frontend/components/UI/HumbleRefreshFailedNotice'
import ActionOutcomeNotice from 'frontend/components/UI/ActionOutcomeNotice'
import './index.scss'

// A store page is a native view above the whole web page, so a notice under it
// would be lost. The stack therefore publishes the room it takes as
// --notice-strip-height on the document root, and `.WebView__embedContainer`
// (screens/WebView/index.css) leaves that much free under the embed slot.
// Returns whether the stack is capped, i.e. its notices are taller than it.
function useNoticeStrip(
  regionRef: RefObject<HTMLDivElement | null>,
  itemsRef: RefObject<HTMLDivElement | null>
) {
  const [capped, setCapped] = useState(false)

  useEffect(() => {
    const region = regionRef.current
    const items = itemsRef.current
    if (!region || !items || typeof ResizeObserver !== 'function') return

    const rootStyle = document.documentElement.style
    let published = ''
    // Both boxes are watched: once capped, the region stops changing size and
    // only the inner element still reports.
    const observer = new ResizeObserver(() => {
      const height = region.getBoundingClientRect().height
      setCapped(items.getBoundingClientRect().height - height > 1)
      // The region sits --space-lg off the bottom; leave the same gap above it.
      const strip =
        height > 0 ? `calc(${Math.ceil(height)}px + 2 * var(--space-lg))` : ''
      if (strip === published) return
      published = strip
      if (strip) rootStyle.setProperty('--notice-strip-height', strip)
      else rootStyle.removeProperty('--notice-strip-height')
    })
    observer.observe(region)
    observer.observe(items)

    return () => {
      observer.disconnect()
      rootStyle.removeProperty('--notice-strip-height')
    }
  }, [regionRef, itemsRef])

  return capped
}

// Sketch 006: every bottom-right notice lives in this ONE region; no notice
// positions itself.
export default function NoticeStack({ children }: { children: ReactNode }) {
  const regionRef = useRef<HTMLDivElement>(null)
  const itemsRef = useRef<HTMLDivElement>(null)
  const capped = useNoticeStrip(regionRef, itemsRef)

  return (
    <div
      ref={regionRef}
      className={capped ? 'noticeStack noticeStack--capped' : 'noticeStack'}
    >
      <div ref={itemsRef} className="noticeStackItems">
        {children}
      </div>
    </div>
  )
}

// Steam first: the transient Steam notices appear and collapse above the rest. The bottled-Steam
// setup progress (quick 261223-ujg) follows the engine-launch notice: also a Steam notice, but it stays
// until the setup is acknowledged.
// The read-only stores notice (phase 68, data integrity) follows them, then the
// theme save-failure notice (phase 64): also data that did not reach disk, also
// dismissed by hand. The removal-refusal toasts (phase 82) follow: also
// something the user must acknowledge. The Humble refresh-failure notice
// (98.5-25) comes last: a Refresh the person pressed that did not work, also
// dismissed by hand. Quick 261212-9us removed the Humble
// session-expired toast because the Library's signed-out banner already shows
// an expired Humble sign-in. The outcome notices (quick 261227-hqh: how a
// Verify or a Wine install ended) are last, also dismissed by hand.
export function AppNoticeStack() {
  return (
    <NoticeStack>
      <SteamEngineLaunchNotice />
      <SteamBottleSetupNotice />
      <ReadOnlyStoresNotice />
      <ThemeSaveFailedNotice />
      <RemovalRefusedNotice />
      <HumbleRefreshFailedNotice />
      <ActionOutcomeNotice />
    </NoticeStack>
  )
}
