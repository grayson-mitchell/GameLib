import { RUST_LAUNCH_READOPTED_ANNOUNCE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The launch funnel transport (Phase 88.3, 88.3-10, D-01, D-04, D-25). One Play of a game runs in Rust (`gamelib-launch`'s
 * `run_launch`); since 98.4-08 nothing in TypeScript sends it (`launchRun`, the Launcher and the `gamelib://` link path that
 * called it are deleted), so only the re-adoption announce below is left. The body is one returned typed call (D-06); the
 * schedule in `engineWineShimSchedule.test.ts` pins that and the phase that deletes it.
 */

/**
 * Tells the renderer about the games the shell re-adopted at boot (Phase 88.3, 88.3-12, D-19, Pitfall 9): a game that
 * outlived a GameLib crash is found by the shell's boot scan, but nothing listens for its status until the renderer's
 * `frontendReady`. The sidecar's `frontendReady` handler calls this on every delivery, so a reopened GameLib shows the game
 * as Playing once the renderer listens, and the shell announces a game adopted after that at once. Resolves the number of
 * games Rust announced, as `unknown`. A quick registry read: the channel stays inside the 60 s bound. Rejects with Rust's
 * category word when the call could not be made (the caller logs one fixed warning and carries on).
 */
export async function announceReadoptedGames(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LAUNCH_READOPTED_ANNOUNCE, [])
}
