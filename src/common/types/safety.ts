/**
 * Phase 82 (FND-02, D-06): the TS mirror of the gamelib-safety wire types
 * (src-tauri/crates/gamelib-safety/src/wire.rs, tri.rs). Every closed set below equals the Rust
 * serde names, enforced by meta/__tests__/safetyWireParity.test.ts. Ids and keys only: a reply
 * never carries a path or a user name.
 */

/** A check result. A destructive op proceeds only on `yes`; `no` and `unknown` both refuse. */
export const SAFETY_VERDICTS = ['yes', 'no', 'unknown'] as const

export const SAFETY_TARGET_KINDS = [
  'game-install',
  'game-support',
  'prefix',
  'bottle',
  'sideload-folder',
  'app-data'
] as const

/** Reasons the Rust crate produces (wire.rs `Reason`). */
export const SAFETY_REASONS = [
  'ok',
  'not-absolute',
  'dot-segment',
  'nul-byte',
  'is-protected-root',
  'is-trust-root',
  'outside-trust-root',
  'no-trust-root',
  'nested-known-install',
  'inside-known-install',
  'known-installs-unreadable',
  'canonicalize-failed',
  'not-a-prefix',
  'folder-looks-shared',
  'delete-failed'
] as const

export const SAFETY_OUTCOMES = ['refused', 'removed', 'failed'] as const

/**
 * Reasons only the TS adapter produces (plan 82-05): a rejected rustInvoke, or a reply that
 * does not parse. Both read as `unknown`, so the op refuses. Never on the Rust wire.
 */
export const SAFETY_ADAPTER_REASONS = [
  'rust-invoke-failed',
  'bad-reply'
] as const

/**
 * Reasons only the engine's bottle removal ops answer (`remove_per_game.rs`, `remove_bridge.rs` and the core they share,
 * `remove_core.rs`): the bottle's name is not one GameLib made for this game, a game is running in it, the guard
 * objected after `cxbottle` had already run, or the bottle was still on disk after a delete that said removed. Never
 * on the gamelib-safety wire; the parity test pins every `reason:` literal of those three files to this set.
 */
export const BOTTLE_REMOVAL_REASONS = [
  'in-use',
  'unsafe-name',
  'guard-objects-after-cxbottle',
  'still-present'
] as const

/** Reasons only the uninstall itself answers (`gamelib-app`'s `uninstall.rs`): another game runs in the prefix. */
const UNINSTALL_REASONS = ['prefix-of-another-game'] as const

/** Every reason a caller can be handed: the Rust set, the adapter's, the bottle op's, then the uninstall's. */
export const REMOVAL_REASONS = [
  ...SAFETY_REASONS,
  ...SAFETY_ADAPTER_REASONS,
  ...BOTTLE_REMOVAL_REASONS,
  ...UNINSTALL_REASONS
] as const

/** @public Wire type exported ahead of its first cross-module import (the guard sites of plans 82-07 to 82-09). */
export type SafetyTargetKind = (typeof SAFETY_TARGET_KINDS)[number]
/** @public Wire type exported ahead of its first cross-module import (the guard sites of plans 82-07 to 82-09). */
export type SafetyReason = (typeof SAFETY_REASONS)[number]
export type RemovalReason = (typeof REMOVAL_REASONS)[number]
/** @public Wire type exported ahead of its first cross-module import (the guard sites of plans 82-07 to 82-09). */
export interface SafetyTarget {
  id: string
  path: string
  kind: SafetyTargetKind
  /**
   * Only ever a caller-supplied parameter, never derived from the data being validated. An empty
   * string is refused as unknown (`no-trust-root`), so omit the field instead. A root folder that
   * does not exist is judged at its nearest existing ancestor.
   */
  trustRoot?: string | null
  /** A sideload game's own executable (absolute, or relative to the folder). */
  executable?: string | null
}
