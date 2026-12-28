import type { ReactNode } from 'react'

import SteamEngineLaunchNotice from 'frontend/components/UI/SteamEngineLaunchNotice'
import SteamBottleSetupNotice from 'frontend/components/UI/SteamBottleSetupNotice'
import ReadOnlyStoresNotice from 'frontend/components/UI/ReadOnlyStoresNotice'
import ThemeSaveFailedNotice from 'frontend/components/UI/ThemeSaveFailedNotice'
import RemovalRefusedNotice from 'frontend/components/UI/RemovalRefusedNotice'
import HumbleRefreshFailedNotice from 'frontend/components/UI/HumbleRefreshFailedNotice'
import ActionOutcomeNotice from 'frontend/components/UI/ActionOutcomeNotice'
import './index.scss'

// Sketch 006: every bottom-right notice lives in this ONE region; no notice
// positions itself.
export default function NoticeStack({ children }: { children: ReactNode }) {
  return <div className="noticeStack">{children}</div>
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
