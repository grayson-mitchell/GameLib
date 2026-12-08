import { z } from 'zod'
import {
  legendaryLibraryChanged,
  sidecarInternalSendArgs
} from 'common/types/ipc/sidecarInternal'
import { RUST_LEGENDARY_LIBRARY_SNAPSHOT } from 'common/types/sidecarTransport'
import { logInfo, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/**
 * The sidecar's Epic library is a read-only mirror of Rust's owner (`gamelib-legendary` `mirror.rs`, Phase 91.1, D-23, D-26,
 * RESEARCH Pattern 6). Rust is the one writer: it owns the account set, the library entries and the installed map, and bumps one
 * `rev` per change. This class holds what Rust answered or was told, so a synchronous reader stays synchronous. Nothing reads it
 * in place of the TS library state yet (91.2 cuts the readers over).
 *
 * Three things write it, and they are its whole write surface (it has no `set`, `delete` or `clear`):
 *
 * - `applyFrame`, from the one `legendaryLibraryChanged` listener (the owner queues one frame per `rev` bump);
 * - `applySnapshot`, from the boot pull (`legendary_library_snapshot`);
 * - `applyReply`, from a write op's reply, which carries the `rev` and the entry the op produced.
 *
 * A frame and a reply cross on the pipe (the frame goes out on stdin, the reply on stdout), so either can land first. Each app
 * keeps the `rev` it was last written at (a removal keeps its `rev` as a tombstone), and a change that is not newer than that is
 * dropped: an entry never regresses, and an older upsert cannot resurrect a removed one. A `full` frame and a snapshot are the whole
 * picture at their `rev`: they replace every entry that is older, in the order Rust lists them (the library's order is part of the
 * answer, and Rust sends a full frame when an incremental one could not say it moved), and raise the floor under which nothing is
 * accepted. A non-full frame is always the previous `rev` + 1; a full frame may repeat the last `rev` (a resend on READY).
 *
 * A plain object over Maps: no timer, no handle and nothing at load (the sidecar exit contract).
 */

/** One `legendaryLibraryChanged` frame, as validated off the wire. */
type LegendaryLibraryFrame = z.infer<typeof legendaryLibraryChanged>

/** A library entry as the frame carries it. */
type MirrorGame = LegendaryLibraryFrame['games'][number]

/** An installed entry's `installed.json` object, cut to the keys legendary writes. */
type MirrorInstalledInfo = LegendaryLibraryFrame['installed'][number]['info']

/**
 * The answer to `legendary_library_snapshot` (`gamelib-legendary` `LegendarySnapshot::to_value`): the frame's own member schemas, so
 * the two cannot drift, but strict and with `allGames` required (a snapshot is the whole picture, so it always names the set).
 */
const legendaryLibrarySnapshotReply = legendaryLibraryChanged
  .pick({ rev: true, games: true, installed: true })
  .extend({ allGames: legendaryLibraryChanged.shape.allGames.unwrap() })
  .strict()

type LegendaryLibrarySnapshot = z.infer<typeof legendaryLibrarySnapshotReply>

/** What a write op's reply carries for one app: `undefined` leaves a half alone, `null` removes it. */
interface LegendaryLibraryReply {
  appName: string
  game?: MirrorGame | null
  installed?: MirrorInstalledInfo | null
}

/** The rev a thing that was never written by Rust sits at: below every real rev (the owner starts at 0). */
const UNWRITTEN = -1

/**
 * One value per app name with the rev it was written at. A removal keeps its rev (a tombstone), and a floor holds the rev of the last
 * whole picture: nothing at or below it is accepted for an app that picture did not list.
 */
class VersionedSlots<V> {
  readonly values = new Map<string, V>()
  private readonly revs = new Map<string, number>()
  private floor = UNWRITTEN

  /** The rev a change to `id` must beat. */
  private effective(id: string): number {
    return Math.max(this.revs.get(id) ?? UNWRITTEN, this.floor)
  }

  /** Writes `value` (`null` removes) when `rev` is newer than what `id` holds. */
  apply(rev: number, id: string, value: V | null): void {
    if (rev <= this.effective(id)) return
    this.revs.set(id, rev)
    if (value === null) this.values.delete(id)
    else this.values.set(id, value)
  }

  /**
   * The whole picture at `rev`: `entries` are every value Rust holds, in its order. An entry written after `rev` stays (the listed
   * one keeps its newer value; one not listed stays at the end); every other older one goes. A picture older than the floor is
   * dropped whole.
   */
  replace(rev: number, entries: ReadonlyArray<readonly [string, V]>): void {
    if (rev < this.floor) return
    const next = new Map<string, V>()
    const listed = new Set<string>()
    for (const [id, value] of entries) {
      listed.add(id)
      // A repeat of the same rev carries the same value, so `>=` is safe and lets a resend refill a hole.
      if (rev >= (this.revs.get(id) ?? UNWRITTEN)) {
        this.revs.set(id, rev)
        next.set(id, value)
      } else {
        const newer = this.values.get(id)
        if (newer !== undefined) next.set(id, newer)
      }
    }
    for (const [id, value] of this.values) {
      if (!listed.has(id) && (this.revs.get(id) ?? UNWRITTEN) >= rev) {
        next.set(id, value)
      }
    }
    this.values.clear()
    for (const [id, value] of next) this.values.set(id, value)
    this.floor = Math.max(this.floor, rev)
    // A tombstone at or under the floor says nothing the floor does not.
    for (const [id, at] of [...this.revs]) {
      if (at <= this.floor && !this.values.has(id)) this.revs.delete(id)
    }
  }
}

export class LegendaryLibraryMirror {
  private readonly gameSlots = new VersionedSlots<MirrorGame>()
  private readonly installedSlots = new VersionedSlots<MirrorInstalledInfo>()
  private accountSet: ReadonlySet<string> = new Set()
  private accountSetRev = UNWRITTEN
  private newestRev = UNWRITTEN

  // ---- the read surface -----------------------------------------------------------------------------------------

  /** The highest `rev` this mirror has taken a change from, or -1 when Rust has told it nothing. */
  get rev(): number {
    return this.newestRev
  }
  /** Every app name found in the account's metadata folder (`LibraryState.all_games`). */
  allGames(): ReadonlySet<string> {
    return this.accountSet
  }
  getGame(appName: string): MirrorGame | undefined {
    return this.gameSlots.values.get(appName)
  }
  getInstalled(appName: string): MirrorInstalledInfo | undefined {
    return this.installedSlots.values.get(appName)
  }
  /** The library entries, in Rust's order. */
  games(): MirrorGame[] {
    return [...this.gameSlots.values.values()]
  }
  /** The installed entries as `[appName, info]`, in Rust's order. */
  installed(): Array<[string, MirrorInstalledInfo]> {
    return [...this.installedSlots.values.entries()]
  }

  // ---- the writers ----------------------------------------------------------------------------------------------

  /** One `legendaryLibraryChanged` frame. A change that is not newer than what the mirror holds is dropped. */
  applyFrame(frame: LegendaryLibraryFrame): void {
    const { rev, full } = frame
    this.noteRev(rev)
    if (full) {
      this.gameSlots.replace(
        rev,
        frame.games.map((g) => [g.app_name, g] as const)
      )
      this.installedSlots.replace(
        rev,
        frame.installed.map((i) => [i.appName, i.info] as const)
      )
    } else {
      for (const game of frame.games) {
        this.gameSlots.apply(rev, game.app_name, game)
      }
      for (const appName of frame.removedGames) {
        this.gameSlots.apply(rev, appName, null)
      }
      for (const entry of frame.installed) {
        this.installedSlots.apply(rev, entry.appName, entry.info)
      }
      for (const appName of frame.removedInstalled) {
        this.installedSlots.apply(rev, appName, null)
      }
    }
    // A full frame always carries the set; an incremental one carries it when it moved. The set is sent whole.
    if (frame.allGames !== undefined)
      this.setAllGames(rev, full, frame.allGames)
  }

  /** The boot pull: the whole picture at the snapshot's rev. Frames that arrived first and are newer win. */
  applySnapshot(snapshot: LegendaryLibrarySnapshot): void {
    const { rev } = snapshot
    this.noteRev(rev)
    this.gameSlots.replace(
      rev,
      snapshot.games.map((g) => [g.app_name, g] as const)
    )
    this.installedSlots.replace(
      rev,
      snapshot.installed.map((i) => [i.appName, i.info] as const)
    )
    this.setAllGames(rev, true, snapshot.allGames)
  }

  /** A write op's reply: the rev the op queued its frame at and what it produced for `appName` (`null` when it removed it). */
  applyReply(rev: number, change: LegendaryLibraryReply): void {
    this.noteRev(rev)
    if (change.game !== undefined) {
      this.gameSlots.apply(rev, change.appName, change.game)
    }
    if (change.installed !== undefined) {
      this.installedSlots.apply(rev, change.appName, change.installed)
    }
  }

  private noteRev(rev: number): void {
    if (rev > this.newestRev) this.newestRev = rev
  }

  private setAllGames(
    rev: number,
    whole: boolean,
    names: readonly string[]
  ): void {
    if (whole ? rev < this.accountSetRev : rev <= this.accountSetRev) return
    this.accountSetRev = rev
    this.accountSet = new Set(names)
  }
}

/**
 * Wires Rust's `legendaryLibraryChanged` frame into the mirror. The frame is shell-originated (not in the renderer allow-list) and is
 * validated again here with the strict schema, so a malformed one is dropped, not applied. One call from `handlers.ts`; it creates no
 * timer or handle. `mirror` is read per frame: the runtime is built at boot, after the handlers are registered.
 */
export function registerLegendaryLibraryMirror(
  ipc: Pick<IpcRegistry, 'on'>,
  mirror: () => LegendaryLibraryMirror
): void {
  ipc.on('legendaryLibraryChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed =
      sidecarInternalSendArgs.legendaryLibraryChanged.safeParse(args)
    if (!parsed.success) return
    mirror().applyFrame(parsed.data[0])
  })
}

