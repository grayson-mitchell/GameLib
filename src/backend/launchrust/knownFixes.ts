import type { Runner } from 'common/types'
import { RUST_KNOWNFIX_FETCH_REMOTE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The known-fix services live in Rust (Phase 88, `gamelib-knownfix`): the profile layers, the launch
 * overrides and the remote fixes. The download manager keeps its own flow until 93 and reaches Rust through the
 * shim in this file (D-01, D-03), so the known-fix data has one owner; `readKnownFixLaunchOverrides` went in 92.3-20 with
 * the last TS launch. Each body is one returned typed call (D-06); the shim schedule in `engineWineShimSchedule.test.ts`
 * pins that and the phase that deletes each one.
 */

/**
 * The install-time download of a game's remote known fixes: GameLib's feed first, then Heroic's on a 404,
 * written filtered into the fixes folder. Resolves `null` whatever happened (an indeterminate answer is a log
 * line in Rust, and a game with no remote fix is not a failure). Rejects with Rust's category word when the
 * call could not be made, which the download manager logs and carries on from.
 */
export async function fetchRemoteKnownFixes(
  deps: RustInvokeDeps,
  appName: string,
  runner: Runner
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_KNOWNFIX_FETCH_REMOTE, [
    { appName, runner }
  ])
}
