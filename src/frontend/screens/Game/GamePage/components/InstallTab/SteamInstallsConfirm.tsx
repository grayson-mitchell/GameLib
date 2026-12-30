import { useTranslation } from 'react-i18next'
import type { SteamInstallCopy } from 'common/types/steam'

interface Props {
  installs: SteamInstallCopy[]
}

/**
 * quick 261230-l5r: the body of "Remove all Steam installs?". It renders the
 * list the sweep is sent and nothing else, so it names exactly what goes: each
 * folder by its full path, and a bottle only where the whole bottle goes too.
 * The paths are plain text children; none of them passes through a translation
 * parameter.
 */
const SteamInstallsConfirm = ({ installs }: Props) => {
  const { t } = useTranslation('gamelib')

  // Literal keys, so the extractor sees each one.
  const sourceLabels: Record<SteamInstallCopy['source'], string> = {
    native: t('gamelib:steam.uninstall.copySource.native', 'Mac Steam'),
    bottle: t(
      'gamelib:steam.uninstall.copySource.bottle',
      'Windows Steam (CrossOver)'
    ),
    bridge: t('gamelib:steam.uninstall.copySource.bridge', 'Steam bridge')
  }

  return (
    <div className="steamInstallsConfirm">
      <p>
        {t(
          'gamelib:steam.uninstall.removeAllInstallsLead',
          "This removes the installs below, with any mods and anything else inside them. It can't be undone."
        )}
      </p>
      <ul className="steamInstallsConfirm__list">
        {installs.map((install) => (
          <li key={install.source}>
            <strong>{sourceLabels[install.source]}</strong>
            <span className="steamInstallsConfirm__path">
              {install.installPath}
            </span>
            {install.bottle !== null && (
              <span>
                {t(
                  'gamelib:steam.uninstall.removeAllInstallsBottle',
                  'The whole bottle {{bottle}} is deleted too, with any saves and files inside it.',
                  { bottle: install.bottle }
                )}
              </span>
            )}
            {/* Steam may remove the native install, and it does not keep a
                shared folder back, so that line promises less. */}
            {install.folderShared && (
              <span>
                {install.source === 'native'
                  ? t(
                      'gamelib:steam.uninstall.removeAllInstallsFolderSharedNative',
                      "Another game uses this folder. Steam may delete this game's files, or leave the folder in place."
                    )
                  : t(
                      'gamelib:steam.uninstall.removeAllInstallsFolderShared',
                      "Another game uses this folder, so the folder stays. Only Steam's record of this game is removed."
                    )}
              </span>
            )}
            {install.steamAsks && (
              <span>
                {t(
                  'gamelib:steam.uninstall.removeAllInstallsSteamAsks',
                  'Steam asks you to confirm this one.'
                )}
              </span>
            )}
          </li>
        ))}
      </ul>
      <p>
        {t(
          'gamelib:steam.uninstall.removeAllInstallsKept',
          'Copies of the game that you keep anywhere else stay.'
        )}
      </p>
    </div>
  )
}

export default SteamInstallsConfirm
