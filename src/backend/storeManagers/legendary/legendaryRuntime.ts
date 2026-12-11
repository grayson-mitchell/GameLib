/**
 * The Legendary (Epic) per-boot state: the read-only mirror of Rust's Epic library (91.1-17, D-23), built once by the
 * 'legendary-runtime' boot step and read through ManagerDeps.legendaryRuntime. The account-game set, the installed-game
 * map and the in-memory library map the TypeScript manager kept (66.4-11, D-05) are deleted with that manager
 * (91.2-14, D-42); the name stays (research Open Q2).
 *
 * Construction allocates an empty collection only: no I/O, no timer, no handle (sidecar exit contract).
 */
import { LegendaryLibraryMirror } from './mirror/LegendaryLibraryMirror'

export interface LegendaryRuntime {
  /** The read-only mirror of Rust's Epic library (91.1-17, D-23); Rust is the only writer. */
  mirror: LegendaryLibraryMirror
}

export function createLegendaryRuntime(): LegendaryRuntime {
  return { mirror: new LegendaryLibraryMirror() }
}
