import type { GameInfo, InstallInfoFailure } from 'common/types'
import type { GogInstallInfo } from 'common/types/gog'
import { isInstallInfoFailure, readInstallInfo } from 'frontend/helpers'
import { useEffect, useRef, useState } from 'react'

/**
 * The install details of an installed GOG game, as one beta channel has them.
 * Undefined until the first read answers.
 *
 * An answer that was overtaken by another read is dropped, and a failed read
 * reports only when nothing has loaded yet, with its cause where GameLib knows
 * one.
 */
export function useGogInstallInfo(
  gameInfo: GameInfo,
  branch: string | undefined,
  onLoadFailed: (cause?: InstallInfoFailure['failure']) => void,
  /** A change reads the details again (the stored channel password). */
  rereadOn?: string
): GogInstallInfo | undefined {
  const [gameInstallInfo, setGameInstallInfo] = useState<GogInstallInfo>()
  const loadedRef = useRef(false)

  useEffect(() => {
    let superseded = false
    async function get() {
      let installInfo: GogInstallInfo | null = null
      let cause: InstallInfoFailure['failure'] | undefined
      try {
        const answer = await readInstallInfo(
          gameInfo.app_name,
          'gog',
          gameInfo.install.platform || 'windows',
          undefined,
          branch || gameInfo.install.branch
        )
        if (isInstallInfoFailure(answer)) cause = answer.failure
        else installInfo = answer as GogInstallInfo | null
      } catch (error) {
        console.error(error)
        window.api.logError(String(error))
      }
      if (superseded) return
      if (!installInfo) {
        // A loaded form stays: this read was only for another branch.
        if (!loadedRef.current) onLoadFailed(cause)
        return
      }
      loadedRef.current = true
      setGameInstallInfo(installInfo)
    }
    void get()
    return () => {
      superseded = true
    }
  }, [branch, rereadOn])

  return gameInstallInfo
}
