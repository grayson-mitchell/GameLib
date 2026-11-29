import type { SteamGameInfo } from 'common/types/steam'
import {
  sidecarInternalSendArgs,
  steamLibrarySnapshotReply
} from 'common/types/ipc/sidecarInternal'
import { RUST_STEAMLIB_SNAPSHOT } from 'common/types/sidecarTransport'
import { logInfo, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import type { SteamUpdateState } from '../updateDetection'

/**
 * The sidecar's Steam library is a read-only mirror of Rust's owner (`gamelib-steamlib`, Phase 89, D-01, D-02).
 * Rust owns every entry, the Refresh stamp, the bridge-failed set and the update states. This class holds what
 * Rust answered or was told, so a synchronous reader such as `SteamGame.getGameInfo()` stays synchronous. Its read
 * surface is the Map's (`get`, `has`, `keys`, `values`, `entries`, `forEach`, `size`, iteration).
 *
 * Three things write it:
 *
 * - `applyFrame`, from the one `steamLibraryChanged` listener (the owner queues one frame per `rev` bump);
 * - `applySnapshot`, from the boot pull (`steamlib_snapshot`);
 * - `applyReply`, from the shims (89-16 to 89-19): a write op's reply carries the `rev` and the entry it produced.
 *
 * A frame and a shim reply cross on the pipe (the frame goes out on stdin, the reply on stdout), so either can land
 * first. Each app therefore keeps the `rev` it was last written at (a removal keeps its `rev` as a tombstone), and
 * a change that is not newer than that is dropped: an entry never regresses (RESEARCH Pitfall 4). A `full` frame
 * and a snapshot are the whole picture at their `rev`: they replace every entry that is older, and raise the floor
 * under which nothing is accepted. A non-full frame is always the previous `rev` + 1; a full frame may repeat the
 * last `rev` (a resend on READY).
 *
 * `set`, `delete` and `clear` survive only for the TS writers 89-16, 89-17 and 89-19 convert. They write the mirror
 * alone and bump no `rev`; 89-20 removes them (the no-live-run window opened in 89-13 closes there).
 *
 * A plain object over Maps: no timer, no handle and nothing at load (the sidecar exit contract).
 */

/** One `{ appId, state }` change of an update state: `null` drops the app's state. */
interface SteamLibraryUpdateChange {
  appId: string
  state: SteamUpdateState | null
}

/** One `steamLibraryChanged` frame (`gamelib-steamlib` `MirrorFrame`), as validated off the wire. */
export interface SteamLibraryFrame {
  rev: number
  full: boolean
  upserts: readonly SteamGameInfo[]
  removed: readonly string[]
  syncedAt?: number | null
  bridgeFailed?: readonly string[]
  updates?: readonly SteamLibraryUpdateChange[]
}

/** What `steamlib_snapshot` answers (`gamelib-steamlib` `Snapshot`). */
export interface SteamLibrarySnapshot {
  rev: number
  games: readonly SteamGameInfo[]
  syncedAt: number | null
  bridgeFailed: readonly string[]
  updates: readonly SteamUpdateState[]
}

/** The rev a thing that was never written by Rust sits at: below every real rev (the owner starts at 0). */
const UNWRITTEN = -1

/**
 * One value per app id with the rev it was written at. A removal keeps its rev (a tombstone), and a floor holds the
 * rev of the last whole picture: nothing at or below it is accepted for an app that picture did not list.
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
   * The whole picture at `rev`: `entries` are every value Rust holds. An entry written after `rev` stays; every
   * other older one goes. A picture older than the floor is dropped whole.
   */
  replace(rev: number, entries: ReadonlyArray<readonly [string, V]>): void {
    if (rev < this.floor) return
    const listed = new Set<string>()
    for (const [id, value] of entries) {
      listed.add(id)
      // A repeat of the same rev carries the same value, so `>=` is safe and lets a resend refill a hole.
      if (rev >= (this.revs.get(id) ?? UNWRITTEN)) {
        this.revs.set(id, rev)
        this.values.set(id, value)
      }
    }
    for (const id of [...this.values.keys()]) {
      if (!listed.has(id) && (this.revs.get(id) ?? UNWRITTEN) < rev) {
        this.values.delete(id)
      }
    }
    this.floor = Math.max(this.floor, rev)
    // A tombstone at or under the floor says nothing the floor does not.
    for (const [id, at] of [...this.revs]) {
      if (at <= this.floor && !this.values.has(id)) this.revs.delete(id)
    }
  }
}

