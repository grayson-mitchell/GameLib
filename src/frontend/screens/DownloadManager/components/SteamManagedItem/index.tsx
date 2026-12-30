import './index.css'

import { useTranslation } from 'react-i18next'
import { useSteamAccount } from 'frontend/state/accountHooks'
import { hasProgress } from 'frontend/hooks/hasProgress'
import { steamManagedPercent, type SteamManagedRow } from './steamManagedModel'
import { SteamManagedItemView } from './SteamManagedItemView'

// debug/steam-dl-missing-in-downloads: one row for an install or update the
// Steam client is downloading (steam://install hand-off). Progress is the ACF
// poller's. Pause is shown but disabled (GameLib has no handle on Steam's
// download). Cancel (quick 261105-vfq) stops GameLib's poll via kill ->
// SteamGame.stop() -> cancelDelegatedInstall; it never touches Steam.
// quick 261231-gjo: a watched row is an update Steam runs by itself. Its figures
// are the snapshot's and there is nothing of GameLib's to cancel.
export default function SteamManagedItem({ row }: { row: SteamManagedRow }) {
  const steam = useSteamAccount()
  const { t: tGamelib } = useTranslation('gamelib')
  const [progress] = hasProgress(row.appName, 'steam')

  const gameInfo = steam.library.find((game) => game.app_name === row.appName)
  const title = gameInfo?.title ?? row.appName

  return (
    <SteamManagedItemView
      appName={row.appName}
      title={title}
      gameInfo={gameInfo}
      percent={steamManagedPercent(
        row.watched ? row.percent : progress.percent
      )}
      bytes={row.watched ? row.bytes : progress.bytes}
      t={(key, fallback) => tGamelib(key, fallback)}
      onCancel={
        row.watched
          ? undefined
          : () => void window.api.kill(row.appName, 'steam')
      }
    />
  )
}
