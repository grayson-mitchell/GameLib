// Phase 21 Plan 09 — real implementation of the resolveSteamInstallTarget /
// listSteamLibraryTargets seam Plan 07 stubbed out.
//
// D-08: a native Steam install must land in an EXISTING Steam-registered
// library folder's steamapps/ — Steam only "adopts" an .acf it discovers
// inside a library it already knows about (libraryfolders.vdf). An override
// path is honoured only when it resolves to exactly one of those registered
// folders; anything else silently falls back to the primary library rather
// than writing into an arbitrary/unregistered location (T-21-17). This module
// never mutates libraryfolders.vdf — it only reads via getSteamLibraries(deps).
//
// D-09: single-library installs see zero friction (no override needed,
// primary is picked automatically); multi-library installs get an override
// picker (frontend, this plan's Task 2) populated from
// listSteamLibraryTargets(deps), defaulting to the primary library.

import { isAbsolute, join, relative, resolve, sep } from 'path'
import type { InstallArgs } from 'common/types'
import { getSteamLibraries, type SteamLibrariesDeps } from 'backend/utils'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  isPublicOnlyEntry,
  type AnonymousClientSlice
} from './session/anonPics'
import type { SteamUserSliceDeps } from 'backend/services/types'
import {
  withTimeout,
  STEAM_PICS_TIMEOUT_MS,
  STEAM_INSTALLDIR_CONNECT_TIMEOUT_MS
} from './withTimeout'
import { readAcfInstalldir } from './acfInstalldir'
import { NUMERIC_APP_ID } from './gameConstants'

/** Numeric-only guard for appId before any PICS lookup (T-21-05 — reused from
 *  games.ts's buildSteamProtocolUrl / bottle.ts's dispatchToBottledSteam). */

/** Safe fallback installdir prefix used when PICS returns nothing usable, or
 *  when it returns a hostile value (T-21-01). Never derived from unsanitized
 *  input — appId itself is guarded by NUMERIC_APP_ID before it can reach here. */
const FALLBACK_INSTALLDIR_PREFIX = 'app_'

// Not exported: used only within this module (ts-prune / `pnpm find-deadcode`
// flagged the previously-exported form as a used-in-module finding -- no
// external consumer references it; only the return type of
// resolveSteamInstallTarget below, in this same file).
interface SteamInstallTarget {
  targetSteamappsDir: string
  installdir: string
  /** D-04 (second half): true when PICS returned no usable `config.installdir`
   *  (absent or blank) and sanitizeInstalldir's branch 1 fallback fired — the
   *  install lands in `app_<id>` rather than a human-readable directory name.
   *  Not an error (the install itself proceeds normally); surfaced so the
   *  caller can log/report the non-portable layout once, rather than the
   *  fact silently disappearing after this seam. Omitted (not `false`) when
   *  the PICS-supplied name was used as-is. */
  installdirFallbackUsed?: boolean
}

/** One registered Steam library, as surfaced to the frontend override picker
 *  (D-09) and consumed internally by resolveSteamInstallTarget's override
 *  matching. `path` is the library ROOT (getSteamLibraries(deps)'s own return
 *  shape), `steamappsDir` is the actual depot-download target directory. */
// Not exported: verified to have no importer anywhere -- the frontend's
// InstallModal/SteamDialog/installTarget.ts declares a structurally-identical
// SteamLibraryTarget of its own (its own comment says "Declared locally, not imported
// from" this type), and its only cross-file mention of this name is that comment, not an
// import (`pnpm find-deadcode` / ts-prune flagged the previously-exported form as an
// over-broad `export` keyword).
interface SteamLibraryTarget {
  path: string
  steamappsDir: string
  isPrimary: boolean
}

/** Narrow, ADDITIONAL view of PICS appinfo's `config.installdir` field — not
 *  part of depot/select.ts's own SteamAppInfo (which only needs
 *  depots/extended). Widened locally here purely to read the installdir,
 *  mirroring depot.ts's own AppCommonName pattern for `common.name`. */
interface AppInstallDirInfo {
  config?: { installdir?: string }
}

/**
 * Every registered Steam library (getSteamLibraries(deps) — read-side only,
 * libraryfolders.vdf), primary first. Used both by resolveSteamInstallTarget's
 * default/override logic and by the frontend override picker IPC handler.
 */
