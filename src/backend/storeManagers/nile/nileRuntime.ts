/**
 * The Nile (Amazon) per-boot state: the read-only mirror of Rust's Amazon library (92.3-07, D-14), built once by the
 * 'nile-runtime' boot step and read through ManagerDeps.nileRuntime. The login-data single-flight the TypeScript `NileUser` kept here
 * (66.4-11, D-05) went with the native sign-in channels (92.3-15) and the manager's deletion (92.3-18, D-19); the name stays, as
 * `gogRuntime.ts` did.
 *
 * Construction allocates an empty collection only: no I/O, no timer, no handle (sidecar exit contract).
 */
import { NileLibraryMirror } from './mirror/NileLibraryMirror'

export interface NileRuntime {
  /** The read-only mirror of Rust's Amazon library (92.3-07, D-14); Rust is the only writer. */
  mirror: NileLibraryMirror
}

export function createNileRuntime(): NileRuntime {
  return { mirror: new NileLibraryMirror() }
}
