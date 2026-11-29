import { z } from 'zod'
import type { SteamGameInfo } from 'common/types/steam'
import { steamGameInfoSchema } from 'common/types/ipc/gameInfoSchema'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMLIB_RESUME,
  type RustSteamLibChannel
} from 'common/types/sidecarTransport'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'

/**
 * The typed async shims over Rust's Steam library owner (`gamelib-steamlib`, Phase 89, D-01, D-02, D-10). The install
 * and resume field groups were written by TS functions that edited the sidecar's map and its store; from 89-14 Rust
 * persists the library, so each of those writers is one call to the owner here. 89-17 and 89-19 add the shims of the
 * other groups to this file.
 *
 * Each shim is exactly one `callAndApply` carrying one typed `RUST_STEAMLIB_*` channel: the owner answers
 * `{ rev, entry }` (the `rev` its frame was queued at and the entry the op left, `null` when the owner holds no such
 * entry), and the reply is applied to the sidecar's mirror before the promise resolves (D-02). A caller that awaits a
 * shim therefore reads its own write back from `libraryState.library`. The owner's `steamLibraryChanged` frame for the
 * same op crosses this reply on the pipe; the mirror keeps whichever carries the newer `rev` per app, so neither
 * order can regress an entry (RESEARCH Pitfall 4).
 *
 * A shim awaits Rust, so it must never be awaited inside the native single-flight guard
 * (`nativeInstallsInFlight`'s check-then-register stays synchronous, RESEARCH Pitfall 1). Each shim is scheduled for
 * deletion in `steamLibShimSchedule.test.ts` (Phase 90 moves the TS callers into Rust).
 *
 * No timer, no handle and nothing at load (the sidecar exit contract).
 */

/** What every `{ rev, entry }` op answers. Strict, like the frames: a reply that does not match is not applied. */
const opReply = z.strictObject({
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  entry: steamGameInfoSchema.nullable()
})

/** What a shim needs: the one rustInvoke call and the mirror the reply lands in. */
type ShimDeps = RustInvokeDeps & SteamLibraryStateDeps

/**
 * The one call every shim makes: send `args` on `channel`, validate the `{ rev, entry }` answer, apply it to the
 * mirror, then return the entry. A rejection from Rust propagates (there is no TS fallback, D-16); an answer that is
 * not `{ rev, entry }` is logged by kind and not applied, because the frame the owner queued for the same op fills the
 * mirror anyway.
 */
async function callAndApply<C extends RustSteamLibChannel>(
  deps: ShimDeps,
  channel: C,
  appId: string,
  args: RustInvokeArgsOf<C>
): Promise<SteamGameInfo | null> {
  const answer = await deps.requestRustInvoke(channel, args)
  const parsed = opReply.safeParse(answer)
  if (!parsed.success) {
    logWarning(
      `steam library shim: ${channel} answered a reply that is not { rev, entry }`,
      LogPrefix.Steam
    )
    return null
  }
  const { rev, entry } = parsed.data
  deps.steamSession.libraryState.library.applyReply(rev, appId, entry)
  return entry
}

/** One resume-group op (`markStarted` writes the crash breadcrumb; the rest clear or flag it). */
export type SteamLibResumeOp =
  | {
      op: 'markStarted'
      targetSteamappsDir: string
      installdir: string
      installedAtStart: boolean
    }
  | { op: 'clear' | 'markIncomplete' | 'clearPending' }

/**
 * The resume group: the install-start breadcrumb and the resumable flag. `markStarted` persists immediately in Rust
 * (260821-rb5), so awaiting it before the download starts leaves the breadcrumb on disk for a kill -9 a moment later.
 */
export async function steamlibResume(
  deps: ShimDeps,
  appId: string,
  resumeOp: SteamLibResumeOp
): Promise<SteamGameInfo | null> {
  return callAndApply(deps, RUST_STEAMLIB_RESUME, appId, [
    { appId, ...resumeOp }
  ])
}
