/**
 * Phase 80/82: the shape of a Steam manifest's untrusted `installdir`, shared by the bottle-direct
 * uninstall (gameUninstall.ts) and the copy-removal pre-check (library/acfState.ts). Pure; no
 * state, timers or handles.
 *
 * 90.1-23 (87 D-24): `sanitizeInstalldir`, `fallbackInstalldirFor` and `UnsafeInstalldirError` below are the sync pure
 * TS twin of `gamelib-steaminstall::location::sanitize_installdir` (and `fallback_installdir_for`), relocated verbatim
 * from installLocation.ts so the bridge's synchronous callers (bridge/launchTarget.ts, steamLaunchedDeps.ts) keep a
 * sync sanitiser. The twin and the Rust port are held to one table: `installdirTwin.test.ts` replays
 * golden/install_location's sanitize and fallback cases against this twin, as the Rust replay does against the port.
 * Deleted with its last caller (95).
 */
import { isAbsolute, relative, resolve, sep } from 'node:path'
import { logWarning, LogPrefix } from 'backend/logger'

/**
 * 80-REVIEW C/EXTRA-01: the shape of an untrusted manifest `installdir`, mirroring
 * `installdir_shape` in gamelib-steampoll's acf_copies.rs. Only a `single` plain folder name
 * may be deleted as `common/<installdir>`; a `nested` one (`Studio/GameB`) names a parent
 * other apps may share. A backslash, `:` and NUL are refused on every OS so one manifest means one
 * thing everywhere; so are an absolute path and any `.` or `..` segment (stricter than Rust,
 * which drops a non-leading `.`). Empty segments from repeated or trailing `/` are ignored,
 * as Rust's `Path::components` does.
 *
 * Exported for unit testing.
 */
export function installdirShape(
  installdir: string
):
  | { kind: 'single'; segment: string }
  | { kind: 'nested' }
  | { kind: 'escaping' } {
  if (/[\\:\0]/.test(installdir) || installdir.startsWith('/')) {
    return { kind: 'escaping' }
  }
  const segments = installdir.split('/').filter((s) => s !== '')
  if (segments.length === 0 || segments.some((s) => s === '.' || s === '..')) {
    return { kind: 'escaping' }
  }
  const [segment] = segments
  if (segment === undefined) return { kind: 'escaping' }
  return segments.length === 1
    ? { kind: 'single', segment }
    : { kind: 'nested' }
}

/**
 * 80-REVIEW C/EXTRA-01: the raw `installdir` behind a Rust `readAcfState` installPath. Rust
 * builds it as `Path::new(steamappsDir).join("common").join(installdir)` with no
 * normalization, so the installdir is the verbatim tail after `<steamappsDir>/common/`. An
 * installPath without that prefix (an absolute installdir replaces the whole path) yields
 * `undefined`, which the caller refuses.
 *
 * Exported for unit testing.
 */
export function rawInstalldirFromInstallPath(
  steamappsDir: string,
  installPath: string
): string | undefined {
  const withSep = (p: string) => (p.endsWith(sep) ? p : p + sep)
  const prefix = withSep(withSep(steamappsDir) + 'common')
  return installPath.startsWith(prefix)
    ? installPath.slice(prefix.length)
    : undefined
}

/** Safe fallback installdir prefix used when PICS returns nothing usable, or
 *  when it returns a hostile value (T-21-01). Never derived from unsanitized
 *  input — appId itself is guarded by NUMERIC_APP_ID before it can reach here. */
const FALLBACK_INSTALLDIR_PREFIX = 'app_'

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
 * below is the property actually wanted): path separators,
 * a leading or trailing dot (so `..` and `../x` still reject; a `..` inside a
 * name such as `a..b` is contained and accepted), and any ASCII control character. Two entries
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
const INSTALLDIR_DENYLIST = /[/\\]|^\.|\.$|[\x00-\x1F\x7F]|:|"/ // eslint-disable-line no-control-regex

/**
 * A Windows reserved device name: the text before the first `.`, trailing
 * spaces trimmed, is CON, PRN, AUX, NUL, COM0-COM9 or LPT0-LPT9 in any case
 * (`LPT1.txt` is as reserved as `LPT1`). Rejected on every platform through
 * the same denylist message. Only the exact stem matches, so `CONSOLE`,
 * `COM10`, `Nullify` and `LPT` stay ordinary names.
 */
const RESERVED_WINDOWS_STEM =
  /^(?:CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9]) *(?:\.|$)/i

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

  if (
    INSTALLDIR_DENYLIST.test(candidate) ||
    RESERVED_WINDOWS_STEM.test(candidate)
  ) {
    throw new UnsafeInstalldirError(
      `SteamGame: rejected unsafe PICS installdir "${candidate}" for appId ${appId} (denylisted shape — traversal/separator/dot/control-char/colon/quote)`
    )
  }

  const installRoot = resolve(steamappsDir, 'common')
  const dest = resolve(installRoot, candidate)
  const rel = relative(installRoot, dest)
  // Compares the first segment since quick 261204-9n7. INSTALLDIR_DENYLIST
  // above already refuses a leading or trailing dot, so this is the
  // containment backstop; the name policy (T-21-01) is unchanged.
  if (rel.split(sep)[0] === '..' || isAbsolute(rel)) {
    throw new UnsafeInstalldirError(
      `SteamGame: rejected unsafe PICS installdir "${candidate}" for appId ${appId} (traversal — escapes the install root)`
    )
  }

  return candidate
}
