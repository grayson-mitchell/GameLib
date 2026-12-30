/**
 * quick 261231-cdj: what an uninstall box says about a Steam bridge game's bottle. Used by the uninstall box and
 * by "Remove all Steam installs". It renders the report and the switch for whether the bottle goes; the box
 * that holds it keeps the value.
 */
import './index.scss'
import { useTranslation } from 'react-i18next'
import type { BridgeBottleContents } from 'common/types/steam'
import { bridgeBottlePath } from 'frontend/screens/Game/GamePage/actions/bridgeBottle'
import ToggleSwitch from '../ToggleSwitch'

interface BridgeBottleChoiceProps {
  name: string
  contents: BridgeBottleContents
  /** Whether the bottle goes too. Off keeps it, and only the game is removed. */
  value: boolean
  onChange: (value: boolean) => void
  /** The box around this one already says that the bottle goes, saves included: it is said once. */
  savesSaidByCaller?: boolean
}

export default function BridgeBottleChoice({
  name,
  contents,
  value,
  onChange,
  savesSaidByCaller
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
      <ToggleSwitch
        htmlId="removeBridgeBottle"
        value={value}
        title={t('gamelib:uninstall.removeBottle', {
          defaultValue: "Remove this game's bottle: {{bottle}}",
          bottle: name
        })}
        handleChange={() => onChange(!value)}
      />
      {value && !savesSaidByCaller && (
        <p className="bridgeBottleChoice__warning">
          {t(
            'gamelib:uninstall.removeBottleWarning',
            "This can't be undone. Saves kept inside the bottle are deleted."
          )}
        </p>
      )}
      {!value && (
        <>
          <p>
            {t(
              'gamelib:uninstall.bottleStays',
              'The bottle and everything else in it stay. GameLib does not delete it later. It is here:'
            )}
          </p>
          <p className="bridgeBottleChoice__path">{bridgeBottlePath(name)}</p>
        </>
      )}
    </div>
  )
}
