/**
 * The one test seam that writes the Steam library in tests (Phase 89, D-01).
 *
 * No Steam test writes `libraryState.library` directly. Each seeds it through
 * `steamLibraryTestHandle(libraryState)` (an existing state) or
 * `createTestSteamLibraryState(entries)` (a fresh one). Today every member delegates to the
 * state's mirror. The production library is a read-only mirror that only Rust frames and shim
 * replies write (89-15), so these writes go through `applyFrame` with a module-level rev counter:
 * each one is a frame newer than the last, the way an owner's frames are, and every converted suite
 * stays as it is.
 *
 * Plain object, no jest APIs, no timers.
 */
import type { SteamGameInfo } from 'common/types/steam'
import {
  createSteamLibraryState,
  type SteamLibraryState
} from '../storeManagers/steam/state'
import type { SteamUpdateState } from '../storeManagers/steam/mirror/updateTypes'

/**
 * The Map read surface the suites use, plus the three test writes. `set` and `delete` and
 * `clear` are the only members that mutate the library.
 */
export interface SteamLibraryTestHandle extends Iterable<
  [string, SteamGameInfo]
> {
  get(appId: string): SteamGameInfo | undefined
  has(appId: string): boolean
  keys(): IterableIterator<string>
  values(): IterableIterator<SteamGameInfo>
  entries(): IterableIterator<[string, SteamGameInfo]>
  forEach(
    callback: (
      value: SteamGameInfo,
      key: string,
      map: ReadonlyMap<string, SteamGameInfo>
    ) => void
  ): void
  readonly size: number
  /** Test write: seed (or replace) one entry. */
  set(appId: string, entry: SteamGameInfo): SteamLibraryTestHandle
  /** Test write: remove one entry; true when it was present. */
  delete(appId: string): boolean
  /** Test write: empty the library. */
  clear(): void
}

/**
 * The rev of the next seeded frame. Module-level, so two handles on two states never reuse one, and
 * it only rises, so a seeded write is always newer than the last (as an owner's `rev` is).
 */
let seedRev = 0

/**
 * The next rev of the shared test counter. A seeded write and a faked shim reply (`steamLibShimFake`) both draw from
 * it, so a reply is always newer than the seeds before it and a seed after a reply is not dropped as stale.
 */
export function nextSteamLibraryTestRev(): number {
  return ++seedRev
}

/**
 * A handle on `libraryState`'s mirror. The reads delegate to it; the writes (`set`, `delete`,
 * `clear`) are `applyFrame` calls with the next seed rev.
 */
export function steamLibraryTestHandle(
  libraryState: SteamLibraryState
): SteamLibraryTestHandle {
  const handle: SteamLibraryTestHandle = {
    get: (appId) => libraryState.library.get(appId),
    has: (appId) => libraryState.library.has(appId),
    keys: () => libraryState.library.keys(),
    values: () => libraryState.library.values(),
    entries: () => libraryState.library.entries(),
    forEach: (callback) => libraryState.library.forEach(callback),
    get size() {
      return libraryState.library.size
    },
    [Symbol.iterator]: () => libraryState.library[Symbol.iterator](),
    set(appId, entry) {
      // A test entry may be partial and carry no `app_name`, so it is keyed by the id the test names.
      libraryState.library.applyFrame(
        { rev: ++seedRev, full: false, upserts: [entry], removed: [] },
        () => appId
      )
      return handle
    },
    delete(appId) {
      const present = libraryState.library.has(appId)
      libraryState.library.applyFrame({
        rev: ++seedRev,
        full: false,
        upserts: [],
        removed: [appId]
      })
      return present
    },
    clear() {
      libraryState.library.applyFrame({
        rev: ++seedRev,
        full: true,
        upserts: [],
        removed: []
      })
    }
  }
  return handle
}

/**
 * Seeds the update state Rust holds for `state.appId` (89-19, D-31): a frame newer than the last, carrying one
 * `{ appId, state }` change, the way the owner's frame does. `null` drops the app's state.
 */
export function seedSteamUpdateState(
  libraryState: SteamLibraryState,
  state: SteamUpdateState | { appId: string; state: null }
): void {
  const change =
    'kind' in state
      ? { appId: state.appId, state }
      : { appId: state.appId, state: null }
  libraryState.library.applyFrame({
    rev: ++seedRev,
    full: false,
    upserts: [],
    removed: [],
    updates: [change]
  })
}

/**
 * A fresh `SteamLibraryState` (`createSteamLibraryState()`) seeded through the handle. The
 * entries may be partial: a test fake only fills the fields the code under test reads, and the
 * state's own type is the full `SteamGameInfo`.
 */
export function createTestSteamLibraryState(
  entries?: Iterable<[string, SteamGameInfo | Partial<SteamGameInfo>]>
): SteamLibraryState {
  const state = createSteamLibraryState()
  if (entries) {
    const handle = steamLibraryTestHandle(state)
    for (const [appId, entry] of entries)
      handle.set(appId, entry as SteamGameInfo)
  }
  return state
}
