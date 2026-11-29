import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steamlibResume } from '../mirror/libraryShims'

/** What the resume writers take: the rustInvoke call and the mirror its reply lands in. */
type ResumeDeps = RustInvokeDeps & SteamLibraryStateDeps

/**
 * D-UAT-09 (21-17): marks a Steam library entry as incomplete/resumable
 * after a SAME-SESSION native depot-download cancel (games.ts's
 * runNativeDepotDownload cancelled branch) — the one cancel path init()'s
 * startup-surface scan does NOT cover, since the process never restarted.
 * Reuses the existing steamResumePending field rather than inventing a new
 * one. Since Phase 89 (D-01, D-10) the write is the owner's `markIncomplete`
 * resume op: Rust edits and persists the entry (immediately, so a restart
 * mid-cancel cannot read a stale is_installed:true) and pushes it to the
 * renderer; this resolves once its reply is in the mirror (D-02). The owner
 * fabricates no entry for an appId it does not hold.
 */
export async function markSteamInstallIncomplete(
  deps: ResumeDeps,
  appId: string
): Promise<void> {
  await steamlibResume(deps, appId, { op: 'markIncomplete' })
}

/**
 * 260821-rb5: persists a crash-surviving breadcrumb the MOMENT a native
 * depot download starts (games.ts's runNativeDepotDownload, before the
 * downloadSteamDepots await), so a hard kill (kill -9, crash, power loss) —
 * which leaves partial bytes on disk with NO appmanifest_*.acf (case C of
 * .planning/todos/pending/2026-08-16-aborted-depot-residue-has-no-acf.md) —
 * still leaves a record somewhere init() can find it. `targetSteamappsDir`
 * and `installdir` are the values ACTUALLY resolved for this run (including
 * a bottle-root override), never re-derived or guessed later.
 *
 * Deliberately does NOT set `is_installed: false`: this runs at install
 * START, and on an update/reinstall the existing complete install is still
 * launchable at this moment, so dropping Play here would be a lie.
 *
 * Phase 89: the owner's `markStarted` resume op persists Immediately, and
 * this resolves only after the owner answered, so the caller awaits it
 * before downloadSteamDepots and a kill -9 microseconds later already finds
 * the breadcrumb on disk. The caller must NOT await it inside the native
 * single-flight guard (RESEARCH Pitfall 1): `nativeInstallsInFlight` is
 * registered before this call.
 */
export async function markSteamNativeInstallStarted(
  deps: ResumeDeps,
  appId: string,
  breadcrumb: {
    targetSteamappsDir: string
    installdir: string
    installedAtStart?: boolean
  }
): Promise<void> {
  await steamlibResume(deps, appId, {
    op: 'markStarted',
    targetSteamappsDir: breadcrumb.targetSteamappsDir,
    installdir: breadcrumb.installdir,
    installedAtStart: breadcrumb.installedAtStart === true
  })
}

/**
 * 260821-rb5: clears the install-start breadcrumb above on a successful
 * native depot run (the ACF-derived path now covers this appId, so keeping
 * the breadcrumb would double-surface it) and when a queued install turns
 * out to be a current full install. The owner's `clear` op strips the three
 * breadcrumb fields (absence is the discriminator
 * getSteamResumeBreadcrumbAppIds reads) and is a no-op for an entry that
 * carries none. The startup self-heal of a stale breadcrumb whose manifest
 * is already fully installed is the owner's boot reconcile (Phase 89).
 */
export async function clearSteamResumeBreadcrumb(
  deps: ResumeDeps,
  appId: string
): Promise<void> {
  await steamlibResume(deps, appId, { op: 'clear' })
}

/**
 * 260821-rb5: pure in-memory read over `library` — returns appIds whose
 * install-start breadcrumb is present (both steamResumeInstalldir AND
 * steamResumeTargetSteamappsDir set). Cannot throw. Exported for unit
 * testing, and consumed by init() to union with the ACF-derived
 * scanDownloadingAppIds(deps) result — case C by definition leaves no ACF, so
 * the breadcrumb is the ONLY record for that case.
 */
export function getSteamResumeBreadcrumbAppIds(
  deps: SteamLibraryStateDeps
): string[] {
  const ids: string[] = []
  for (const [
    appId,
    info
  ] of deps.steamSession.libraryState.library.entries()) {
    if (
      info.install?.steamResumeInstalldir &&
      info.install?.steamResumeTargetSteamappsDir
    ) {
      ids.push(appId)
    }
  }
  return ids
}
