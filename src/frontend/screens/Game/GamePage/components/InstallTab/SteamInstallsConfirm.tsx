import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import BridgeBottleChoice from 'frontend/components/UI/BridgeBottleChoice'
import { deletesBottleByDefault } from 'frontend/screens/Game/GamePage/actions/bridgeBottle'
import type { SteamInstallCopy } from 'common/types/steam'

interface Props {
  installs: SteamInstallCopy[]
  /** Told whether the bridge bottle goes too, as this box shows it. */
  onRemoveBottleChange?: (value: boolean) => void
}

/**
 * quick 261230-l5r: the body of "Remove all Steam installs?". It renders the
 * list the sweep is sent and nothing else, so it names exactly what goes: each
 * folder by its full path, and a bottle only where the whole bottle goes too.
 * The paths are plain text children; none of them passes through a translation
 * parameter.
 *
 * quick 261231-cdj: under the bridge install whose bottle would go, the box also
 * names what else that bottle holds and offers to keep it.
 */
const SteamInstallsConfirm = ({ installs, onRemoveBottleChange }: Props) => {
  const { t } = useTranslation('gamelib')
  // One source each, so at most one entry has a bottle. `null` is the preselection.
  const [choice, setChoice] = useState<boolean | null>(null)
  const contents =
    installs.find((install) => install.bottleContents !== null)
      ?.bottleContents ?? null
  const removeBottle =
    choice ?? (contents !== null && deletesBottleByDefault(contents))

  const change = (value: boolean) => {
    setChoice(value)
    onRemoveBottleChange?.(value)
  }

  // A box shown again starts from the preselection, and says so: what Yes sends is what is on screen.
  useEffect(() => {
    if (contents !== null) onRemoveBottleChange?.(removeBottle)
  }, [removeBottle])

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
            {install.bottle !== null && removeBottle && (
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
            {install.bottle !== null && install.bottleContents !== null && (
              <BridgeBottleChoice
                name={install.bottle}
                contents={install.bottleContents}
                value={removeBottle}
                onChange={change}
                savesSaidByCaller
              />
            )}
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
