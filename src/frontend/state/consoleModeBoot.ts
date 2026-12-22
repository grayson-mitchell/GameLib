/**
 * "Start in console mode": the saved setting is consumed exactly once, at boot.
 *
 * Its only consumer used to be Electron's `src/backend/main.ts` (removed by
 * `5643c75838`), so after the shell cutover the setting persisted and was ignored.
 * Only the value read at boot counts: turning the setting on or off during a
 * session never changes the current view, and a boot on any route other than the
 * default landing route (a reload inside Settings, a game page) stays where it is.
 */

/** The router's default landing route (the index child of `/` in `App.tsx`). */
const DEFAULT_LANDING_PATHS: readonly string[] = ['/', '']

/** The pure rule: start in console only on the default landing route. */
export function shouldStartInConsole({
  setting,
  pathname
}: {
  setting: boolean
  pathname: string
}): boolean {
  return setting === true && DEFAULT_LANDING_PATHS.includes(pathname)
}

/** Reads the saved setting once. Anything but a literal `true` is off. */
export async function readStartInConsoleMode(): Promise<boolean> {
  const settings = await window.api.requestAppSettings()
  return settings?.startInConsoleMode === true
}

let ranOnce = false

/**
 * Reads the setting a single time and, when the rule says so, replaces the landing
 * entry with `/console`. The pathname is read AFTER the read resolves, so a user who
 * navigated while the read was in flight is left where they are. Every later call is
 * a no-op, so a toggle in Settings can never reach it. A failed read leaves the view
 * as it is (the setting defaults to off).
 */
export async function startInConsoleOnce(
  read: () => Promise<boolean>,
  getPathname: () => string,
  navigate: (to: string, options: { replace: boolean }) => void
): Promise<void> {
  if (ranOnce) return
  ranOnce = true
  let setting: boolean
  try {
    setting = await read()
  } catch {
    return
  }
  if (shouldStartInConsole({ setting, pathname: getPathname() })) {
    navigate('/console', { replace: true })
  }
}

/** @public Test-only: lets a test prove the once-guard. */
export function __resetConsoleModeBootForTests(): void {
  ranOnce = false
}
