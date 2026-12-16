import {
  RUST_SIDELOAD_STOP,
  RUST_SIDELOAD_UNINSTALL
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The sideload game transport (Phase 92.3, 92.3-06, D-12, D-21): the thin sideload router's calls (92.3-09) reach the sideload ops Rust
 * owns (`gamelib-sideload`, wired in 92.3-06) through the shims here, one per channel. Each body is one returned typed call (the 86 shape
 * rule, `checkShimShape`); `sideloadShimSchedule.test.ts` pins that and the phase that deletes each shim (98, with the router pair).
 *
 * Every answer is `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript
 * fallback (D-13, 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller.
 * Nothing in this file holds state, a timer or work at import (the sidecar exit contract).
 *
 * Every argument list is the channel's own zod tuple (`RustInvokeArgsOf`), so a tuple change is a type error here.
 */

/** The positional arguments a call on channel `C` sends: the channel's own zod tuple. */
type Args<
  C extends typeof RUST_SIDELOAD_STOP | typeof RUST_SIDELOAD_UNINSTALL
> = RustInvokeArgsOf<C>

/**
 * The thin router's `stop`: the tracked kill of the named game's run and, for a game under wine, its wine run and wineserver. Best effort
 * in Rust; an app the library lacks touches nothing and answers `null`. Bounded.
 */
export async function sideloadStop(
  deps: RustInvokeDeps,
  appName: string
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_SIDELOAD_STOP, [appName])
}

/**
 * The thin router's `uninstall`: `[{ appName, deleteFiles?, knownInstalls?, protectedRoots?, knownTitles? }]`. The game's folder is
 * removed (when asked) only through the `gamelib-safety` guard under the census; a census that could not be read (`knownInstalls: null`
 * or left out) refuses and deletes nothing. Answers `{ stdout, stderr }` with `refused` or `failed` set when it did not go through.
 * Unbounded.
 */
export async function sideloadUninstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_SIDELOAD_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_SIDELOAD_UNINSTALL, args)
}
