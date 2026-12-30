import { useCallback, useEffect, useRef, useState } from 'react'
import type { GameInfo } from 'common/types'
import type { SteamInstallCopy } from 'common/types/steam'
import { parseSteamInstalls } from './steamInstalls'

export interface SteamInstalls {
  /** The installs of the game on screen; `[]` while unknown. */
  installs: SteamInstallCopy[]
  /** Asks again and answers the fresh list; `[]` when it cannot be read. */
  refresh: () => Promise<SteamInstallCopy[]>
}

/**
 * quick 261230-l5r: the Steam installs of a title, for the "Remove all Steam
 * installs" button. It asks after the page has rendered, so the query never
 * holds it up: at mount, when the install path changes and when a long action of
 * the game ends (`busy` goes back to false). Callers ask again themselves before
 * they show the list and after they remove something.
 */
export function useSteamInstalls(
  gameInfo: GameInfo,
  { enabled, busy }: { enabled: boolean; busy: boolean }
): SteamInstalls {
  const appName = gameInfo.app_name
  const installPath = gameInfo.install?.install_path
  // Kept with the game it answers for, so it never shows on another one.
  const [answer, setAnswer] = useState<{
    appName: string
    installs: SteamInstallCopy[]
  }>()
  // Only the newest question's answer is kept.
  const newest = useRef(0)

  const refresh = useCallback(async () => {
    const question = ++newest.current
    let installs: SteamInstallCopy[] = []
    try {
      installs = parseSteamInstalls(
        await window.api.getSteamInstallCopies(appName)
      )
    } catch {
      installs = []
    }
    if (question === newest.current) setAnswer({ appName, installs })
    return installs
  }, [appName])

  useEffect(() => {
    if (!enabled || busy) return
    void refresh()
  }, [enabled, busy, installPath, refresh])

  return {
    installs: enabled && answer?.appName === appName ? answer.installs : [],
    refresh
  }
}
