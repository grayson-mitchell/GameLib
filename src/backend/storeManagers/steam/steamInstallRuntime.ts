/**
 * The Steam install pipeline's per-boot state (D-05, 66.4-09): the unattended-update
 * marker and the adoption push state. The update-state cache is Rust's since 89-19 (D-03 group 3,
 * D-24). Each is a closure field of the factory below, built once by the 'steam-install-runtime' boot step and read
 * through ManagerDeps.steamInstallRuntime. The install/uninstall/running polls and the restart hold live in Rust since
 * Phase 80; the shared-redist lock table left with the TS runner (95.1-19, it lives in
 * `gamelib-steaminstall::redist_locks`); the depot appinfo order tap and the Rust depot job registry left with `depot/` and `depotRust/` (90.1-26,
 * S29), so the factory takes no transport.
 *
 * Construction allocates empty containers and counters only: no I/O, no timer, no handle (sidecar
 * exit contract).
 */
export interface SteamInstallRuntime {
  /** CR-02: appId -> target build of the last unattended auto-update attempt; per boot, closure Map only. */
  autoUpdateAttempts: Map<string, string>
  /**
   * Phase 81 (D-03, D-07): the page-status push counter (strictly increasing per boot, so the
   * renderer can drop a stale push) and the Rust watch's last signed-in reading per appId (null =
   * unknown). Session state, never persisted; closure containers only.
   */
  adoption: {
    pushSeq: { last: number }
    signedIn: Map<string, boolean | null>
  }
}

export function createSteamInstallRuntime(): SteamInstallRuntime {
  return {
    autoUpdateAttempts: new Map(),
    adoption: { pushSeq: { last: 0 }, signedIn: new Map() }
  }
}
