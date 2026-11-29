import { z } from 'zod'
import type { SteamGameInfo } from 'common/types/steam'
import { steamGameInfoSchema } from 'common/types/ipc/gameInfoSchema'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMLIB_APPLY_ENRICHMENT,
  RUST_STEAMLIB_APPLY_REFRESH,
  RUST_STEAMLIB_BRIDGE_INSTALLED,
  RUST_STEAMLIB_BRIDGE_UNINSTALLED,
  RUST_STEAMLIB_INSTALL_CLEAR,
  RUST_STEAMLIB_MAC_ARCH,
  RUST_STEAMLIB_RECONCILE,
  RUST_STEAMLIB_RESUME,
  RUST_STEAMLIB_UNINSTALL_OBSERVE,
  type RustSteamLibChannel
} from 'common/types/sidecarTransport'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { isMac } from 'backend/constants/environment'
import type { ManagerDeps, SteamLibraryStateDeps } from 'backend/services/types'
import { listReadyBridgeBottleNames } from '../bridgeBottle'
import { bridgeAllowlist } from '../bridge/allowlist'
import { NUMERIC_APP_ID } from '../gameConstants'
import {
  getBottleSteamappsRoot,
  getBridgeBottleSteamappsRoot,
  isBridgeAuthoritativeForInstallState,
  type AcfSource,
  type SteamStoresDeps
} from '../library/installRoot'
import { nativeSteamRoot, pollRootsFor } from '../pollRust/rustSteamPoll'
import type { PollRoots } from '../pollRust/steamPollTypes'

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

/** `forceUninstall`: the entry is kept and marked not installed, with its install fields dropped. */
export async function steamlibInstallClear(
  deps: ShimDeps,
  appId: string
): Promise<SteamGameInfo | null> {
  return callAndApply(deps, RUST_STEAMLIB_INSTALL_CLEAR, appId, [{ appId }])
}

/** `markBridgeGameInstalled`: a completed bridge install flips the entry to installed at `installPath`. */
export async function steamlibBridgeInstalled(
  deps: ShimDeps,
  appId: string,
  installPath: string
): Promise<SteamGameInfo | null> {
  return callAndApply(deps, RUST_STEAMLIB_BRIDGE_INSTALLED, appId, [
    { appId, installPath }
  ])
}

