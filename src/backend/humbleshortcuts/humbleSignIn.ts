import {
  RUST_HUMBLE_IS_LOGGED_IN,
  RUST_HUMBLE_SIGN_IN_PROBE
} from 'common/types/sidecarTransport'
import type { RequestRustInvoke } from 'backend/host'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logWarning, LogPrefix } from 'backend/logger'

/**
 * The sidecar's seam to Rust's Humble sign-in owner (Phase 94, 94-29, D-24). Rust owns the signed-in flag, the
 * epoch fence and the verdict (`gamelib-humble`'s `user::sign_in`). Since 92.3-14 the shell's sign-in owner
 * (`signin_dispatch.rs`) also owns the probe pass and the outcome map, and it consumes the `humbleSignInChanged` frame itself,
 * so nothing here receives that frame or notes an outcome any more. What is left is the TypeScript probe pass's
 * read of Rust, which 92.3-19 deletes with `signInProbe/` (the pass imports all three exports):
 *
 * - {@link humbleSignInView}: a mirror of Rust's signed-in flag, so the pass's synchronous `isLoggedIn` read stays
 *   synchronous. Nothing starts the pass or seeds the view any more, so it stays false.
 * - {@link seedHumbleSignInView}: the one `humble_is_logged_in` call that seeds the view (through `humbleSignInView.seed`).
 * - {@link probeHumbleSignIn}: the one `humble_sign_in_probe` call.
 *
 * Sidecar exit contract: the view is one module boolean (a sidecar boot is a process): no timer, watcher, socket or
 * child, nothing to unref() and no in-flight work at load. Deleted in Phase 92.3 plan 19 with the sign-in probe pass.
 */

/** Why Rust reads the stored session: the labels the crate's `ProbeTrigger` accepts. */
export type HumbleProbeTrigger = 'boot-probe' | 'humble-health-check'

/** `isLoggedIn` as Rust last said it; false until the seed or a frame says otherwise. */
let loggedIn = false

/**
 * The signed-in flag mirrored from Rust. The methods close over module state and use no `this`, so the pass
 * can hold `humbleSignInView.isLoggedIn` as a bare function.
 */
export const humbleSignInView = {
  /** Whether Rust last said a Humble user is signed in. */
  isLoggedIn(): boolean {
    return loggedIn
  },
  /** Applies Rust's answer, or a frame's flag. */
  apply(value: boolean): void {
    loggedIn = value
  },
  /**
   * Seeds the view from Rust: one `humble_is_logged_in` call. A rejection or a non-boolean answer leaves the
   * view as it is (false at boot) and logs one warning naming no value.
   */
  async seed(requestRustInvoke: RequestRustInvoke): Promise<void> {
    try {
      const answer = await seedHumbleSignInView(requestRustInvoke)
      if (typeof answer !== 'boolean') throw new Error('not a boolean')
      loggedIn = answer
    } catch {
      logWarning(
        '[humbleSignIn] could not read the Humble sign-in state from Rust; treating Humble as signed out until a frame says otherwise',
        LogPrefix.Backend
      )
    }
  },
  /** Forgets the flag (tests). */
  reset(): void {
    loggedIn = false
  }
}

/** The one `humble_is_logged_in` call, answering a boolean. */
export function seedHumbleSignInView(
  requestRustInvoke: RequestRustInvoke
): Promise<unknown> {
  return requestRustInvoke(RUST_HUMBLE_IS_LOGGED_IN, [])
}

/**
 * The one `humble_sign_in_probe` call: Rust probes, applies the verdict and answers `{ outcome, applied }`
 * (unvalidated here; the pass narrows it).
 */
export function probeHumbleSignIn(
  deps: RustInvokeDeps,
  trigger: HumbleProbeTrigger
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_HUMBLE_SIGN_IN_PROBE, [{ trigger }])
}
