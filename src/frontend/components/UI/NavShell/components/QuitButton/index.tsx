import { faPowerOff } from '@fortawesome/free-solid-svg-icons'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { useTranslation } from 'react-i18next'
import { handleQuit } from 'frontend/helpers'

/**
 * Relocated Quit action (34.10-05 Task 2), ported from the retired left
 * navigation's quit control. It asks no question of its own: it calls the quit
 * directly and the Rust quit decides whether to ask (a download, a game or a
 * bridge host running), so every quit path (this button, the tray, the close
 * button, Cmd+Q, Dock Quit) shows the same single box or none. Phase 34.12
 * (D-05) re-anchors this button as the onboarding tour's `nav-quit` step.
 */
export default function QuitButton() {
  const { t } = useTranslation()

  return (
    <button
      className="NavItem"
      onClick={() => handleQuit()}
      data-tour="nav-quit"
    >
      <div className="NavItem__icon">
        <FontAwesomeIcon
          icon={faPowerOff}
          title={t('userselector.quit', 'Quit')}
        />
      </div>
      <span>{t('userselector.quit', 'Quit')}</span>
    </button>
  )
}
