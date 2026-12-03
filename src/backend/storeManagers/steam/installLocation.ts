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

import { join, resolve } from 'path'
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
import { sanitizeInstalldir } from './installdirShape'

// 90.1-23 (87 D-24): the installdir sanitiser is a sync pure twin of `gamelib-steaminstall::location::sanitize_installdir`,
// relocated verbatim into installdirShape.ts. Re-exported for this file's remaining importers until it is deleted.
export {
  fallbackInstalldirFor,
  sanitizeInstalldir,
  UnsafeInstalldirError
} from './installdirShape'

/** Numeric-only guard for appId before any PICS lookup (T-21-05 — reused from
 *  games.ts's buildSteamProtocolUrl / bottle.ts's dispatchToBottledSteam). */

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
