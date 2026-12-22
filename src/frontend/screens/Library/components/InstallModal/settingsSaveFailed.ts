import type { TFunction } from 'i18next'
import type { DialogModalOptions } from 'frontend/types'

/**
 * What the user is told when an install flow's settings save is refused or
 * fails. The flow stops there: nothing installs or runs on settings that were
 * not stored.
 */
export function settingsSaveFailedMessage(
  title: string,
  tGamelib: TFunction
): string {
  return tGamelib(
    'gamelib:installFlows.settingsSaveFailedMessage',
    "GameLib couldn't save the settings for {{title}}, so it did not continue. Try again. The log has the details.",
    { title }
  )
}

export function settingsSaveFailedDialog(
  title: string,
  tGamelib: TFunction
): DialogModalOptions {
  return {
    showDialog: true,
    type: 'ERROR',
    title: tGamelib(
      'gamelib:installFlows.settingsSaveFailedTitle',
      'Settings not saved'
    ),
    message: settingsSaveFailedMessage(title, tGamelib)
  }
}
