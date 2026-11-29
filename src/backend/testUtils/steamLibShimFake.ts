/**
 * A recording `requestRustInvoke` for the `steamlib_*` channels, with scripted replies (Phase 89, 89-16).
 *
 * A suite that drives a converted Steam library writer no longer asserts the map or the store after the write: the
 * behaviour is Rust's and lives in the owner's goldens. It asserts the shim call (channel and args) and the mirror
 * after the reply it scripted. `createSteamLibShimFake()` is that transport:
 *
 * - `requestRustInvoke` records `{ channel, args }` in `calls` and answers from the channel's scripted reply;
 * - `reply(channel, fn)` scripts it: `fn(args)` returns the answer, or a promise of it (a rejected one is a Rust
 *   failure);
 * - the two session channels (89-18) answer from a small owner double of their own: `steamlib_bridge_failed` keeps the
 *   set (`bridgeFailedIds()`) and answers the app's flag at a rising rev, and `steamlib_session_native` answers the
 *   flags of an app it has no registers for (a test that needs the registers has the Rust goldens);
 * - with no script any other op answers `{ rev, entry: null }`, the rev drawn from the same rising counter the seed helper
 *   uses (`nextSteamLibraryTestRev`), so a fake reply is newer than every seed before it and a seed after it is not
 *   dropped as stale.
 *
 * Plain object, no jest APIs, no timers, nothing at load.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { nextSteamLibraryTestRev } from './steamLibrarySeed'

/** One recorded call. */
interface SteamLibShimCall {
  channel: string
  args: readonly unknown[]
}

export interface SteamLibShimFake {
  /** The `requestRustInvoke` to put in a suite's deps. */
  requestRustInvoke: (
    channel: string,
    args: readonly unknown[]
  ) => Promise<unknown>
  /** Every call, in order. */
  readonly calls: SteamLibShimCall[]
  /** Script `channel`'s answer; a later call replaces it. */
  reply(channel: string, fn: (args: readonly unknown[]) => unknown): void
  /** The calls on `channel`. */
  callsOn(channel: string): SteamLibShimCall[]
  /** The appIds the owner double holds in the bridge-failed set, in the order they were marked. */
  bridgeFailedIds(): string[]
  /** Empties the owner double's bridge-failed set (a suite's reset between cases; the mirror is the suite's to reset). */
  resetBridgeFailed(): void
}

export function createSteamLibShimFake(): SteamLibShimFake {
  const calls: SteamLibShimCall[] = []
  const scripts = new Map<string, (args: readonly unknown[]) => unknown>()
  const bridgeFailed = new Set<string>()
  return {
    calls,
    requestRustInvoke: async (channel, args) => {
      calls.push({ channel, args })
      const script = scripts.get(channel)
      if (script) return script(args)
      if (channel === 'steamlib_bridge_failed') {
        const { appId, op } = args[0] as { appId: string; op: 'mark' | 'clear' }
        if (op === 'mark') bridgeFailed.add(appId)
        else bridgeFailed.delete(appId)
        return {
          rev: nextSteamLibraryTestRev(),
          inFlight: false,
          aborted: false,
          bridgeFailed: bridgeFailed.has(appId)
        }
      }
      if (channel === 'steamlib_session_native') {
        const { appId } = args[0] as { appId: string }
        return {
          rev: nextSteamLibraryTestRev(),
          inFlight: false,
          aborted: false,
          bridgeFailed: bridgeFailed.has(appId)
        }
      }
      return { rev: nextSteamLibraryTestRev(), entry: null }
    },
    reply: (channel, fn) => {
      scripts.set(channel, fn)
    },
    callsOn: (channel) => calls.filter((c) => c.channel === channel),
    bridgeFailedIds: () => [...bridgeFailed],
    resetBridgeFailed: () => bridgeFailed.clear()
  }
}

/**
 * A `requestRustInvoke` that sends every `steamlib_*` channel to `fake` and everything else to `base`: for a suite
 * whose deps already carry a transport for the other channels (the steamfiles stub, the safety fake, a depot stub).
 */
export function routeSteamLib(
  fake: SteamLibShimFake,
  base: RustInvokeDeps['requestRustInvoke']
): RustInvokeDeps['requestRustInvoke'] {
  const route = (channel: string, args: readonly unknown[]) =>
    channel.startsWith('steamlib_')
      ? fake.requestRustInvoke(channel, args)
      : (base as (c: string, a: readonly unknown[]) => Promise<unknown>)(
          channel,
          args
        )
  return route as RustInvokeDeps['requestRustInvoke']
}
