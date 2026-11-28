/**
 * The one test seam that writes the Steam library in tests (Phase 89, D-01).
 *
 * No Steam test writes `libraryState.library` directly. Each seeds it through
 * `steamLibraryTestHandle(libraryState)` (an existing state) or
 * `createTestSteamLibraryState(entries)` (a fresh one). Today every member delegates to the
 * state's own `library` Map, so the behaviour is unchanged. Plan 89-15 turns the production
 * library into a read-only mirror that only Rust frames and shim replies write; it reroutes the
 * writes here (to the mirror's test seeding) and leaves every converted suite as it is.
 *
 * Plain object, no jest APIs, no timers.
 */
import type { SteamGameInfo } from 'common/types/steam'
import {
  createSteamLibraryState,
  type SteamLibraryState
} from '../storeManagers/steam/state'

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
      map: Map<string, SteamGameInfo>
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
 * A handle on `libraryState`'s library. Today every member delegates to `libraryState.library`.
 * 89-15 reroutes the writes (`set`, `delete`, `clear`) to the read-only mirror's test seeding;
 * the reads stay as they are.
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
      libraryState.library.set(appId, entry)
      return handle
    },
    delete: (appId) => libraryState.library.delete(appId),
    clear: () => libraryState.library.clear()
  }
  return handle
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
