import { z } from 'zod'
import type { SteamGameInfo } from 'common/types/steam'
import { steamGameInfoSchema } from 'common/types/ipc/gameInfoSchema'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMLIB_INSTALL_CLEAR,
  RUST_STEAMLIB_MAC_ARCH,
  RUST_STEAMLIB_UNINSTALL_OBSERVE,
  type RustSteamLibChannel
} from 'common/types/sidecarTransport'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import {
  isBridgeAuthoritativeForInstallState,
  type AcfSource,
  type SteamStoresDeps
} from '../library/installRoot'
import { pollRootsFor } from '../pollRust/rustSteamPoll'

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
 * deletion in `steamLibShimSchedule.test.ts` (Phase 90 moves the TS callers into Rust). The reconcile shim went with
 * `installReconcile.ts` at 98.2-20: the diff's callers are Rust's.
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

/** `forceUninstall`: the entry is kept and marked not installed, with its install fields dropped. */
export async function steamlibInstallClear(
  deps: ShimDeps,
  appId: string
): Promise<SteamGameInfo | null> {
  return callAndApply(deps, RUST_STEAMLIB_INSTALL_CLEAR, appId, [{ appId }])
}

/**
 * `pollUninstallOnce`: one look at an uninstall on `source`. The roots are TS-only inputs (the bottle resolvers), so
 * they are gathered first and the one call carries them; Rust reads the manifests, picks a surviving copy, flips the
 * badge and sends the toast and the `done` status. Whether the bridge copy alone decides `is_installed` for this title
 * is the other TS-only input and rides with the roots.
 */
export async function steamlibUninstallObserve(
  deps: ShimDeps & SteamStoresDeps & Parameters<typeof pollRootsFor>[0],
  appId: string,
  source: AcfSource
): Promise<SteamGameInfo | null> {
  const roots = pollRootsFor(deps, appId, source)
  const bridgeAuthoritative = isBridgeAuthoritativeForInstallState(deps, appId)
  return callAndApply(deps, RUST_STEAMLIB_UNINSTALL_OBSERVE, appId, [
    { appId, source, roots, bridgeAuthoritative }
  ])
}

/** One Mac arch op (`gamelib-steamlib` `mac_arch.rs`): the gate, the Mach-O verdict and the known-fix seed. */
export type SteamLibMacArchOp =
  | { op: 'check'; source: AcfSource }
  | { op: 'verdict'; verdict: '32' | '64' }
  | { op: 'seedKnownFix'; saysMac32: boolean }

/**
 * What a Mac arch op answers: `check` says whether a Mach-O probe is worth running (`{ needed }`); `verdict` and
 * `seedKnownFix` answer the entry they left (`{ entry }`, `null` when the owner holds no such entry, or when the reply
 * was not one this takes: the owner's own frame fills the mirror anyway).
 */
export type SteamLibMacArchAnswer =
  | { needed: boolean }
  | { entry: SteamGameInfo | null }

const macArchCheckReply = z.strictObject({ needed: z.boolean() })

/**
 * The call a Mac arch op makes: `callAndApply`'s, for a channel whose `check` answers a boolean and whose other two ops
 * answer `{ rev, entry }`. A `check` answer applies nothing; an entry reply is applied to the mirror before it returns.
 */
async function callAndApplyMacArch<C extends RustSteamLibChannel>(
  deps: ShimDeps,
  channel: C,
  appId: string,
  args: RustInvokeArgsOf<C>
): Promise<SteamLibMacArchAnswer> {
  const answer = await deps.requestRustInvoke(channel, args)
  const check = macArchCheckReply.safeParse(answer)
  if (check.success) return { needed: check.data.needed }
  const parsed = opReply.safeParse(answer)
  if (!parsed.success) {
    logWarning(
      `steam library shim: ${channel} answered a reply that is not { needed } or { rev, entry }`,
      LogPrefix.Steam
    )
    return { entry: null }
  }
  const { rev, entry } = parsed.data
  deps.steamSession.libraryState.library.applyReply(rev, appId, entry)
  return { entry }
}

/**
 * The Mac arch group (D-04, D-28): `check` asks whether the Mach-O probe is needed, `verdict` hands the owner the probe's
 * answer (it writes the entry and `steam_metadata`, reports the known fix and sends the `steamMacArchVerdict` frame the
 * i386 prompt starts from), and `seedKnownFix` hands it the TS's `knownFixSaysMac32` answer (the catalogue is TS until
 * Phase 90). The probe itself is a `steampoll_mac_arch_verdict` call the caller makes between `check` and `verdict`.
 */
export async function steamlibMacArch(
  deps: ShimDeps,
  appId: string,
  macArchOp: SteamLibMacArchOp
): Promise<SteamLibMacArchAnswer> {
  return callAndApplyMacArch(deps, RUST_STEAMLIB_MAC_ARCH, appId, [
    { appId, ...macArchOp }
  ])
}
