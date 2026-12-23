/**
 * What the app does when the shell says a settings write did not reach disk
 * (`settingWriteFailed`), whichever screen sent it.
 */
import { t } from 'i18next'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import useUiState from './uiState'

// One dialog however many writes fail: a second request updates it in place.
const DIALOG_ID = 'setting-write-failed'

// Standalone so tests can simulate the push. The payload only picks between two
// fixed texts; neither the app name nor the key is ever shown.
export const handleSettingWriteFailedSignal = (
  _e: IpcRendererEvent,
  payload: unknown
): void => {
  if (!payload || typeof payload !== 'object') return
  const { appName, key } = payload as Record<string, unknown>
  if (typeof appName !== 'string' || typeof key !== 'string') return
  useUiState.getState().showDialogModal({
    dialogId: DIALOG_ID,
    showDialog: true,
    type: 'ERROR',
    title: t(
      'gamelib:installFlows.settingsSaveFailedTitle',
      'Settings not saved'
    ),
    message:
      appName === 'default' && key === 'language'
        ? t(
            'gamelib:settings.writeFailed.languageMessage',
            "GameLib now uses the language you picked, but couldn't save it for notifications and some messages. Those stay in the previous language. To try again, pick another language and then this one. The log has the details."
          )
        : t(
            'gamelib:settings.writeFailed.message',
            "GameLib couldn't save a settings change, so it was not kept. Try again. The log has the details."
          ),
    buttons: [{ text: t('box.ok', 'OK') }]
  })
}