export async function listSteamLibraryTargets(
  deps: SteamLibrariesDeps
): Promise<SteamLibraryTarget[]> {
  const libraries = await getSteamLibraries(deps)
  return libraries.map((path, index) => ({
    path,
    steamappsDir: join(path, 'steamapps'),
    isPrimary: index === 0
  }))
}

/**
 * Builds a safe fallback installdir from appId — used both when PICS returns
 * nothing usable AND when appId itself is non-numeric/hostile (T-21-05), so
 * the fallback itself is never a vector even though appId is untrusted input
 * at this point. Strips everything except [a-zA-Z0-9_-] (no `.` survives
 * either, so `..` traversal can never be reconstructed from the leftovers).
 */
function safeFallbackId(appId: string): string {
  const sanitized = appId.replace(/[^a-zA-Z0-9_-]/g, '_')
  return sanitized || 'unknown'
}

/**
 * Thrown when a PICS/ACF-sourced installdir either matches the narrow
 * denylist below or, once resolved against the install root, escapes it
 * (D-02/D-04 — a security event, not a fallback trigger). The message
 * always names the rejected candidate VERBATIM and always contains the word
 * "traversal", so depotErrors.ts's existing `/traversal/i` classifier
 * branch renders it as "The download contained an unsafe file path and was
 * stopped." with no change to that module. The message deliberately never
 * includes the RESOLVED absolute path (T-21-14 — never surface an internal
 * path to the user), only the untrusted candidate string itself.
 */
export class UnsafeInstalldirError extends Error {}

/**
 * Narrow explicit denylist (D-02, defense in depth — the containment check
 * below is the property actually wanted): path separators, a `..` segment,
 * a leading or trailing dot, and any ASCII control character. Two entries
 * are kept BEYOND D-02's literal four-item list, both zero-cost against
 * real Steam installdirs and both closing a documented attack vector the
 * deleted positive-whitelist predecessor of this function used to cover:
 *   - `:` — a Windows drive-relative candidate (`C:foo`) contains no
 *     separator and, on this dev/CI platform's POSIX path.resolve, would
 *     pass the containment check cleanly (a bare "C:foo" segment is just a
 *     literal child of the root here). On a REAL Windows deployment,
 *     path.win32.resolve's drive-relative handling is exactly the escape
 *     T-21-14-03 named. Steam itself never emits a colon in a real
 *     installdir (this phase's own measurement), so rejecting it costs
 *     nothing.
 *   - `"` — a literal quote could otherwise reach depot/manifest.ts's ACF
 *     writer; that writer already has its own `vdfEscape` (backslash+quote
 *     escaping) as the authoritative defense, so this is redundant-by-design
 *     defense in depth, kept because two independent tests (WR-04) already
 *     pinned it and Steam never emits a quote in a real installdir either.
 *
 * The old positive character-class whitelist this replaces excluded both of
 * these plus ordinary punctuation like the apostrophe — REQ-37-06's defect.
 */
const INSTALLDIR_DENYLIST = /[/\\]|\.\.|^\.|\.$|[\x00-\x1F\x7F]|:|"/ // eslint-disable-line no-control-regex

/**
 * Sanitizes a PICS/ACF-sourced installdir (T-21-01, D-02/D-03/D-04).
 * Acceptability is decided by CONTAINMENT against the resolved install
 * root — resolve the candidate against `steamapps/common` and verify with
 * `relative()` that the result neither escapes upward nor becomes absolute,
 * exactly the property depot.ts's own `resolveContainedPath` already
 * enforces and is already tested against traversal. The denylist above is
 * defence in depth, not the primary control, so ordinary filename
 * punctuation — apostrophes, ampersands, parentheses — reaches here and
 * passes unchanged; only a real escape or denylisted shape is rejected.
 *
 * Two DIFFERENT events, deliberately NOT conflated (D-04):
 *   - an ABSENT or blank candidate is an operational event — PICS legitimately
 *     has nothing to say about this appId's installdir. This branch NEVER
 *     throws (an install-location lookup must not hard-fail a whole install
 *     over a cosmetic directory name) but DOES log at WARNING naming the
 *     appId and the fallback, closing the gap that let `Wasteland`/259130
 *     silently redirect into `app_259130` with no log at all.
 *   - a denylisted or non-contained candidate is a SECURITY event — a
 *     hostile PICS response (or a planted on-disk ACF) attempting to direct
 *     writes outside the install root. This branch THROWS
 *     UnsafeInstalldirError; the caller must abort the install rather than
 *     silently substituting a fallback.
 *
 * No fs call happens in this function — `resolve`/`relative` are pure path
 * arithmetic, so this check runs before anything touches disk.
 *
 * Exported for reuse by library.ts's startup-resume path
 * (buildResumeFinalizeOpts, 23-code-review WR-03 gap closure) — that path
 * reads installdir directly off the on-disk ACF (attacker-writable if they
 * can already write into steamapps/) with no equivalent guard of its own;
 * this is the single sanitizer both callers must funnel through (D-03) so
 * they can never silently diverge on this discipline. depot.ts's own
 * per-file `resolveContainedPath` remains the backstop for individual
 * filenames beneath the installdir this function approves.
 */
