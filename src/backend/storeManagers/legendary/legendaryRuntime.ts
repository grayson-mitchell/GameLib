/**
 * The Legendary (Epic) per-boot state (D-05, 66.4-11): the account-game set, the installed-game map,
 * and the in-memory library map. They were module-level state in
 * library.ts; they are now closure fields of the factories below, built once by the
 * 'legendary-runtime' boot step and read through ManagerDeps.legendaryRuntime.
 *
 * Construction allocates empty collections only: no I/O, no timer, no handle (sidecar exit contract).
 * This module stays light (type-only imports) so suites that mock backend
 * modules do not pull more in through createTestServices.
 */
import type { LegendaryGameInfo } from 'common/types/legendary'
import type { InstalledJsonMetadata } from 'common/types/legendary'
import { LegendaryLibraryMirror } from './mirror/LegendaryLibraryMirror'

interface LegendaryLibraryState {
  /** Every app name found in the account's metadata folder. */
  allGames: Set<string>
  /** Replaced wholesale by refreshInstalled. */
  installedGames: Map<string, InstalledJsonMetadata>
  library: Map<string, LegendaryGameInfo>
}

function createLegendaryLibraryState(): LegendaryLibraryState {
  return {
    allGames: new Set(),
    installedGames: new Map(),
    library: new Map()
  }
}

export interface LegendaryRuntime {
  libraryState: LegendaryLibraryState
  /** The read-only mirror of Rust's Epic library (91.1-17, D-23). Nothing reads it in place of `libraryState` until 91.2. */
  mirror: LegendaryLibraryMirror
}

export function createLegendaryRuntime(): LegendaryRuntime {
  return {
    libraryState: createLegendaryLibraryState(),
    mirror: new LegendaryLibraryMirror()
  }
}
