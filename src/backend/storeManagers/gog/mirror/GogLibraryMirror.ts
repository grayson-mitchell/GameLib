import type { z } from 'zod'
import {
  gogLibrarySnapshotReply,
  type gogLibraryChanged
} from 'common/types/ipc/sidecarInternal'
import { logInfo, LogPrefix } from 'backend/logger'

/**
 * The sidecar's GOG library is a read-only mirror of Rust's owner (`gamelib-gog` `mirror.rs`, Phase 92, D-14, RESEARCH Headline
 * 5). Rust is the one writer: it owns the library entries, the installed map and the set of installed games whose folder is
 * missing, and bumps one `rev` per change. This class holds what Rust answered or was told, so a synchronous reader stays
 * synchronous. Nothing reads it in place of the TS library state yet (92.1-10 cuts the readers over).
 *
 * Two things write it, and they are its whole write surface (it has no `set`, `delete` or `clear`, and imports no store):
 *
 * - `applyFrame`, from the one `gogLibraryChanged` listener (the owner queues one frame per `rev` bump, in `rev` order);
 * - `applySnapshot`, from the boot pull (`gog_library_snapshot`).
 *
 * The library has one `rev`, so ordering is whole-frame, not per app. A delta frame (`full: false`) is applied only when its
 * `rev` is newer than the mirror's: a frame at or below it is `stale` and changes nothing. A `full` frame is the whole picture
 * and always wins: the frames travel one pipe in the order Rust queued them, so a full frame is never older than what is held,
 * and a resend on READY repeats the last `rev`. The boot snapshot answers on another stream, so it can overtake frames: it
 * replaces the state only when its `rev` is not below the mirror's.
 *
 * A plain object over Maps: no timer, no handle and nothing at load (the sidecar exit contract).
 */

/** One `gogLibraryChanged` frame, as validated off the wire. */
type GogLibraryFrame = z.infer<typeof gogLibraryChanged>

/** The answer to `gog_library_snapshot`, as validated by the boot pull. */
type GogLibrarySnapshot = z.infer<typeof gogLibrarySnapshotReply>

/** A library entry as the frame carries it: `GogGameInfo` as a read answers it, installed overlay included. */
export type GogMirrorGame = GogLibraryFrame['games'][number]

/** An installed entry's whole `installed.json` object. */
export type GogMirrorInstalledInfo =
  GogLibraryFrame['installed'][number]['info']

/** What `applyFrame` and `applySnapshot` did: `stale` means the mirror already holds something newer. */
export type GogMirrorApplied = 'applied' | 'stale'

/** The rev of a mirror Rust has told nothing: below every real rev (the owner starts at 0). */
const UNWRITTEN = -1

export class GogLibraryMirror {
  private gameMap = new Map<string, GogMirrorGame>()
  private installedMap = new Map<string, GogMirrorInstalledInfo>()
  private missing: readonly string[] = []
  private newestRev = UNWRITTEN

  // ---- the read surface -----------------------------------------------------------------------------------------

  /** The `rev` of the last change this mirror took, or -1 when Rust has told it nothing. */
  rev(): number {
    return this.newestRev
  }
  getGame(appName: string): GogMirrorGame | undefined {
    return this.gameMap.get(appName)
  }
  getInstalled(appName: string): GogMirrorInstalledInfo | undefined {
    return this.installedMap.get(appName)
  }
  /** The library entries, in Rust's order. */
  games(): GogMirrorGame[] {
    return [...this.gameMap.values()]
  }
  /** The installed entries as `{ appName, info }`, in Rust's order. */
  installed(): Array<{ appName: string; info: GogMirrorInstalledInfo }> {
    return [...this.installedMap].map(([appName, info]) => ({ appName, info }))
  }
  /** The app names of the installed games whose install folder is not on disk (D-09), the whole set. */
  missingInstallFolders(): string[] {
    return [...this.missing]
  }

  // ---- the writers ----------------------------------------------------------------------------------------------

  /** One `gogLibraryChanged` frame. A delta that is not newer than what the mirror holds is `stale` and changes nothing. */
  applyFrame(frame: GogLibraryFrame): GogMirrorApplied {
    if (frame.full) {
      this.replaceAll(
        frame.rev,
        frame.games,
        frame.installed,
        frame.missingInstallFolders ?? []
      )
      return 'applied'
    }
    if (frame.rev <= this.newestRev) return 'stale'
    for (const game of frame.games) this.gameMap.set(game.app_name, game)
    for (const appName of frame.removedGames) this.gameMap.delete(appName)
    for (const entry of frame.installed) {
      this.installedMap.set(entry.appName, entry.info)
    }
    for (const appName of frame.removedInstalled) {
      this.installedMap.delete(appName)
    }
    if (frame.missingInstallFolders !== undefined) {
      this.missing = [...frame.missingInstallFolders]
    }
    this.newestRev = frame.rev
    return 'applied'
  }

  /** The boot pull: the whole picture at the snapshot's rev. A mirror that already holds a newer rev keeps it. */
  applySnapshot(snapshot: GogLibrarySnapshot): GogMirrorApplied {
    if (snapshot.rev < this.newestRev) return 'stale'
    this.replaceAll(
      snapshot.rev,
      snapshot.games,
      snapshot.installed,
      snapshot.missingInstallFolders
    )
    return 'applied'
  }

  /** The whole picture at `rev`: the maps are rebuilt in the order Rust lists the entries. */
  private replaceAll(
    rev: number,
    games: readonly GogMirrorGame[],
    installed: ReadonlyArray<{ appName: string; info: GogMirrorInstalledInfo }>,
    missingInstallFolders: readonly string[]
  ): void {
    this.gameMap = new Map(games.map((g) => [g.app_name, g] as const))
    this.installedMap = new Map(installed.map((i) => [i.appName, i.info]))
    this.missing = [...missingInstallFolders]
    this.newestRev = rev
  }
}

/** The most the boot pull may wait for Rust's answer. */
export const GOG_LIBRARY_PULL_BOUND_MS = 5000

/**
 * The boot pull (D-14): one `gog_library_snapshot` call (`pull`, the `gogLibrarySnapshot` shim bound to the host) raced against a
 * bound. On a timeout, an error or an answer that is not a snapshot the mirror stays empty (the shell sends a full frame when the
 * sidecar says READY, so the next frame fills it) and one fixed line is logged, the kind only. The timer is cleared when the race
 * settles and is unref'd, so it never holds the sidecar's exit. Never rejects.
 */
export async function hydrateGogLibraryMirror(
  pull: () => Promise<unknown>,
  mirror: GogLibraryMirror,
  boundMs: number = GOG_LIBRARY_PULL_BOUND_MS
): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const bound = new Promise<'timeout'>((resolve) => {
    timer = setTimeout(() => resolve('timeout'), boundMs)
    timer.unref?.()
  })
  try {
    const answered = Promise.resolve()
      .then(pull)
      .then(
        (value): { value: unknown } => ({ value }),
        (): 'error' => 'error'
      )
    const answer = await Promise.race([answered, bound])
    if (answer === 'timeout' || answer === 'error') {
      logInfo(`gog library mirror: snapshot ${answer}`, LogPrefix.Gog)
      return
    }
    const parsed = gogLibrarySnapshotReply.safeParse(answer.value)
    if (!parsed.success) {
      logInfo('gog library mirror: snapshot malformed', LogPrefix.Gog)
      return
    }
    mirror.applySnapshot(parsed.data)
  } finally {
    if (timer !== undefined) clearTimeout(timer)
  }
}
