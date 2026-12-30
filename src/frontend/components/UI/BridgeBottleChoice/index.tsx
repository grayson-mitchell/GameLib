/**
 * quick 261231-cdj: what an uninstall box says about a Steam bridge game's bottle. Used by the uninstall box and
 * by "Remove all Steam installs". It renders the report and nothing else.
 */
import './index.scss'
import { useTranslation } from 'react-i18next'
import type { BridgeBottleContents } from 'common/types/steam'

interface BridgeBottleChoiceProps {
  name: string
  contents: BridgeBottleContents
}

export default function BridgeBottleChoice({
  name,
  contents
}: BridgeBottleChoiceProps) {
  const { t } = useTranslation('gamelib')

  return (
    <div className="bridgeBottleChoice">
      {contents.found.length > 0 && (
        <div className="bridgeBottleChoice__warning">
          {t('gamelib:uninstall.bottleHoldsMore', {
            defaultValue: 'The bottle {{bottle}} holds more than the game:',
            bottle: name
          })}
          {/* The names are the user's own folders: plain text, never a translation parameter. */}
          <ul className="bridgeBottleChoice__found">
            {contents.found.map((path, index) => (
              <li key={`${index}:${path}`}>{path}</li>
            ))}
          </ul>
        </div>
      )}
      {!contents.complete && (
        <p className="bridgeBottleChoice__warning">
          {t('gamelib:uninstall.bottleNotChecked', {
            defaultValue:
              "GameLib couldn't check everything in the bottle {{bottle}}. It may hold more than the game.",
            bottle: name
          })}
        </p>
      )}
      <p className="bridgeBottleChoice__warning">
        {t(
          'gamelib:uninstall.removeBottleWarning',
          "This can't be undone. Saves kept inside the bottle are deleted."
        )}
      </p>
    </div>
  )
}
