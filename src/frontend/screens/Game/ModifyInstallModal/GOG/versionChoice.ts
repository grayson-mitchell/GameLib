import type { GameInfo, InstallInfo } from 'common/types'
import type { BuildItem, GogInstallInfo } from 'common/types/gog'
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
  /** The dialog has something to offer. For a Linux build only the unpinning. */
  canChange: boolean
  /** The game is kept at its installed version. */
  pinned: boolean
  /** Pinned, and behind the newest build of the installed channel. */
  older: boolean
}

/**
 * quick 261229-c3f: what an installed game offers about its version. Null for
 * every store but GOG, the only one that can keep a game at a version. A GOG
 * Linux build has no choice either: its update always takes GOG's current
 * installer.
 */
export function gogVersionChoice(
  gameInfo: GameInfo,
  installInfo: InstallInfo | null
): GogVersionChoice | null {
  if (!isStore(gameInfo, 'gog')) return null

  const { platform, pinnedVersion, buildId, branch } = gameInfo.install
  const pinned = !!pinnedVersion
  const builds = (installInfo as GogInstallInfo | null)?.manifest?.builds
  const newest = buildsOfBranch(builds || [], branch)[0]?.build_id

  return {
    canChange: platform !== 'linux' || pinned,
    pinned,
    // An unread list means not older.
    older: pinned && !!buildId && !!newest && newest !== buildId
  }
}