export class SteamLibraryMirror implements Iterable<[string, SteamGameInfo]> {
  private readonly games = new VersionedSlots<SteamGameInfo>()
  private readonly updates = new VersionedSlots<SteamUpdateState>()
  private readonly bridgeFailed = new VersionedSlots<true>()
  private syncedAtValue: number | null = null
  private syncedAtRev = UNWRITTEN

  // ---- the Map's read surface -------------------------------------------------------------------------------

  get(appId: string): SteamGameInfo | undefined {
    return this.games.values.get(appId)
  }
  has(appId: string): boolean {
    return this.games.values.has(appId)
  }
  keys(): IterableIterator<string> {
    return this.games.values.keys()
  }
  values(): IterableIterator<SteamGameInfo> {
    return this.games.values.values()
  }
  entries(): IterableIterator<[string, SteamGameInfo]> {
    return this.games.values.entries()
  }
  forEach(
    callback: (
      value: SteamGameInfo,
      key: string,
      map: ReadonlyMap<string, SteamGameInfo>
    ) => void
  ): void {
    this.games.values.forEach((value, key) =>
      callback(value, key, this.games.values)
    )
  }
  get size(): number {
    return this.games.values.size
  }
  [Symbol.iterator](): IterableIterator<[string, SteamGameInfo]> {
    return this.games.values[Symbol.iterator]()
  }

  // ---- what rides with the entries ---------------------------------------------------------------------------

  /** When the last Refresh finished (ms), or null when none is recorded. */
  syncedAt(): number | null {
    return this.syncedAtValue
  }
  /** True when the bridge could not be used for `appId` this session. */
  bridgeFailedHas(appId: string): boolean {
    return this.bridgeFailed.values.has(appId)
  }
  /** The update state Rust holds for `appId`. */
  updateState(appId: string): SteamUpdateState | undefined {
    return this.updates.values.get(appId)
  }

  // ---- the writers -------------------------------------------------------------------------------------------

  /**
   * One `steamLibraryChanged` frame. A change that is not newer than what the mirror holds is dropped. An entry is
   * keyed by its `app_name`; `keyOf` is for a test that seeds a partial entry under the key it names (the seed helper).
   */
  applyFrame(
    frame: SteamLibraryFrame,
    keyOf: (entry: SteamGameInfo) => string = (g) => g.app_name
  ): void {
    const { rev, full } = frame
    if (full) {
      this.games.replace(
        rev,
        frame.upserts.map((g) => [keyOf(g), g] as const)
      )
      if (frame.updates !== undefined) {
        this.updates.replace(rev, updateEntries(frame.updates))
      }
    } else {
      for (const game of frame.upserts) {
        this.games.apply(rev, keyOf(game), game)
      }
      for (const appId of frame.removed) this.games.apply(rev, appId, null)
      for (const change of frame.updates ?? []) {
        this.updates.apply(rev, change.appId, change.state)
      }
    }
    if (frame.syncedAt !== undefined)
      this.setSyncedAt(rev, full, frame.syncedAt)
    if (frame.bridgeFailed !== undefined) {
      this.setBridgeFailed(rev, frame.bridgeFailed)
    }
  }

  /** The boot pull: the whole picture at the snapshot's rev. Frames that arrived first and are newer win. */
  applySnapshot(snapshot: SteamLibrarySnapshot): void {
    const { rev } = snapshot
    this.games.replace(
      rev,
      snapshot.games.map((g) => [g.app_name, g] as const)
    )
    this.updates.replace(
      rev,
      snapshot.updates.map((s) => [s.appId, s] as const)
    )
    this.setSyncedAt(rev, true, snapshot.syncedAt)
    this.setBridgeFailed(rev, snapshot.bridgeFailed)
  }

  /** A shim's reply: the rev the op queued its frame at and the entry it produced (`null` when it removed it). */
  applyReply(rev: number, appId: string, entry: SteamGameInfo | null): void {
    this.games.apply(rev, appId, entry)
  }

  /**
   * A shim's reply to an update op (`steamlib_update_observe`, `_invalidate`, `_set_estimate`): the state the owner holds
   * for `appId` at `rev` (`null` when it holds none). Per app, like the entries: an older frame that crosses it on the
   * pipe cannot undo it.
   */
  applyUpdateReply(
    rev: number,
    appId: string,
    state: SteamUpdateState | null
  ): void {
    this.updates.apply(rev, appId, state)
  }

