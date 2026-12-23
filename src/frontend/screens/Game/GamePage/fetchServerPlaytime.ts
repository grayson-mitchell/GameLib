import type { Runner } from 'common/types'

/**
 * The total a store's servers hold for a title (`getPlaytimeFromRunner`), or `undefined` when there is none to ask for or the ask failed.
 *
 * Two things the footer's effect used to leave to chance (debug/epic-at-boot, the 2026-12-11 empty-app-name todo): a nameless entry is
 * never sent (the native channel refuses an empty `appName`, `too_small`, which surfaced as an unhandled rejection at every boot), and a
 * rejection is logged and swallowed, because a play-time line is decoration and must not become an unhandled rejection.
 */
export async function fetchServerPlaytime(
  runner: Runner,
  appName: string
): Promise<number | undefined> {
  if (!appName) return undefined
  try {
    return await window.api.fetchPlaytimeFromServer(runner, appName)
  } catch (error) {
    window.api.logError(
      `getPlaytimeFromRunner failed for ${runner} ${appName}: ${String(error)}`
    )
    return undefined
  }
}
