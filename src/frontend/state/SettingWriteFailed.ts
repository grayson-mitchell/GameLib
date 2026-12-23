/**
 * What the app does when the shell says a settings write did not reach disk
 * (`settingWriteFailed`), whichever screen sent it.
 */
import { t } from 'i18next'
import { isValidFocusRowSelection } from 'common/focusRowMigration'
import type { AppSettings } from 'common/types'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import { isLaunchWithoutSteamWritePending } from './launchWithoutSteamSetting'
import useSettingsState from './settingsState'
import useUiState from './uiState'

// One dialog however many writes fail: a second request updates it in place.
const DIALOG_ID = 'setting-write-failed'

type Restore = (stored: Partial<AppSettings>) => void

// The global settings the app keeps its own copy of. After a failed write that copy holds the
// unsaved value, so the stored one is put back. `dismissedSignInNotices` is left alone on
// purpose: the user hid that banner, and putting it back would make the automatic re-arm write
// again and fail again. The defaults are `readInitialSettings`'s. Never `handleFocusRow`: it
// writes.
const RESTORE = new Map<string, Restore>([
  [
    'focusRow',
    ({ focusRow }) =>
      useSettingsState.setState({
        focusRow: isValidFocusRowSelection(focusRow) ? focusRow : null
      })
  ],
  [
    'hideChangelogsOnStartup',
    (stored) =>
      useSettingsState
        .getState()
        .setHideChangelogsOnStartup(stored.hideChangelogsOnStartup || false)
  ],
  [
    'experimentalFeatures',
    (stored) =>
      useSettingsState.getState().handleExperimentalFeatures({
        cometSupport: true,
        ...(stored.experimentalFeatures || {})
      })
  ],
  [
    'framelessWindow',
    (stored) => window.api.applyFrameless(Boolean(stored.framelessWindow))
  ]
])

// Rust answers the read only after the writes already sent, so it is what is on disk.
function restoreStored(key: string): void {
  const restore = RESTORE.get(key)
  if (!restore) return
  window.api
    .requestAppSettings()
    .then(restore)
    .catch((error) =>
      window.api.logError(
        `restoring a setting after a failed write failed: ${String(error)}`
      )
    )
}

// Standalone so tests can simulate the push. The payload only picks between two
// fixed texts; neither the app name nor the key is ever shown.
export const handleSettingWriteFailedSignal = (
  _e: IpcRendererEvent,
  payload: unknown
): void => {
  if (!payload || typeof payload !== 'object') return
  const { appName, key } = payload as Record<string, unknown>
  if (typeof appName !== 'string' || typeof key !== 'string') return
  // That writer reports its own failure (exit dialog, took-over notice, Undo).
  if (
    key === 'launchWithoutSteam' &&
    isLaunchWithoutSteamWritePending(appName)
  ) {
    return
  }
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
  if (appName === 'default') restoreStored(key)
}
