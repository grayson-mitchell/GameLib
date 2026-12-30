/**
 * Pure helpers for the Download Manager "Managed by Steam" section
 * (debug/steam-dl-missing-in-downloads). Kept free of React and `window` so
 * they are unit-testable in this no-jsdom jest project.
 *
 * A steam://install hand-off finishes its DownloadManager queue element the
 * moment the hand-off is dispatched, so the Downloads queue never sees it.
 * The ACF poller keeps the game's library status at 'installing' for the life
 * of the download and flags it `managedBySteam`; that flag is the only thing
 * that distinguishes it from a GameLib-driven install, which has a queue row.
 * An update handed to Steam is the same case (quick 261231-gjo): its queue
 * element ends at the hand-off while the poll keeps the status at 'updating'
 * and the flag.
 *
 * An update the Steam client runs by itself has no status at all: it comes from
 * the `steamClientUpdates` snapshot and its row is `watched`.
 */
import type { GameStatus } from 'common/types'
import type { SteamClientUpdate } from 'common/types/steam'
import { hasCapability } from 'common/storeCapabilities'

/** A row of the section: from a game status, or an update Steam runs by itself. */
export type SteamManagedRow =
  | { appName: string; watched: false }
  | { appName: string; watched: true; percent: number; bytes?: string }

/**
 * The installs and updates handed to Steam, in library-status order, then the
 * watched updates. An app is listed once, and never as watched while GameLib's
 * queue holds it.
 */
export function steamManagedRows(
  libraryStatus: GameStatus[],
  watched: SteamClientUpdate[] = [],
  queuedAppNames: string[] = []
): SteamManagedRow[] {
  const handedOver: SteamManagedRow[] = libraryStatus
    .filter(
      (entry) =>
        hasCapability(entry.runner, 'installManagedExternally') &&
        (entry.status === 'installing' || entry.status === 'updating') &&
        entry.managedBySteam === true
    )
    .map((entry) => ({ appName: entry.appName, watched: false }))
  const taken = new Set([
    ...handedOver.map((row) => row.appName),
    ...queuedAppNames
  ])
  return handedOver.concat(
    watched
      .filter((update) => !taken.has(update.appName))
      .map((update) => ({ ...update, watched: true }))
  )
}

/** Percent clamped to a whole 0..100, 0 when no progress has arrived yet. */
export function steamManagedPercent(percent: number | undefined): number {
  if (typeof percent !== 'number' || !Number.isFinite(percent)) return 0
  return Math.min(100, Math.max(0, Math.round(percent)))
}