/** The most the boot pull may wait for Rust's answer. */
export const LEGENDARY_LIBRARY_PULL_BOUND_MS = 5000

/**
 * The boot pull (D-23): one `legendary_library_snapshot` call raced against a bound. On a timeout, an error or an answer that is not
 * a snapshot the mirror stays empty (the next frame fills it) and one line is logged, the kind only. The timer is cleared when the
 * race settles and is unref'd, so it never holds the sidecar's exit. Never rejects.
 */
export async function hydrateLegendaryLibraryMirror(
  host: Pick<RustInvokeDeps, 'requestRustInvoke'>,
  mirror: LegendaryLibraryMirror,
  { timeoutMs = LEGENDARY_LIBRARY_PULL_BOUND_MS }: { timeoutMs?: number } = {}
): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const bound = new Promise<'timeout'>((resolve) => {
    timer = setTimeout(() => resolve('timeout'), timeoutMs)
    timer.unref?.()
  })
  try {
    const pull = Promise.resolve()
      .then(() => host.requestRustInvoke(RUST_LEGENDARY_LIBRARY_SNAPSHOT, []))
      .then(
        (value): { value: unknown } => ({ value }),
        (): 'error' => 'error'
      )
    const answer = await Promise.race([pull, bound])
    if (answer === 'timeout' || answer === 'error') {
      logInfo(
        `legendary library mirror: snapshot ${answer}`,
        LogPrefix.Legendary
      )
      return
    }
    const parsed = legendaryLibrarySnapshotReply.safeParse(answer.value)
    if (!parsed.success) {
      logInfo(
        'legendary library mirror: snapshot malformed',
        LogPrefix.Legendary
      )
      return
    }
    mirror.applySnapshot(parsed.data)
  } finally {
    if (timer !== undefined) clearTimeout(timer)
  }
}
