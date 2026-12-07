/**
 * The never-rejecting caller of `engine_bottle_reap_survivors` (debug orphan-winedevice-stale-claim). The one-call shim
 * is `requestBottleReap` in `enginewine/bottles.ts`; the callers here need two more things that a shim may not do: a
 * typed reply, and the guarantee that a refused or failed call is only a warning, because the stop or the launch that
 * asked must go on.
 *
 * `wineserver -k` signals the bottle's wineserver, so when the server is already gone it reaches nothing, and its
 * clients (the HID-hosting `winedevice.exe` above all, which ignores SIGTERM) carry on as orphans that keep Mac Steam's
 * game tracker, and so the account's "playing" claim, open. Rust ends them (`gamelib-engine` `bottles/reap.rs`).
 */
import { requestBottleReap } from 'backend/enginewine/bottles'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logWarning, LogPrefix } from 'backend/logger'

/** What `engine_bottle_reap_survivors` answers: every member of the bottle it found, and what it did to them. */
export interface ReapSurvivorsReply {
  found: Array<{ pid: number; name: string }>
  /** Members that left inside the grace after SIGTERM. */
  terminated: number
  /** Members that ignored SIGTERM and were SIGKILLed. */
  killed: number
  /** `idle-only`: the names of the members that are not Wine plumbing; nothing was signalled when there are any. */
  kept: string[]
}

/**
 * Ends the Wine processes of `bottleName` that outlived its session. `scope: 'all'` is for a caller whose own
 * `wineserver -k` has just declared the prefix dead; `'idle-only'` leaves a game, a launcher or a user's `winecfg`
 * alone and ends the bottle only while nothing but Wine plumbing is left in it; `'observe'` ends nothing and only
 * reports what the bottle holds (`found`). Resolves `undefined` after a warning when the call is refused or fails.
 * Never rejects.
 */
export async function reapBottleSurvivors(
  deps: RustInvokeDeps,
  bottleName: string,
  options: { scope: 'all' | 'idle-only' | 'observe'; graceMs?: number }
): Promise<ReapSurvivorsReply | undefined> {
  try {
    const reply = (await requestBottleReap(
      deps,
      bottleName,
      options.scope,
      options.graceMs
    )) as Partial<ReapSurvivorsReply> | null | undefined
    if (!reply || !Array.isArray(reply.found)) return undefined
    return {
      found: reply.found,
      terminated: reply.terminated ?? 0,
      killed: reply.killed ?? 0,
      kept: Array.isArray(reply.kept) ? reply.kept : []
    }
  } catch (error) {
    logWarning(
      [
        `reapBottleSurvivors: the call for bottle "${bottleName}" failed`,
        error
      ],
      LogPrefix.Steam
    )
    return undefined
  }
}
