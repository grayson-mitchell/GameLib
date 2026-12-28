import type { GameInfo, InstallInfo } from 'common/types'
import type { BuildItem } from 'common/types/gog'
import { isStore } from 'common/storeCapabilities'

/** The builds of one beta channel, newest first. No channel means the default. */
export function buildsOfBranch(
  builds: BuildItem[],
  branch: string | null | undefined
): BuildItem[] {
  const wanted = branch || null
  return builds
    .filter((build) => build.branch === wanted)
    .sort(
      (a, b) =>
        new Date(b.date_published).getTime() -
        new Date(a.date_published).getTime()
    )
}

export interface GogVersionChoice {
  /** A version can be chosen. Not for a Linux build. */
  canChange: boolean
}

/**
 * quick 261229-c3f: what an installed game offers about its version. Null for
 * every store but GOG, the only one that can keep a game at a version. A GOG
 * Linux build has no choice either: its update always takes GOG's current
 * installer.
 */
export function gogVersionChoice(
  gameInfo: GameInfo,
  _installInfo: InstallInfo | null
): GogVersionChoice | null {
  if (!isStore(gameInfo, 'gog')) return null

  return { canChange: gameInfo.install.platform !== 'linux' }
}
