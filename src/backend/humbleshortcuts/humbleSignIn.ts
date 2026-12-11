import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import {
  RUST_HUMBLE_IS_LOGGED_IN,
  RUST_HUMBLE_SIGN_IN_PROBE
} from 'common/types/sidecarTransport'
import type { RequestRustInvoke } from 'backend/host'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logWarning, LogPrefix } from 'backend/logger'
import type { SignInProbeOutcomes } from 'backend/signInProbe/outcomes'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/**
 * The sidecar's seam to Rust's Humble sign-in owner (Phase 94, 94-29, D-24). Rust owns the signed-in flag, the
 * epoch fence and the verdict (`gamelib-humble`'s `user::sign_in`); the TypeScript sign-in probe pass, which
 * owns the five stores' shared outcome map, still needs three things from it until Phase 92.2 ports the pass (moved 92 -> 92.2):
 *
 * - {@link humbleSignInView}: a write-through mirror of Rust's signed-in flag, so the pass's synchronous
 *   `isLoggedIn` read (which decides whether a store is probed at all) stays synchronous. It holds only what
 *   Rust sent: the seed's answer at boot, then the `humbleSignInChanged` frames, applied by
 *   {@link registerHumbleSignInView}. A frame's `note` also drives the outcome map: `signedIn` calls
 *   `noteSignInSucceeded('humble')` and `signedOut` calls `noteSignedOut('humble')`; a null note applies nothing.
 * - {@link seedHumbleSignInView}: the one `humble_is_logged_in` call that seeds the view (through
 *   `humbleSignInView.seed`). The boot step starts it and starts the probe pass only once it has settled, so the
 *   pass's first run reads a seeded view. A failed read leaves the view false with one warning, so the pass skips
 *   Humble that boot rather than probing a store it cannot vouch for.
 * - {@link probeHumbleSignIn}: the one `humble_sign_in_probe` call. Rust reads the stored session, decides and
 *   APPLIES the verdict itself, and answers `{ outcome, applied }`; the pass records the outcome and treats
 *   `applied: false` (a sign-in or a sign-out landed while the probe ran) as stale.
 *
 * The frame is shell-originated (not in the renderer allow-list) and is validated again here with its strict
 * schema, so a malformed one is dropped. Nothing is logged from a payload.
 *
 * Sidecar exit contract: the view is one module boolean (a sidecar boot is a process), holding only what Rust
 * sent: no timer, watcher, socket or child, nothing to unref() and no in-flight work at load. The seed and the
 * probe are single `rustInvoke` calls on the transport's own (unref'd, bounded) timer. Deleted in Phase 92.2 with
 * the sign-in probe pass.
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

/**
 * Wires Rust's `humbleSignInChanged` frame into the view and the outcome map. One call from `handlers.ts`; it
 * creates no timer or handle.
 */
export function registerHumbleSignInView(
  ipc: Pick<IpcRegistry, 'on'>,
  outcomes: Pick<SignInProbeOutcomes, 'noteSignInSucceeded' | 'noteSignedOut'>
): void {
  ipc.on('humbleSignInChanged', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.humbleSignInChanged.safeParse(args)
    if (!parsed.success) return
    const [{ isLoggedIn, note }] = parsed.data
    loggedIn = isLoggedIn
    if (note === 'signedIn') {
      outcomes.noteSignInSucceeded('humble')
    } else if (note === 'signedOut') {
      outcomes.noteSignedOut('humble')
    }
  })
}
