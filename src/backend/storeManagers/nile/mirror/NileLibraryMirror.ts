import type { z } from 'zod'
import {
  nileLibrarySnapshotReply,
  type nileLibraryChanged
} from 'common/types/ipc/sidecarInternal'
import { logInfo, LogPrefix } from 'backend/logger'

/**
 * The sidecar's Amazon library is a read-only mirror of Rust's owner (`gamelib-nile` `mirror.rs`, Phase 92.2, 92.2-17; Phase 92.3,
 * D-14). Rust is the one writer: it owns the library entries and the installed map, and bumps one `rev` per change that moved
 * something. This class holds what Rust answered or was told, so a synchronous reader (the thin router, 92.3-09) stays synchronous.
 * The renderer does not read it: the stored `nile_library` list stays what the renderer reads (Decision A, assumption A1). Nothing
 * reads the mirror until the router is constructed (92.3-12).
 *
 * Two things write it, and they are its whole write surface (it has no `set`, `delete` or `clear`, and imports no store):
 *
 * - `applyFrame`, from the one `nileLibraryChanged` listener (the owner queues one frame per `rev` bump, in `rev` order);
 * - `applySnapshot`, from the boot pull (`nile_library_snapshot`).
 *
 * Ordering is whole-frame, not per app, because the library has one `rev`. A `full` frame is the whole picture and always wins: the
 * frames travel one pipe in the order Rust queued them, so a full frame is never older than what is held, and a resend on READY
 * repeats the last `rev`. An `entries` or `removed` frame is applied only when its `rev` is newer than the mirror's; one at or below
 * it is `stale` and changes nothing. In an applied delta the `removed` app names (installed records that went) drop first and the
 * `entries` and `installed` of the same frame apply after, so a frame that drops and re-adds an installed record ends with it. The boot
 * snapshot answers on another stream, so it can overtake frames: it replaces the state only when its `rev` is not below the mirror's.
 *
 * A plain object over Maps: no timer, no handle and nothing at load (the sidecar exit contract).
 */

/** One `nileLibraryChanged` frame, as validated off the wire. */
type NileLibraryFrame = z.infer<typeof nileLibraryChanged>

/** The answer to `nile_library_snapshot`, as validated by the boot pull. */
type NileLibrarySnapshot = z.infer<typeof nileLibrarySnapshotReply>

/** A library entry as the frame carries it: `NileGameInfo` as a read answers it, installed overlay included. */
export type NileMirrorGame = NileLibraryFrame['entries'][number]

/** An installed record: nile's own `installed.json` object for the game. */
export type NileMirrorInstalledInfo =
  NileLibraryFrame['installed'][number]['info']

/** What `applyFrame` and `applySnapshot` did: `stale` means the mirror already holds something newer. */
export type NileMirrorApplied = 'applied' | 'stale'

/** The rev of a mirror Rust has told nothing: below every real rev (the owner starts at 0). */
const UNWRITTEN = -1

export class NileLibraryMirror {
  private gameMap = new Map<string, NileMirrorGame>()
  private installedMap = new Map<string, NileMirrorInstalledInfo>()
  private newestRev = UNWRITTEN

  // ---- the read surface -----------------------------------------------------------------------------------------

  /** The `rev` of the last change this mirror took, or -1 when Rust has told it nothing. */
  rev(): number {
    return this.newestRev
  }
  /** The library entry for an app name (Amazon's product ids, kept as strings). */
  game(appName: string): NileMirrorGame | undefined {
    return this.gameMap.get(appName)
  }
  /** The library entries, in Rust's order. */
  games(): NileMirrorGame[] {
    return [...this.gameMap.values()]
  }
  /** The installed record of one app name, or `undefined` when it is not installed. */
  installed(appName: string): NileMirrorInstalledInfo | undefined {
    return this.installedMap.get(appName)
  }
  /** The installed records as `{ appName, info }`, in Rust's order. */
  installedList(): Array<{ appName: string; info: NileMirrorInstalledInfo }> {
    return [...this.installedMap].map(([appName, info]) => ({ appName, info }))
  }

  // ---- the writers ----------------------------------------------------------------------------------------------

  /** One `nileLibraryChanged` frame. A delta that is not newer than what the mirror holds is `stale` and changes nothing. */
  applyFrame(frame: NileLibraryFrame): NileMirrorApplied {
    if (frame.kind === 'full') {
      this.replaceAll(frame.rev, frame.entries, frame.installed)
      return 'applied'
    }
    if (frame.rev <= this.newestRev) return 'stale'
    for (const appName of frame.removed) this.installedMap.delete(appName)
    for (const entry of frame.entries) this.gameMap.set(entry.app_name, entry)
    for (const record of frame.installed) {
      this.installedMap.set(record.appName, record.info)
    }
    this.newestRev = frame.rev
    return 'applied'
  }

  /** The boot pull: the whole picture at the snapshot's rev. A mirror that already holds a newer rev keeps it. */
  applySnapshot(snapshot: NileLibrarySnapshot): NileMirrorApplied {
    if (snapshot.rev < this.newestRev) return 'stale'
    this.replaceAll(snapshot.rev, snapshot.entries, snapshot.installed)
    return 'applied'
  }

  /** The whole picture at `rev`: the maps are rebuilt in the order Rust lists the entries. */
  private replaceAll(
    rev: number,
    entries: readonly NileMirrorGame[],
    installed: ReadonlyArray<{ appName: string; info: NileMirrorInstalledInfo }>
  ): void {
    this.gameMap = new Map(entries.map((g) => [g.app_name, g] as const))
    this.installedMap = new Map(installed.map((i) => [i.appName, i.info]))
    this.newestRev = rev
  }
}

/** The most the boot pull may wait for Rust's answer. */
const NILE_LIBRARY_PULL_BOUND_MS = 5000

/**
 * The boot pull (D-14): one `nile_library_snapshot` call (`pull`, the `nileLibrarySnapshot` shim bound to the host) raced against a
 * bound. On a timeout, an error or an answer that is not a snapshot the mirror stays empty (the shell sends a full frame when the
 * sidecar says READY, so the next frame fills it) and one fixed line is logged, the kind only. The timer is cleared when the race
 * settles and is unref'd, so it never holds the sidecar's exit. Never rejects.
 */
export async function hydrateNileLibraryMirror(
  pull: () => Promise<unknown>,
  mirror: NileLibraryMirror,
  boundMs: number = NILE_LIBRARY_PULL_BOUND_MS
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
      logInfo(`nile library mirror: snapshot ${answer}`, LogPrefix.Nile)
      return
    }
    const parsed = nileLibrarySnapshotReply.safeParse(answer.value)
    if (!parsed.success) {
      logInfo('nile library mirror: snapshot malformed', LogPrefix.Nile)
      return
    }
    mirror.applySnapshot(parsed.data)
  } finally {
    if (timer !== undefined) clearTimeout(timer)
  }
}
