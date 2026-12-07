/**
 * Types only; no work at import.
 *
 * The Steam update-state shapes the mirror, the update shims and the Steam library manager read. Phase 90.1
 * (90.1-03, Research Wave 0) moved them verbatim out of `updateDetection.ts`, which 90.1 deletes, so nothing that
 * survives the phase imports a type from a deleted file. The decision and the per-boot cache are Rust's
 * (`gamelib-steamlib` `updates.rs`); these mirror what it answers. The last reader is `library/index.ts` (the
 * manager class), which ports in Phase 98.
 */

export type SteamUpdateKind = 'bridge' | 'registered'
/** Not exported: no file imports it (the knip ratchet), only `SteamUpdateState.state` names it. */
type SteamUpdateStateValue = 'stale' | 'current' | 'unknown'

export interface SteamUpdateEstimate {
  targetBuild: string
  downloadBytes: number
  peakBytes: number
  oldManifestAvailable: boolean
  computedAt: number
}

export interface SteamUpdateState {
  appId: string
  kind: SteamUpdateKind
  state: SteamUpdateStateValue
  installedBuild: string
  targetBuild?: string
  branch: string
  reason?:
    | 'branch-unresolved'
    | 'pics-timeout'
    | 'pics-failed'
    | 'acf-unreadable'
  checkedAt: number
  pending?: {
    bytesToDownload: number
    bytesDownloaded: number
    scheduledAutoUpdate: number
  }
  estimate?: SteamUpdateEstimate
}