/**
 * The safe, deterministic `app_<id>` fallback directory name — the SAME
 * shape sanitizeInstalldir returns for an absent/blank candidate. Exported
 * so a caller that has ALREADY rejected a hostile candidate itself (e.g.
 * library.ts's buildResumeFinalizeOpts, which needs this name for its own
 * honest-empty degrade shape after catching an UnsafeInstalldirError) can
 * reuse the exact same naming without re-deriving it or triggering another
 * "absent or blank" log line that would misdescribe a security rejection as
 * a missing value.
 */
export function fallbackInstalldirFor(appId: string): string {
  return `${FALLBACK_INSTALLDIR_PREFIX}${safeFallbackId(appId)}`
}

export function sanitizeInstalldir(
  candidate: string | undefined,
  appId: string,
  steamappsDir: string
): string {
  const fallback = fallbackInstalldirFor(appId)

  if (!candidate || !candidate.trim()) {
    logWarning(
      `SteamGame: PICS returned no usable installdir for appId ${appId} (absent or blank), using fallback "${fallback}"`,
      LogPrefix.Steam
    )
    return fallback
  }

  if (INSTALLDIR_DENYLIST.test(candidate)) {
    throw new UnsafeInstalldirError(
      `SteamGame: rejected unsafe PICS installdir "${candidate}" for appId ${appId} (denylisted shape — traversal/separator/dot/control-char/colon/quote)`
    )
  }

  const installRoot = resolve(steamappsDir, 'common')
  const dest = resolve(installRoot, candidate)
  const rel = relative(installRoot, dest)
  // Compares the first segment since quick 261204-9n7. INSTALLDIR_DENYLIST
  // above already refuses a `..` run and a leading dot, so this is the
  // containment backstop; the name policy (T-21-01) is unchanged.
  if (rel.split(sep)[0] === '..' || isAbsolute(rel)) {
    throw new UnsafeInstalldirError(
      `SteamGame: rejected unsafe PICS installdir "${candidate}" for appId ${appId} (traversal — escapes the install root)`
    )
  }

  return candidate
}

/**
 * Reads appinfo.config.installdir via PICS. Phase 54 (ROADMAP SC2): the read
 * goes over the shared ANONYMOUS client first, which can never sign Mac
 * Steam's Friends session out. License-gated apps answer anonymously with a
 * `public_only` subset that has no `config`; for those (or when the anonymous
 * connect fails) the lookup falls back to an authenticated session ONLY if one
 * is already open (`acquireOpenAuthenticated`, which never logs on). With
 * neither, it returns `undefined` and sanitizeInstalldir turns that into a safe
 * appId-derived name. Never throws: an install-location lookup must not
 * hard-fail the whole install over a cosmetic directory-name mismatch.
 */
