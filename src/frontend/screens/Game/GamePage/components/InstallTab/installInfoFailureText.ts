import type { TFunction } from 'i18next'
import type { InstallInfoFailure } from 'common/types'

/**
 * Quick 261231-dm2: the one place that picks what a screen says when the
 * install details could not be read. `cause` is undefined when GameLib knows of
 * none. One literal `t()` call per text, so the key parser and the
 * hard-coded-string gate see each key beside its default.
 */
export function installInfoFailureText(
  cause: InstallInfoFailure['failure'] | undefined,
  t: TFunction
): string {
  if (cause === 'certificate') {
    return t(
      'gamelib:gamepage.installTab.failure.installInfoCertificate',
      "Couldn't load the install details: the store's security certificate was rejected. Check that this computer's date and time are right."
    )
  }
  return t(
    'gamelib:gamepage.installTab.failure.installInfo',
    "Couldn't load the install details. Details are in the log."
  )
}
