/**
 * The boot-owned misc runtime (66.4-18, D-05).
 *
 * A small long-tail owner that had a module-level variable: the Mac architecture recovery prompt
 * chain. (The metadata-override `metadataChanged` push, with its warn-once flag, went to Rust in
 * Phase 98, 98-10: `setGameMetadataOverride` is a native send that writes the override and pushes.
 * The ITAD 429 gate moved to Rust with the store search in Phase 86, 86-17: it is `gamelib-info`'s
 * `InfoCtx::itad_gate`.) It lives in its own file's `createX()` closure; this bundle builds it once
 * per boot, in the 'misc-runtime' boot step, and consumers reach it through `MiscRuntimeSlice` (D-01).
 *
 * Construction allocates a resolved promise and closures: no I/O, no timer, no
 * handle (sidecar exit contract).
 */
import {
  createMacArchPromptChain,
  type MacArchPromptChain
} from './macArch/recovery'

export interface MiscRuntime {
  /** Serialises the Mac Windows-reinstall dialogs. */
  macArchPrompts: MacArchPromptChain
}

// Empty since 98-10 (the metadata push went to Rust); kept so the boot and the test factory keep one construction shape.
export type MiscRuntimeDeps = Record<string, never>

export function createMiscRuntime(_deps: MiscRuntimeDeps): MiscRuntime {
  return {
    macArchPrompts: createMacArchPromptChain()
  }
}

/** What a consumer reads from the boot's misc runtime: exactly the members it uses. */
export interface MiscRuntimeSlice<K extends keyof MiscRuntime> {
  miscRuntime: Pick<MiscRuntime, K>
}