async function fetchInstalldir(
  deps: AnonymousClientSlice & SteamUserSliceDeps<'acquireOpenAuthenticated'>,
  appId: string
): Promise<string | undefined> {
  if (!NUMERIC_APP_ID.test(appId)) {
    logWarning(
      `SteamGame: rejected non-numeric appId "${appId}" during install-location resolution`,
      LogPrefix.Steam
    )
    return undefined
  }

  const numericAppId = Number(appId)
  const start = Date.now()

  let anonymous: Awaited<
    ReturnType<AnonymousClientSlice['anonymousClient']['get']>
  > = null
  try {
    anonymous = await withTimeout(
      deps.anonymousClient.get('installdir'),
      STEAM_INSTALLDIR_CONNECT_TIMEOUT_MS,
      'fetchInstalldir anonymous connect'
    )
  } catch (err) {
    logWarning(
      `SteamGame: anonymous connect failed while resolving installdir for appId ${appId}: ${String(err)}`,
      LogPrefix.Steam
    )
  }

  if (anonymous) {
    const answer = await queryInstalldir(anonymous, numericAppId, appId)
    if (answer.installdir !== undefined && !answer.publicOnly) {
      logInfo(
        `[Timing] fetchInstalldir: anonymous getProductInfo for appId ${appId} took ${Date.now() - start}ms`,
        LogPrefix.Steam
      )
      return answer.installdir
    }
  }

  const open = await deps.steamUser.acquireOpenAuthenticated('user-install')
  if (open) {
    try {
      const answer = await queryInstalldir(open.client, numericAppId, appId)
      return answer.installdir
    } finally {
      open.release()
    }
  }

  logInfo(
    `SteamGame: installdir for appId ${appId} unavailable anonymously (public_only) and no open Steam session, using the fallback name`,
    LogPrefix.Steam
  )
  return undefined
}

interface InstalldirAnswer {
  installdir?: string
  publicOnly: boolean
}

/** One bounded PICS read; a reject or timeout counts as public-only. */
async function queryInstalldir(
  client: {
    getProductInfo(
      apps: number[],
      packages: number[],
      inclTokens?: boolean
    ): Promise<{ apps?: Record<number, unknown> }>
  },
  numericAppId: number,
  appId: string
): Promise<InstalldirAnswer> {
  try {
    // G-30-02 (30-07): bounded so a stale-but-present CM socket rejects
    // within STEAM_PICS_TIMEOUT_MS instead of parking this await forever.
    const { apps } = await withTimeout(
      client.getProductInfo([numericAppId], [], true),
      STEAM_PICS_TIMEOUT_MS,
      'fetchInstalldir getProductInfo'
    )
    const entry = apps?.[numericAppId] as { appinfo?: unknown } | undefined
    const appinfo = entry?.appinfo as AppInstallDirInfo | undefined
    return {
      installdir: appinfo?.config?.installdir,
      publicOnly: isPublicOnlyEntry(entry)
    }
  } catch (err) {
    logWarning(
      `SteamGame: failed to read PICS installdir for appId ${appId}: ${String(err)}`,
      LogPrefix.Steam
    )
    return { publicOnly: true }
  }
}

/**
 * Resolves an override path (InstallArgs.path) against the registered
 * libraries. D-08: an override is honoured ONLY when path.resolve()'d it
 * matches exactly one registered library's own resolved path — comparison by
 * resolve(), never join()/string-prefix, so a relative-segment trick can't
 * smuggle a match (the Phase 18 "path.join is not containment" lesson applies
 * identically here). An empty/blank override (the byte-for-byte default the
 * legacy single-library call site still sends) or a non-matching override
 * both fall back to the primary library — Steam install targets are NEVER an
 * arbitrary unregistered path, silently or otherwise (T-21-17).
 */
function resolveOverride(
  overridePath: string | undefined,
  libraries: SteamLibraryTarget[]
): SteamLibraryTarget {
  const primary = libraries.find((lib) => lib.isPrimary) ?? libraries[0]
  if (primary === undefined) {
    throw new Error('resolveOverride: no Steam libraries registered')
  }
  if (!overridePath || !overridePath.trim()) {
    return primary
  }
  const resolvedOverride = resolve(overridePath)
  const match = libraries.find((lib) => resolve(lib.path) === resolvedOverride)
  if (!match) {
    logWarning(
      `SteamGame: rejected install-path override "${overridePath}" — not a registered Steam library, defaulting to primary library "${primary.path}"`,
      LogPrefix.Steam
    )
    return primary
  }
  return match
}

/**
 * quick 261105-ord: the registered Steam library ROOT an install override maps
 * to (D-08 rule via resolveOverride), or undefined when there are no libraries.
 * Used to hand Steam's own InstallApp a folder it already knows.
 */