/** `markBridgeGameUninstalled`: the entry is kept, marked not installed; Rust sends the `done` status. */
export async function steamlibBridgeUninstalled(
  deps: ShimDeps,
  appId: string
): Promise<SteamGameInfo | null> {
  return callAndApply(deps, RUST_STEAMLIB_BRIDGE_UNINSTALLED, appId, [
    { appId }
  ])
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

/**
 * The enrichment apply (D-10, RESEARCH Pitfall 3): the owner merges an enriched game's owner_meta keys into the entry
 * it holds now and pushes it. The game was built before the fetch, so it is never written whole over the live entry,
 * and an install that landed meanwhile is never reverted. The `steam_metadata` write stays with the caller until 90.
 */
export async function steamlibApplyEnrichment(
  deps: ShimDeps,
  appId: string,
  game: SteamGameInfo
): Promise<SteamGameInfo | null> {
  return callAndApply(deps, RUST_STEAMLIB_APPLY_ENRICHMENT, appId, [
    { appId, game }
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

/** What a Refresh or a reconcile answers: the `rev` it ran at and the entries it left changed, in order. */
interface FrameReply {
  rev: number
  upserts: SteamGameInfo[]
  removed?: string[]
}

const revField = z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER)

const refreshReply = z.strictObject({
  rev: revField,
  upserts: z.array(steamGameInfoSchema),
  removed: z.array(z.string()),
  needsReconcile: z.array(z.string())
})

const reconcileReply = z.strictObject({
  rev: revField,
  upserts: z.array(steamGameInfoSchema),
  surfaced: z.array(z.string()),
  flippedNative: z.array(z.string()),
  complete: z.boolean(),
  skipped: z.boolean()
})

/**
 * The call a Refresh or a reconcile makes: `callAndApply` for a reply that carries entries. The answer is validated
 * against `schema` and applied to the mirror as one frame before it is returned; one that does not match is logged by
 * channel and not applied (the owner's own frame for the same op fills the mirror anyway).
 */
async function callAndApplyFrame<
  C extends RustSteamLibChannel,
  R extends FrameReply
>(
  deps: ShimDeps,
  channel: C,
  args: RustInvokeArgsOf<C>,
  schema: z.ZodType<R>,
  syncedAt?: number
): Promise<R | null> {
  const answer = await deps.requestRustInvoke(channel, args)
  const parsed = schema.safeParse(answer)
  if (!parsed.success) {
    logWarning(
      `steam library shim: ${channel} answered a reply that is not the one it takes`,
      LogPrefix.Steam
    )
    return null
  }
  const reply = parsed.data
  deps.steamSession.libraryState.library.applyFrame({
    rev: reply.rev,
    full: false,
    upserts: reply.upserts,
    removed: reply.removed ?? [],
    ...(syncedAt !== undefined ? { syncedAt } : {})
  })
  return reply
}

/**
 * One Refresh result (`steamcm_refresh`'s games, at most 20000) and the time it finished. The owner merges by field
 * group: an entry it holds takes only the Refresh's owner_meta keys, so an install, an uninstall or an install start
 * that landed during the call (up to 150 s) cannot be reverted (79-REVIEW WR-01 and WR-04), and nothing here has to
 * overlay live install state. AppIds the owner did not hold arrive with install fields read from a snapshot: they are
 * returned for one reconcile pass.
 */
export async function steamlibApplyRefresh(
  deps: ShimDeps,
  input: { entries: SteamGameInfo[]; syncedAtMs: number }
): Promise<{ needsReconcile: string[] }> {
  const reply = await callAndApplyFrame(
    deps,
    RUST_STEAMLIB_APPLY_REFRESH,
    [input],
    refreshReply,
    input.syncedAtMs
  )
  return { needsReconcile: reply?.needsReconcile ?? [] }
}

/** What a reconcile is for (`gamelib-steamlib` `ReconcileMode`). */
type SteamLibReconcileMode = 'boot' | 'focus' | 'afterRefresh' | 'restoreLocal'

/** What a reconcile did, across every call it took. */
interface SteamLibReconcileOutcome {
  /** AppIds the boot resume surface announced. */
  surfaced: string[]
  /** AppIds whose native install the diff just found on a Mac: the caller runs the arch check for the ones with no poll. */
  flippedNative: string[]
  /** Every step ran: false when a bound or the shutdown stopped one first, or a call went unanswered. */
  complete: boolean
  /** A manifest read failed, so no entry of that call was touched. */
  skipped: boolean
}

/** The most a boot reconcile may wait for Rust: over the owner's own 10 s bound, so Rust's answer arrives first. */
const RECONCILE_BOOT_BOUND_MS = 12_000

/** A root the TS resolvers cannot name is not provisioned: it holds no copy. */
function rootOrNull(resolve: () => string): string | null {
  try {
    return resolve()
  } catch {
    return null
  }
}

/**
 * The calls one reconcile takes. One bridge root is one bottle, and a bridge title lives in its own bottle (each new
 * install gets a per-game one), so the titles are grouped by the bridge root they resolve to and each call names only
 * the titles its root can hold. Without a bridge bottle (the usual case, and every non-Mac host) that is one call.
 * With several, the call that carries the mode's own work (the boot surface, the restore-local push) takes the first
 * group and an `afterRefresh` call takes each other, so no title is decided against a root that cannot hold it.
 */
function reconcileCalls(
  deps: ManagerDeps,
  mode: SteamLibReconcileMode,
  appIds: readonly string[] | undefined
): Array<RustInvokeArgsOf<typeof RUST_STEAMLIB_RECONCILE>[0]> {
  const library = deps.steamSession.libraryState.library
  const targets = (
    mode === 'afterRefresh' ? (appIds ?? []) : [...library.keys()]
  ).filter((id) => NUMERIC_APP_ID.test(id) && id.length <= 10)
  const bottleSteamappsRoot =
    isMac && deps.steamBottle.isSteamBottleProvisioned()
      ? rootOrNull(() => getBottleSteamappsRoot(deps))
      : null
  const bridgeReady = isMac && listReadyBridgeBottleNames(deps.paths).length > 0
  const groups = new Map<string | null, string[]>()
  for (const id of targets) {
    const root = bridgeReady
      ? rootOrNull(() => getBridgeBottleSteamappsRoot(deps, id))
      : null
    groups.set(root, [...(groups.get(root) ?? []), id])
  }
  if (groups.size === 0) groups.set(null, [])
  const base = {
    inFlight: [...deps.steamSession.gameSession.nativeInstallsInFlight.keys()],
    bridgeAllowlist: bridgeAllowlist.seedIds()
  }
  const rootsOf = (bridgeSteamappsRoot: string | null): PollRoots => ({
    steamRoot: nativeSteamRoot(deps),
    bottleSteamappsRoot,
    bridgeSteamappsRoot
  })
  const scoped = groups.size > 1 || mode === 'afterRefresh'
  const calls: Array<RustInvokeArgsOf<typeof RUST_STEAMLIB_RECONCILE>[0]> = []
  let first = true
  for (const [root, ids] of groups) {
    // An afterRefresh call over no titles reads nothing: leave it out.
    if (mode === 'afterRefresh' && ids.length === 0) continue
    calls.push({
      ...base,
      roots: rootsOf(root),
      mode: first ? mode : 'afterRefresh',
      ...(scoped ? { appIds: ids } : {})
    })
    first = false
  }
  return calls
}

/** `work`, or a rejection once `ms` has passed. The timer never holds the sidecar's exit, and is cleared when the race settles. */
async function withinBound<T>(work: Promise<T>, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const bound = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => {
      reject(
        new Error(`steam library reconcile timed out after ${String(ms)}ms`)
      )
    }, ms)
    timer.unref?.()
  })
  try {
    return await Promise.race([work, bound])
  } finally {
    clearTimeout(timer)
  }
}

