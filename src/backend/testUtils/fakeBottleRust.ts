/**
 * A stand-in for Rust's bottle ops in a jest test (Phase 87, 87-42, 87-43). The engine's bottle kill, reap and marker
 * reconcile are Rust's, and a jest process has no shell to ask. This transport records every call and answers each
 * channel with a scripted value: the kill says it stopped the wineserver and the reap says nothing outlived the session.
 * A test that needs another answer (a refused kill, a survivor) passes it in `others`, by channel name; an `others` entry
 * wins over the default. `crossoverBinDir` answers the CrossOver bin-dir lookup (`engine_cx_resolve_bin_dir`, 87-55):
 * the path, or `null` when it returns nothing. The fallback creation, its cancel, the created-bottle removal and the
 * creation markers are not TS-facing channels any more (96.1-09), so this fake does not answer them.
 *
 * It runs no Wine and no TS copy of what Rust does: what the ops do to the filesystem and to the process list is
 * replayed by `gamelib-engine`'s goldens (`golden_bottles.rs`, `golden_switch.rs`, `switch_incidents.rs`) against the
 * recorded fixtures, and the tests that use this fake assert what the TS caller sends and how it uses the answer.
 * Any other channel is refused, naming itself, so a test never silently reaches a Rust op it did not mean to.
 */
import {
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_BOTTLE_RECONCILE_MARKER,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

export interface FakeBottleRust extends RustInvokeDeps {
  calls: Array<{ channel: string; arg: unknown }>
}

/** The answer each bottle channel gets when a test scripts none. */
const DEFAULT_ANSWERS: Record<string, unknown> = {
  [RUST_ENGINE_BOTTLE_KILL_WINESERVER]: true,
  // No process of the bottle outlived its session unless a test scripts one.
  [RUST_ENGINE_BOTTLE_REAP_SURVIVORS]: {
    found: [],
    terminated: 0,
    killed: 0,
    kept: []
  },
  [RUST_ENGINE_BOTTLE_RECONCILE_MARKER]: null
}

export function createFakeBottleRust(
  deps: {
    /** Answers for channels, by name; the argument is the call's one object. */
    others?: Record<string, (arg: unknown) => unknown>
    /** Where CrossOver is, read at each lookup so a test can change it; unset answers "not installed". */
    crossoverBinDir?: () => string | undefined
  } = {}
): FakeBottleRust {
  const calls: FakeBottleRust['calls'] = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    const arg = args[0]
    calls.push({ channel, arg })
    const scripted = deps.others?.[channel]
    if (scripted) return Promise.resolve(scripted(arg))
    if (channel === RUST_ENGINE_CX_RESOLVE_BIN_DIR) {
      return Promise.resolve(deps.crossoverBinDir?.() ?? null)
    }
    if (channel in DEFAULT_ANSWERS) {
      return Promise.resolve(DEFAULT_ANSWERS[channel])
    }
    return Promise.reject(new Error(`fakeBottleRust: unexpected ${channel}`))
  }) as unknown as RustInvokeDeps['requestRustInvoke']
  return { requestRustInvoke, calls }
}