export async function resolveSteamLibraryRoot(
  deps: SteamLibrariesDeps,
  overridePath?: string
): Promise<string | undefined> {
  const libraries = await listSteamLibraryTargets(deps)
  if (!libraries.length) return undefined
  return resolveOverride(overridePath, libraries).path
}

/**
 * Resolves the steamapps dir + installdir a depot download should target.
 * Replaces Plan 07's first-library stub: default is the primary registered
 * library (D-09 zero-friction), an `args.path` override is honoured only
 * when it matches a registered library (D-08), and installdir is derived
 * from PICS `config.installdir`, sanitized against traversal (T-21-01).
 */
export async function resolveSteamInstallTarget(
  deps: SteamLibrariesDeps &
    AnonymousClientSlice &
    SteamUserSliceDeps<'acquireOpenAuthenticated'>,
  appId: string,
  args: InstallArgs
): Promise<SteamInstallTarget> {
  // [Timing] debug/steam-install-slow-start: total duration of this seam,
  // reported below. Temporary instrumentation.
  const start = Date.now()
  const libraries = await listSteamLibraryTargets(deps)
  if (!libraries.length) {
    throw new Error(
      `resolveSteamInstallTarget: no registered Steam libraries found for appId ${appId}`
    )
  }

  const target = resolveOverride(args?.path, libraries)

  // quick-260909-pym: prefer an existing on-disk ACF over PICS. The ACF is
  // the on-disk TRUTH for where this app already lives — app_257350,
  // app_25900 and app_402060 are live installs whose OWN ACFs name those
  // directories with StateFlags=4. PICS-first would name a reinstall of one
  // of them by its Steam store title and create a SECOND directory beside
  // the live one, reproducing this very defect from the other direction and
  // defeating reconciliation (reconciledSkipped=0). ACF-first makes those
  // reinstalls land back in the directory that already holds the bytes, and
  // is what keeps hard constraint 4 satisfiable without any migration code.
  // When an ACF is found, the PICS/connect round-trip is skipped entirely
  // (RED-3) — a reinstall pays no cold connect at all.
  const acfInstalldir = await readAcfInstalldir(
    deps,
    target.steamappsDir,
    appId
  )
  const usingAcf = Boolean(acfInstalldir && acfInstalldir.trim())
  const candidate = usingAcf
    ? acfInstalldir
    : await fetchInstalldir(deps, appId)
  logInfo(
    `SteamGame: resolving installdir for appId ${appId} from ${usingAcf ? 'acf' : 'pics'}`,
    LogPrefix.Steam
  )
  // D-04 (second half): branch 1 of sanitizeInstalldir (absent/blank
  // candidate) is the ONLY fallback trigger left — everything else either
  // passes through unchanged or throws. Determined here, independently of
  // sanitizeInstalldir's own return value, so its string-returning contract
  // stays unchanged for its OTHER caller (library.ts's
  // buildResumeFinalizeOpts, which has no use for this flag). Recomputed
  // from the FINALLY-CHOSEN candidate (ACF or PICS), not just the PICS one —
  // keying this to picsInstalldir alone would report `true` on every
  // ACF-sourced resolve and lie to games.ts's "installed to fallback
  // directory" warning.
  const installdirFallbackUsed = !candidate || !candidate.trim()
  // D-04: sanitizeInstalldir may THROW UnsafeInstalldirError on a
  // containment/denylist violation — deliberately NOT caught here, for
  // EITHER source. The caller (games.ts's runNativeDepotDownload) is the
  // one place that must turn this into an honest security-abort
  // {status:'error'} rather than a silent fallback write. An ACF is
  // attacker-writable by anyone who can already write into steamapps/
  // (T-pym-01), which is exactly why this is the one shared sanitizer both
  // the ACF and PICS candidate must funnel through — no ACF-only bypass.
  const installdir = sanitizeInstalldir(candidate, appId, target.steamappsDir)

  logInfo(
    `[Timing] resolveSteamInstallTarget: total ${Date.now() - start}ms for appId ${appId}`,
    LogPrefix.Steam
  )

  return {
    targetSteamappsDir: target.steamappsDir,
    installdir,
    ...(installdirFallbackUsed ? { installdirFallbackUsed: true as const } : {})
  }
}
