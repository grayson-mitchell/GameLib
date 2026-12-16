import type { GameSettings } from 'common/types'
import {
  RUST_ENGINE_DIALOG_DISPLAYED,
  RUST_ENGINE_LAUNCH_SETTINGS_GET
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The launch-time engine step of every non-Steam launch lives in Rust (Phase 87, `gamelib-engine` `launch`): the
 * eligibility test, the effective engine, the prefix, the game's own bottle, the offline refusal, the decision with
 * the G29 rule, the first-need pinned-engine download, the bottle switch, the registry and the overlay context, and the
 * 180 s no-kill launch deadline with its process watch. The two shims that started and ended the step
 * (`selectEngineForLaunch`, `endEngineLaunch`) were called only by the Amazon setup, which is Rust's since 92.3-18, and went with
 * their schedule rows in 92.3-20; the shims left here read the running launch's settings and answer the engine dialog. Each body
 * is one returned typed call (D-06). The shim schedule in `engineWineShimSchedule.test.ts` pins the shape and the phase that
 * deletes each shim.
 */

/**
 * The settings a launch runs with: the stored settings with the running launch's engine overlaid, read from Rust's
 * registry and overlay context (`getLaunchSettings`). Resolves the settings object; a `null` key, or a key with no
 * registered selection, resolves the stored settings unchanged, and the input is never changed. Rejects with Rust's
 * category word for a key or settings the crate refused.
 */
export async function getLaunchSettings(
  deps: RustInvokeDeps,
  key: string | null,
  stored: GameSettings
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_ENGINE_LAUNCH_SETTINGS_GET, [
    { key, stored }
  ])
}

/**
 * Tells Rust the renderer has an engine dialog on screen (the renderer's `dialogDisplayed` send with an `engine:` ack
 * id, D-02). Resolves `true` when Rust was waiting on the id, `false` for a repeated or unknown one; rejects with
 * Rust's category word for an id the crate refused (a bad-shaped id).
 */
export async function engineDialogDisplayed(
  deps: RustInvokeDeps,
  ackId: string
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_ENGINE_DIALOG_DISPLAYED, [{ ackId }])
}
