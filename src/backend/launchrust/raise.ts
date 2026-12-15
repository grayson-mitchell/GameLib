import { RUST_LAUNCH_WINDOW_RAISE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SpawnAsync } from 'backend/spawnAsync'

/**
 * The Wine window raiser transport (Phase 88.3, 88.3-13, D-19, D-21): the raise itself (the `osascript` Helper loop of at most 12
 * attempts 1.5 s apart and one 2.5 s settle re-raise) runs in Rust (`gamelib-launch`'s `raise_wine_window`), and this is the
 * TypeScript end of it for the callers that stay until their bottle lifecycle moves: the Steam bottle monitor, the bottled-Steam
 * launch and the common launch (Phase 96). The one call is made inside {@link createRustWindowRaiser} (one typed call, D-06); the schedule in
 * `engineWineShimSchedule.test.ts` pins that row and the phase that deletes it (98, whose boot is its only caller). 96.4-03 deleted the
 * separate one-call wrapper and its request type (inlined here) and the exe-name twin, which had no caller left; its Rust twin
 * (`windows_exe_name_from_command`) and the golden name vectors are the contract.
 *
 * The call answers when the raise is over: about 21 s at most without a prompt, but the `osascript` it runs has no time limit of its own (a
 * first run waits on the Automation consent prompt for as long as the person takes), so the channel is unbounded
 * (`UNBOUNDED_RUST_CHANNELS`) and ends on the raise's own result or the shutdown, never on the 60 s `rustInvoke` bound.
 */

/** What the callers' deps hand `raise`: kept for the call shape the callers already use; the Rust raise spawns for itself and reads none of it. */
interface WindowRaiseDeps {
  spawnAsync: SpawnAsync
}

/**
 * The window raiser the boot's 'abort-registry' step builds and the bottle monitor, the bottled-Steam launch and the common launch call
 * (`raise(deps, opts)`). The shape is the TS raiser's: `raise` never rejects.
 */
export interface WineWindowRaiser {
  raise(
    deps: WindowRaiseDeps,
    opts: { context: string; pids?: string[]; processNames?: string[] }
  ): Promise<void>
  /**
   * Kept for the type. The Rust raise has no stop: its wait between attempts ends on the shell's shutdown token, so there is nothing for
   * the sidecar to cancel (the TS raiser's `stop()` left its call pending forever, a recorded D-20 candidate).
   */
  stop(): void
}

/**
 * The boot's window raiser over Rust. `transport` is read at call time: the host exists only after boot, as with the other shims. A rejected
 * call (the shell not ready, a lost reply, the 60 s bound) is one warning line and the raise resolves, as the TS raise never rejected.
 */
export function createRustWindowRaiser(deps: {
  transport: () => RustInvokeDeps
  /** The boot's warning line, injected (88.3-17) so the module reaches no logger of its own. */
  warn: (message: unknown[]) => void
}): WineWindowRaiser {
  return {
    async raise(_spawnDeps, opts) {
      try {
        // One raise to its end in Rust; the pids and names are filtered there (the all-digit pids, the non-empty names).
        await deps.transport().requestRustInvoke(RUST_LAUNCH_WINDOW_RAISE, [
          {
            context: opts.context,
            pids: opts.pids,
            processNames: opts.processNames
          }
        ])
      } catch (error) {
        deps.warn([
          `raiseWineGameWindow [${opts.context}]: raise failed`,
          error
        ])
      }
    },
    stop() {
      // Nothing to cancel on this side.
    }
  }
}