/**
 * The install-state diff, run by the owner (D-13): `boot` (the resume surface, then the diff), `focus` (the window
 * gained focus), `afterRefresh` (the appIds a Refresh inserted) and `restoreLocal` (push every entry, then the diff).
 * The roots and the bridge allowlist are TS-only inputs, gathered here; the in-flight native installs ride with them so
 * the surface skips a title a live install owns. Each reply is applied to the mirror as a frame. A `boot` reconcile is
 * bounded here at 12 s, over the owner's own 10 s, so a call that never answers cannot hold the sidecar's boot: it
 * rejects and the caller logs it and carries on.
 */
export async function steamlibReconcile(
  deps: ManagerDeps,
  opts: { mode: SteamLibReconcileMode; appIds?: readonly string[] }
): Promise<SteamLibReconcileOutcome> {
  const run = async (): Promise<SteamLibReconcileOutcome> => {
    const out: SteamLibReconcileOutcome = {
      surfaced: [],
      flippedNative: [],
      complete: true,
      skipped: false
    }
    for (const call of reconcileCalls(deps, opts.mode, opts.appIds)) {
      const reply = await callAndApplyFrame(
        deps,
        RUST_STEAMLIB_RECONCILE,
        [call],
        reconcileReply
      )
      if (!reply) {
        out.complete = false
        continue
      }
      out.surfaced.push(...reply.surfaced)
      out.flippedNative.push(...reply.flippedNative)
      out.complete &&= reply.complete
      out.skipped ||= reply.skipped
    }
    return out
  }
  return opts.mode === 'boot'
    ? withinBound(run(), RECONCILE_BOOT_BOUND_MS)
    : run()
}
