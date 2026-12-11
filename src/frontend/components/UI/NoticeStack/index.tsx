import type { ReactNode } from 'react'

import SteamEngineLaunchNotice from 'frontend/components/UI/SteamEngineLaunchNotice'
import ReadOnlyStoresNotice from 'frontend/components/UI/ReadOnlyStoresNotice'
import ThemeSaveFailedNotice from 'frontend/components/UI/ThemeSaveFailedNotice'
import RemovalRefusedNotice from 'frontend/components/UI/RemovalRefusedNotice'
import './index.scss'

// Sketch 006: every bottom-right notice lives in this ONE region; no notice
// positions itself.
export default function NoticeStack({ children }: { children: ReactNode }) {
  return <div className="noticeStack">{children}</div>
}

// Steam first: the transient Steam notices appear and collapse above the rest.
// The read-only stores notice (phase 68, data integrity) follows them, then the
// theme save-failure notice (phase 64): also data that did not reach disk, also
// dismissed by hand. The removal-refusal toasts (phase 82) come last: also
// something the user must acknowledge. Quick 261212-9us removed the Humble
// session-expired toast because the Library's signed-out banner already shows
// an expired Humble sign-in.
export function AppNoticeStack() {
  return (
    <NoticeStack>
      <SteamEngineLaunchNotice />
      <ReadOnlyStoresNotice />
      <ThemeSaveFailedNotice />
      <RemovalRefusedNotice />
    </NoticeStack>
  )
}
