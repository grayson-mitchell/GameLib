import type { ExecResult } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'
import { steamsvcRefresh } from './steamsvcShims'

/**
 * The manager side of a Steam Refresh (Phase 90, 90-18, SC1, P-02; Phase 95, 95-11; Phase 98.2, 98.2-14). The Refresh
 * itself runs in Rust (`gamelib-steamsvc`): the trigger grant, the session lease, the status frames, the owned-library
 * read, the metadata and library apply, the bridge launch-target backfill (on the lease the Refresh holds, after the
 * apply) and the install-state reconcile. Rust also reads what the Refresh runs over, the folders it scans and the apps
 * in flight (`steam_refresh_facts.rs`), so the one call carries nothing. Nothing runs after the call.
 *
 * Exit contract: no timer, no handle, nothing at load. Logging: counts and fixed words only.
 */

/**
 * Narrows what Rust answered. A reply that is not `{ exec: { stdout, stderr } }` is a contract break, so it throws: a
 * null or partial `exec` included (quick 261205-402).
 */
function parseRefreshReply(raw: unknown): ExecResult {
  const r = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<
    string,
    unknown
  >
  const exec = r.exec as Partial<ExecResult> | null | undefined
  if (
    typeof exec !== 'object' ||
    exec === null ||
    typeof exec.stdout !== 'string' ||
    typeof exec.stderr !== 'string'
  ) {
    throw new Error('steamsvc_refresh answered a malformed reply')
  }
  return { stdout: exec.stdout, stderr: exec.stderr }
}

/**
 * One Steam Refresh: one `steamsvc_refresh` call, which does everything and answers the `ExecResult`.
 *
 * The `ExecResult` is always an object (quick 261205-402): `N games synced` in `stdout` when it synced; otherwise an
 * empty `stdout` and a `stderr` that opens with the reason word (`deferred`, `client-not-ready`, `logon-rejected`,
 * `owned-apps-failed`, `sync-failed`) and adds `: <detail>` when there is one. A Refresh that did not sync still
 * resolves: the renderer reads its reason from `steamSyncStatus`. A rejection means the call itself did not run (the
 * services not installed, a malformed reply), and it propagates.
 *
 * The bridge launch-target backfill is Rust's and runs inside that one call (95-11), so this makes no other call and
 * holds no session.
 */
export async function refreshThroughRust(
  deps: ManagerDeps
): Promise<ExecResult> {
  return parseRefreshReply(await steamsvcRefresh(deps))
}