  private setSyncedAt(rev: number, whole: boolean, at: number | null): void {
    if (whole ? rev < this.syncedAtRev : rev <= this.syncedAtRev) return
    this.syncedAtRev = rev
    this.syncedAtValue = at
  }

  /**
   * A shim's reply to a bridge-failed op (`steamlib_bridge_failed`): whether `appId` is in the set at `rev`. Per app, so
   * a frame of the whole set that crosses it on the pipe and is older cannot undo it, and a newer one replaces it.
   */
  applyBridgeFailedReply(rev: number, appId: string, failed: boolean): void {
    this.bridgeFailed.apply(rev, appId, failed ? true : null)
  }

  /** The whole bridge-failed set at `rev` (a frame or the snapshot carries it whole). */
  private setBridgeFailed(rev: number, ids: readonly string[]): void {
    this.bridgeFailed.replace(
      rev,
      ids.map((id) => [id, true as const] as const)
    )
  }

  // ---- transitional writers: 89-20 removes them --------------------------------------------------------------

  /** Intra-phase; 89-20 removes it. Writes the mirror alone and bumps no rev. */
  set(appId: string, entry: SteamGameInfo): this {
    this.games.values.set(appId, entry)
    return this
  }
  /** Intra-phase; 89-20 removes it. Writes the mirror alone and bumps no rev. */
  delete(appId: string): boolean {
    return this.games.values.delete(appId)
  }
  /** Intra-phase; 89-20 removes it. Writes the mirror alone and bumps no rev. */
  clear(): void {
    this.games.values.clear()
  }
}

function updateEntries(
  updates: readonly SteamLibraryUpdateChange[]
): Array<readonly [string, SteamUpdateState]> {
  const out: Array<readonly [string, SteamUpdateState]> = []
  for (const u of updates) {
    if (u.state !== null) out.push([u.appId, u.state] as const)
  }
  return out
}

/**
 * Wires Rust's `steamLibraryChanged` frame into the mirror. The frame is shell-originated (not in the renderer
 * allow-list) and is validated again here with the strict schema, so a malformed one is dropped, not applied. One
 * call from `handlers.ts`; it creates no timer or handle. `mirror` is read per frame: the library state is built at
 * boot, after the handlers are registered.
 */
export function registerSteamLibraryMirror(
  ipc: Pick<IpcRegistry, 'on'>,
  mirror: () => SteamLibraryMirror
): void {
  ipc.on('steamLibraryChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.steamLibraryChanged.safeParse(args)
    if (!parsed.success) return
    mirror().applyFrame(parsed.data[0])
  })
}

/** The most the boot pull may wait for Rust's answer. */
export const STEAM_LIBRARY_PULL_BOUND_MS = 5000

/**
 * The boot pull (D-13): one `steamlib_snapshot` call raced against a bound. On a timeout, an error or an answer that
 * is not a snapshot the mirror stays empty (the next frame fills it) and one line is logged, the kind only. The timer
 * is cleared when the race settles and is unref'd, so it never holds the sidecar's exit. Never rejects.
 */
export async function hydrateSteamLibraryMirror(
  host: Pick<RustInvokeDeps, 'requestRustInvoke'>,
  mirror: SteamLibraryMirror,
  { timeoutMs = STEAM_LIBRARY_PULL_BOUND_MS }: { timeoutMs?: number } = {}
): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const bound = new Promise<'timeout'>((resolve) => {
    timer = setTimeout(() => resolve('timeout'), timeoutMs)
    timer.unref?.()
  })
  try {
    const pull = Promise.resolve()
      .then(() => host.requestRustInvoke(RUST_STEAMLIB_SNAPSHOT, []))
      .then(
        (value): { value: unknown } => ({ value }),
        (): 'error' => 'error'
      )
    const answer = await Promise.race([pull, bound])
    if (answer === 'timeout' || answer === 'error') {
      logInfo(`steam library mirror: snapshot ${answer}`, LogPrefix.Steam)
      return
    }
    const parsed = steamLibrarySnapshotReply.safeParse(answer.value)
    if (!parsed.success) {
      logInfo('steam library mirror: snapshot malformed', LogPrefix.Steam)
      return
    }
    mirror.applySnapshot(parsed.data)
  } finally {
    if (timer !== undefined) clearTimeout(timer)
  }
}
