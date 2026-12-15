/**
 * The GOG per-boot state: the read-only mirror of Rust's GOG library (92.1-06, D-14), built once by the 'gog-runtime' boot
 * step and read through ManagerDeps.gogRuntime. The library and installed-game maps, the presence keep-alive slot, the
 * resume-progress baselines and the credential cache the TypeScript manager kept (66.4-10, D-05) are deleted with that
 * manager (92.1-16, D-19); the name stays (the Epic runtime kept its own, 91.2-14).
 *
 * Construction allocates an empty collection only: no I/O, no timer, no handle (sidecar exit contract).
 */
import { GogLibraryMirror } from './mirror/GogLibraryMirror'

export interface GogRuntime {
  /** The read-only mirror of Rust's GOG library (92.1-06, D-14); Rust is the only writer. */
  mirror: GogLibraryMirror
}

export function createGogRuntime(): GogRuntime {
  return { mirror: new GogLibraryMirror() }
}
