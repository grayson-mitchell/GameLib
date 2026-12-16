/**
 * A read-only view of `sideloadedStore` (Phase 92.3, 92.3-09, Decision F, assumption A6): what the sideload router reads the library
 * from. Rust (`gamelib-sideload`) is the only writer of the store's `games` list, as it is for `humbleConfigStore` ("TS reads, Rust
 * writes"); the view has no setter, no deleter and no handle on the store, so a router cannot write it (type-checked: `SideloadedStoreView`
 * has two members, both reads). A sideload mirror frame would be a new protocol for a file the store host already mirrors.
 *
 * `sideloadShimSchedule.test.ts` schedules it `deletedBy: 98` with the router pair, and the `sideloadedStore` cell moves to 98 with it
 * (92.3-20). Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import type { SideloadGameInfo } from 'common/types/sideload'
import type { ManagerDeps } from 'backend/services/types'

/** The reads the sideload router makes of the library: the whole list and one entry. Nothing else, by construction. */
export interface SideloadedStoreView {
  /** Every sideloaded game, as the store holds the list now (`[]` for a store with none). */
  games(): SideloadGameInfo[]
  /** The entry for an app name, or `undefined` when the store holds none. */
  game(appName: string): SideloadGameInfo | undefined
}

/** The view over the deps' `sideloadedStore`. Reads the store on every call, so what Rust wrote is what the next read answers. */
export function sideloadedStoreView(
  deps: Pick<ManagerDeps, 'stores'>
): SideloadedStoreView {
  const games = (): SideloadGameInfo[] =>
    deps.stores.sideload.libraryStore.get('games', [])
  return {
    games,
    game: (appName) => games().find((app) => app.app_name === appName)
  }
}
