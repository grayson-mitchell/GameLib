/**
 * The bottle half of the Steam uninstall (Phase 90.1, 90.1-24, user ruling 1). Scheduled: `deletedBy: 96`. Moved
 * unchanged out of `gameUninstall.ts` (the 62-06 precedent: no behaviour change): `uninstallBottleGameDirectly`, the
 * direct removal of a title installed in the CrossOver GameLibSteam bottle, and `failUninstall`, the in-app retry
 * notice it and the bridge half (`bridgeMaintenanceDriver.ts`) share. `removeAllSteamInstallCopies`, the
 * `steamRemoveAllCopies` sweep, is relocated here unchanged out of `removeAllCopies.ts`: its sweep removes the per-game
 * bridge bottle through `bridgeBottleLifecycle.ts` (96), so it stays sidecar-registered until 96 ports the bottle.
 *
 * Every native-root uninstall is Rust's (`steaminstall_uninstall_native`, reached from `uninstallRouteShell.ts`); no
 * native terminal lives here.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { rmSync } from 'node:fs'
import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import { ExecResult } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { pollUninstallOnce } from './library/uninstallPolling'
import type { UninstallPollDeps } from './library/uninstallPolling'
import {
  enumerateSteamInstallCopies,
  findOtherManifestsWithInstalldir,
  readAcfState,
  removeSteamInstallCopy
} from './library/acfState'
import { resolveInstallRoot } from './library/installRoot'
import { noticeSeq } from './noticeSeq'
import { getBottleSteamappsDir } from './bottle'
import type { BottleRemovalDeps } from './bridgeBottleLifecycle'
import { guardedRemoveTree } from 'backend/safety/rustSafety'
import {
  installdirShape,
  rawInstalldirFromInstallPath
} from './installdirShape'
import { refuseWithRemovalNotice, steamSafetyRequest } from './safeSteamRemove'
import { NUMERIC_APP_ID } from './gameConstants'
import type { SteamGameHandle } from './router/steamGameHandle'

/**
 * D-10/D-11: a bottle-eligible title whose CrossOver bottle was never provisioned has nothing installed there to remove,
 * so the uninstall requests the guided setup instead of a generic refuse. Lifted unchanged from `uninstallRouteShell.ts`'s
 * branch (90.2-24; that copy goes with the shell, 90.2-25) for the router's `bottle-unprovisioned` answer.
 */
export function requestBottleSetupForUninstall(
  steamGame: SteamGameHandle
): ExecResult {
  logInfo(
    `SteamGame: appId ${steamGame.appId} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of uninstalling`,
    LogPrefix.Steam
  )
  steamGame.deps.sendFrontendMessage('steamBottleSetupRequired', {
    appName: steamGame.appId
  })
  return { stdout: '', stderr: '', refused: true }
}

/**
 * quick 261108-anw: a delete errored (possibly partially). Push the in-app
 * retry notice and return `failed` so uninstallGameCallback keeps GameLib's
 * state and sends the single done. Title comes from the raw library Map, not
 * getGameInfo() (its fire-and-forget side effect is forbidden on this path).
 */
export async function failUninstall(
  steamGame: SteamGameHandle,
  stderr: string
): Promise<ExecResult> {
  const seq = await noticeSeq(steamGame)
  steamGame.deps.sendFrontendMessage('steamRequestNotice', {
    appId: steamGame.appId,
    title:
      steamGame.deps.steamSession.libraryState.library.get(steamGame.appId)
        ?.title ?? '',
    kind: 'uninstall-failed',
    seq
  })
  return { stdout: '', stderr, failed: true }
}

/**
 * debug/steam-bottle-uninstall-reverts (FINAL): direct-deletion uninstall
 * for EVERY bottle-eligible, non-bridge title — GameLib-authored
 * (installBottleNative(), D-15/SNI-08) AND legacy-delegated/genuinely
 * Steam-authored titles (e.g. Hoard) alike. Formerly named
 * `uninstallBottleNativeGame` and reached only when the (since-removed,
 * 34.13 review A-19) `nativeBottleInstall` provenance flag was true; that
 * gate is gone (uninstall() now calls this unconditionally
 * for every bottle-eligible non-bridge title) because delegating to the
 * bottled Steam client's own steam://uninstall confirm dialog was PROVEN
 * architecturally unworkable in this CrossOver bottle for ALL titles, not
 * only GameLib-authored ones — see uninstall()'s own JSDoc for the full
 * evidence chain (CW_USEDEFAULT window-position defect). Mirrors
 * the bridge uninstall's direct-deletion model (Rust's `steambridge_uninstall`, 95.3-07), but targets the
 * Phase 17 GameLibSteam bottle's steamapps/ (readAcfState(deps, 'bottle') /
 * getBottleSteamappsDir) instead of the dedicated bridge bottle.
 *
 * NAMING-CONVENTION GENERALIZATION: the install root is resolved via
 * readAcfState(deps, 'bottle').installPath, which is built directly from the
 * ACF's own on-disk `AppState.installdir` field (library.ts) — never from
 * FALLBACK_INSTALLDIR_PREFIX ('app_...', installLocation.ts) or any other
 * GameLib-specific naming assumption. A Steam-authored installdir like
 * "Hoard" and a GameLib-authored one like "app_2706020" are handled
 * identically by construction; no naming-convention branch was needed
 * here even before this generalization.
 *
 * SHAREDDEPOTS HAZARD (handled by construction, not by refcounting):
 * a bottle title's ACF may declare SharedDepots pointing at another app's
 * depot (e.g. Hoard references the Steamworks Common Redistributables
 * depots, owned by a different appId). This function NEVER walks
 * SharedDepots or touches any directory besides (a) the single top-level
 * segment of THIS title's own installdir under common/, resolved and
 * containment-checked below, and (b) THIS title's own
 * appmanifest_<appId>.acf. A shared depot's actual files live under the
 * OWNING app's own installdir (a sibling directory under common/,
 * resolved from THAT app's own manifest) — a completely different path
 * this function never constructs or touches. Cleaning up now-orphaned
 * shared-depot content after every referencing title is gone is an
 * explicit NON-GOAL (would require a real cross-manifest refcount system)
 * — left for a future, separate investigation if it's ever needed;
 * over-deleting is the only actual risk here, and this function is scoped
 * to make that structurally impossible rather than runtime-checked.
 *
 * LIVE-CLIENT HAZARD: whether the bottled Steam client is running or not
 * is irrelevant to correctness here. rmSync() below is synchronous with
 * no `await` between it and the containment check that produced its
 * path, so there is no in-process race window; deleting a directory entry
 * that a separate OS process (steam.exe under Wine) still has open file
 * descriptors against is safe POSIX/macOS-filesystem behavior (the
 * process keeps working against the now-unlinked inode until it closes
 * its handles, and the directory entry itself is simply gone) rather than
 * a crash or hang. Any failure (permissions, a locked file) is caught
 * below and reported as a normal error result — never thrown, never left
 * to hang. This function does not attempt to prove Steam is not running,
 * pause/kill it, or wait for it to release anything, by design — see
 * Resolution in the debug file for the full rationale.
 *
 * Resolves the install root via readAcfState(deps, 'bottle') — the SAME reader
 * pollUninstallOnce()/library.ts already use for this bottle root — then
 * containment-checks it with the established resolve()+relative() idiom
 * (mirroring resolveBridgeGameInstallRoot; "path.join is not containment",
 * Phase 18) before deleting, since the ACF's on-disk `installdir` is
 * untrusted input.
 *
 * PRIMARY GUARD (debug/steam-bottle-uninstall-reverts, OPERATOR PRODUCT
 * DECISION, LOCKED, item 3): promoted from a nice-to-have to REQUIRED —
 * before touching the ACF at all, re-verifies the library entry's own
 * recorded install.install_path ALSO resolves inside this bottle root
 * (resolveInstallRoot(deps), library.ts) and aborts, deleting nothing, if not.
 * This is defense-in-depth on top of uninstall()'s own routing decision
 * (the caller only reaches this method when that same check already
 * returned 'bottle') — it answers "is this the install the user is
 * actually looking at", a DIFFERENT question from the ACF-installdir
 * containment check below ("is the ACF's own installdir safe to delete").
 * Both guards are kept; neither replaces the other.
 *
 * After deletion, reuses pollUninstallOnce('bottle')'s existing 'absent'
 * branch (badge flip, persist, notify, clear forcedWindowsViaBottle/
 * forcedWindowsViaBottle) rather than re-implementing that completion
 * pipeline a second time — the manifest is now confirmed absent, exactly
 * the condition that branch already handles for the delegated path's own
 * poller. Because our own rmSync() calls just completed synchronously
 * (no yield to the event loop in between), the readAcfState(deps) re-read
 * inside pollUninstallOnce() reliably observes 'absent' from our own
 * write; it is not depending on winning a race against Steam.
 * pollUninstallOnce() ALSO checks the native root for a surviving copy
 * (dual-install partial removal, item 4/5) — see its own JSDoc.
 */
export async function uninstallBottleGameDirectly(
  steamGame: SteamGameHandle
): Promise<ExecResult> {
  // 34.13 review A-12: validate the appId BEFORE building either delete
  // target. The method containment-checks `installRoot` with the full
  // resolve()+relative()+isAbsolute() idiom, then deletes a SECOND path —
  // `appmanifest_${steamGame.appId}.acf` — that got none of it. `steamGame.appId` is
  // renderer-supplied (getGame(appName) off the `uninstall` IPC channel)
  // and is validated nowhere else on this path: the sibling native branch
  // validates it via buildSteamProtocolUrl, and getSteamBottleEligibilityVerdict
  // carries NUMERIC_APP_ID for exactly this reason. `join` is not
  // containment (Phase 18) — an appId containing `../` moves the manifest
  // delete target out of steamapps/. One check at the top covers BOTH
  // delete targets, which is also what makes this method's own JSDoc claim
  // ("scoped to make over-deleting structurally impossible rather than
  // runtime-checked") true for both halves rather than only one.
  if (!NUMERIC_APP_ID.test(steamGame.appId)) {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly rejected a non-numeric appId`,
      LogPrefix.Steam
    )
    return {
      stdout: '',
      stderr: 'Refused to uninstall: invalid appId',
      refused: true
    }
  }

  // Reads the raw `library` Map entry directly rather than
  // getGameInfo() — see uninstall()'s own comment on the same
  // pattern (avoids getGameInfo()'s fire-and-forget metadata-fetch side
  // effect on what must be a side-effect-free routing/guard read).
  //
  // 260907-e7a: like uninstall()'s read, this forfeits the metadata fetch (before 89-20 it also forfeited
  // getGameInfo()'s store fallback and Map self-heal; neither exists now). Audited and found UNREACHABLE for the same
  // reason, and this site is strictly safer than uninstall()'s: the method
  // is `private` and its ONLY call site is `uninstall()` in gameUninstall.ts,
  // so it inherits uninstall()'s guarantee that `uninstaller.ts:113`'s
  // `resolveGameTitle` -> `getGameInfo()` already self-healed the Map for
  // this appId before control ever reached here. See uninstall()'s comment
  // above for the full evidence chain; do not re-open without new evidence.
  const entryInstallPath = steamGame.deps.steamSession.libraryState.library.get(
    steamGame.appId
  )?.install?.install_path
  const entryRoot = await resolveInstallRoot(steamGame.deps, entryInstallPath)
  if (entryRoot !== 'bottle') {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly refused for appId ${steamGame.appId} — the library entry's install_path "${entryInstallPath}" does not resolve inside the bottle root`,
      LogPrefix.Steam
    )
    return {
      stdout: '',
      stderr: `Refused to uninstall: install_path does not resolve inside the bottle for appId ${steamGame.appId}`,
      refused: true
    }
  }

  const acfState = await readAcfState(steamGame.deps, steamGame.appId, 'bottle')

  // 34.13 review A-10: readAcfState returns THREE states, and 'downloading'
  // (StateFlags bit 4 unset — a partial install, an interrupted depot
  // download, or a StateFlags-1026 handoff manifest) must never share the
  // 'absent' branch below. Two independent reasons:
  //   1. It is not safe to delete — a depot download may still be writing
  //      into that directory, so this is a REFUSAL, not a silent success.
  //   2. It must not reach pollUninstallOnce(), whose non-absent branch
  //      emits `gameStatusUpdate { status: 'uninstalling' }`. Nothing on
  //      this path terminates that status: uninstall() no longer calls
  //      startUninstallPolling() for the bottle root, so activeUninstallPolls
  //      is empty and no later tick or stopUninstallPolling() will ever run.
  //      The tile would read "Uninstalling" for the rest of the session with
  //      the files still on disk and no error surfaced.
  // Emit an explicit terminal `done` so any status the click already put on
  // the tile is cleared, and report a real stderr so the caller does not
  // treat this as a completed uninstall.
  // WR-01 (75 review): an unreadable bottle manifest is a refusal, never the
  // "nothing to remove" branch below (which polls and can flip the badge).
  if (acfState.state === 'unknown') {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly refused for appId ${steamGame.appId}: the bottle manifest could not be read`,
      LogPrefix.Steam
    )
    steamGame.deps.sendFrontendMessage('gameStatusUpdate', {
      appName: steamGame.appId,
      runner: 'steam',
      status: 'done'
    })
    return {
      stdout: '',
      stderr: `Refused to uninstall: the install state for appId ${steamGame.appId} could not be read — try again`,
      refused: true
    }
  }

  if (acfState.state === 'downloading') {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly refused for appId ${steamGame.appId} — the bottle manifest is mid-download/partial, cancel the in-progress install first`,
      LogPrefix.Steam
    )
    steamGame.deps.sendFrontendMessage('gameStatusUpdate', {
      appName: steamGame.appId,
      runner: 'steam',
      status: 'done'
    })
    return {
      stdout: '',
      stderr: `Refused to uninstall: the install for appId ${steamGame.appId} is still in progress — cancel it before uninstalling`,
      refused: true
    }
  }

  if (acfState.state !== 'installed' || !acfState.installPath) {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly found no installed bottle manifest for appId ${steamGame.appId} — nothing to remove`,
      LogPrefix.Steam
    )
    await pollUninstallOnce(steamGame.deps, steamGame.appId, 'bottle')
    return { stdout: '', stderr: '' }
  }

  const bottleName =
    steamGame.deps.steamBottle.getSteamBottleSettings().wineCrossoverBottle
  const steamappsDir = getBottleSteamappsDir(steamGame.deps.paths, bottleName)
  const commonRoot = resolve(steamappsDir, 'common')
  const resolvedInstallPath = resolve(acfState.installPath)
  const relFromCommon = relative(commonRoot, resolvedInstallPath)
  const installdirSegment = relFromCommon.split(sep)[0]

  // 80-REVIEW C/EXTRA-01 (parity with the Rust remove_copy, A/WR-01): the
  // segment above is only the FIRST folder of the installdir, so a nested
  // `Studio/GameB` used to delete all of common/Studio, a parent other apps
  // may share. The raw installdir must be exactly one plain folder name.
  // `resolve()` hides `.`/`..` segments, so the check reads the unresolved
  // installdir; anything that cannot be recovered or is not a single folder
  // is refused before any delete, leaving the disk untouched.
  const rawInstalldir = rawInstalldirFromInstallPath(
    steamappsDir,
    acfState.installPath
  )
  const shape =
    rawInstalldir === undefined
      ? ({ kind: 'escaping' } as const)
      : installdirShape(rawInstalldir)
  if (shape.kind === 'nested') {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly refused appId ${steamGame.appId}: the installdir is nested, so its top folder may be shared with other apps`,
      LogPrefix.Steam
    )
    return {
      stdout: '',
      stderr: `Refused to uninstall: the install folder for appId ${steamGame.appId} is not a single folder under common/`,
      refused: true
    }
  }

  if (
    shape.kind !== 'single' ||
    shape.segment !== installdirSegment ||
    !installdirSegment ||
    // First segment, as Rust remove_copy's installdir_shape (Component::Normal):
    // a folder named like `..Hoard` is one plain folder (quick 261204-9n7).
    installdirSegment === '..' ||
    isAbsolute(relFromCommon)
  ) {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly rejected an install path outside the bottle's common/ dir for appId ${steamGame.appId}`,
      LogPrefix.Steam
    )
    return {
      stdout: '',
      stderr: `Refused to uninstall: unsafe path for appId ${steamGame.appId}`,
      refused: true
    }
  }

  // SharedDepots hazard: installRoot is ALWAYS exactly one top-level
  // segment under common/ — this title's own installdir, and nothing
  // else. A shared depot's files live under a different app's own
  // installdir (a sibling of installRoot, never a parent/child of it),
  // so this rmSync can never reach into shared/redistributable depot
  // content even for a title (like Hoard) whose manifest declares
  // SharedDepots — see this method's own JSDoc.
  const installRoot = join(commonRoot, installdirSegment)
  const manifestPath = join(steamappsDir, `appmanifest_${steamGame.appId}.acf`)

  // 34.13 review A-13: the SharedDepots argument above is sound for the
  // shape its real-filesystem regression test proves, and silently assumes
  // away a different one — two installed appIds whose ACFs declare the SAME
  // `installdir`. Steam does that routinely (a game and its
  // dedicated-server/tool app, regional SKU variants, demo/base pairs), and
  // in that shape installRoot resolves to the SHARED directory: the
  // recursive rmSync would take the co-installed app's files with it while
  // only THIS appId's manifest is removed, leaving the other app's manifest
  // pointing at a now-empty path with Steam and GameLib both still believing
  // it is installed. Remove the manifest only, and let the completion
  // pipeline reconcile — a partial uninstall the user can retry beats
  // deleting a game they did not ask about.
  // The scan runs in Rust (`find_other_manifests_with_installdir`), which
  // compares case-insensitively on macOS and Windows; its normalization of the
  // OTHER manifests' installdirs to their first folder is Part A's A/WR-01.
  const conflicting = await findOtherManifestsWithInstalldir(
    steamGame.deps,
    steamappsDir,
    installdirSegment,
    steamGame.appId
  )
  if (conflicting.length > 0) {
    logWarning(
      `SteamGame: uninstallBottleGameDirectly — installdir "${installdirSegment}" is shared with appId(s) ${conflicting.join(
        ','
      )}; removing this title's manifest only and leaving the shared directory in place`,
      LogPrefix.Steam
    )
    try {
      rmSync(manifestPath, { force: true })
    } catch (error) {
      logWarning(
        [
          `SteamGame: uninstallBottleGameDirectly failed to remove the manifest for appId ${steamGame.appId}`,
          error
        ],
        LogPrefix.Steam
      )
      return await failUninstall(
        steamGame,
        `Failed to remove bottle install: ${String(error)}`
      )
    }
    await pollUninstallOnce(steamGame.deps, steamGame.appId, 'bottle')
    return { stdout: '', stderr: '' }
  }

  // Phase 82 (D-09): after every refusal above, the install root goes through the Rust guard. The
  // trust root is the bottle's own steamapps/common (never the manifest) and the request carries
  // every other store's known installs, so a game inside this root (common/Studio/GameB) refuses
  // naming it. A non-yes verdict keeps the manifest so a second click re-runs the same checks.
  const removal = await guardedRemoveTree(
    steamGame.deps,
    steamSafetyRequest(steamGame, [
      {
        id: 'install',
        path: installRoot,
        kind: 'game-install',
        trustRoot: commonRoot
      }
    ])
  )
  if (removal.outcome !== 'removed') {
    return refuseWithRemovalNotice(steamGame, {
      outcome: removal.outcome,
      ...(removal.reason ? { reason: removal.reason } : {}),
      ...(removal.otherKey ? { otherKey: removal.otherKey } : {})
    })
  }

  try {
    rmSync(manifestPath, { force: true })
  } catch (error) {
    logWarning(
      [
        `SteamGame: uninstallBottleGameDirectly failed to remove the manifest "${manifestPath}" for appId ${steamGame.appId}`,
        error
      ],
      LogPrefix.Steam
    )
    return await failUninstall(
      steamGame,
      `Failed to remove bottle install: ${String(error)}`
    )
  }

  logInfo(
    `SteamGame: removed bottle install for appId ${steamGame.appId} at "${installRoot}"`,
    LogPrefix.Steam
  )

  // Manifest is now confirmed absent — reuse pollUninstallOnce's existing
  // 'absent' branch to flip the badge, persist, notify, and clear the
  // forcedWindowsViaBottle flag (D-17 reversibility),
  // exactly as the delegated path's own poller does once it observes this.
  await pollUninstallOnce(steamGame.deps, steamGame.appId, 'bottle')

  return { stdout: '', stderr: '' }
}

// NUMERIC_APP_ID is the shared appId guard from gameConstants.ts (34.13
// review A-12).

// Not exported: verified to have no importer anywhere -- not in any tracked .ts/.tsx
// file (`pnpm find-deadcode` / ts-prune flagged the previously-exported form as an
// over-broad `export` keyword).
interface RemoveAllCopiesResult {
  removed: number
  refused: number
  error?: string
}

/**
 * Sweeps every install root `enumerateSteamInstallCopies` finds for
 * `appName` and calls `removeSteamInstallCopy` on each. `appName` arrives
 * from the renderer over IPC and is untrusted (same discipline as
 * `getSteamBottleEligibilityVerdict`, installFormIpc.ts:89) — validated as
 * a numeric-string appId BEFORE any enumeration or delete target is built.
 *
 * A single root refusing (e.g. mid-download) does not abort the sweep —
 * every OTHER root is still attempted, and the tally reports both counts so
 * a partial sweep is never silently reported as a full success (T-LE0-06).
 * This function never throws.
 *
 * Finishes with exactly one `pollUninstallOnce(appId, 'native')` call AFTER
 * the sweep — not per root — so the library entry reconciles honestly once,
 * matching the locked "badge follows confirmed on-disk ACF state"
 * constraint the route-time auto-cleanup (Task 2) also follows.
 */
export async function removeAllSteamInstallCopies(
  deps: UninstallPollDeps & BottleRemovalDeps,
  appName: unknown
): Promise<RemoveAllCopiesResult> {
  if (typeof appName !== 'string' || !NUMERIC_APP_ID.test(appName)) {
    logWarning(
      'removeAllSteamInstallCopies: rejected non-string or non-numeric appName',
      LogPrefix.Steam
    )
    return { removed: 0, refused: 0, error: 'invalid appId' }
  }

  let removed = 0
  let refused = 0

  try {
    const copies = await enumerateSteamInstallCopies(deps, appName)

    for (const copy of copies) {
      try {
        const result = await removeSteamInstallCopy(deps, appName, copy.source)
        if (result.status === 'removed') {
          removed += 1
        } else if (result.status === 'refused') {
          refused += 1
        }
      } catch (error) {
        // A single root's removal throwing must not abort the remaining
        // roots (T-LE0-06) — tally it as a refusal and continue the sweep.
        logWarning(
          [
            `removeAllSteamInstallCopies: removeSteamInstallCopy threw for appId ${appName} source '${copy.source}'`,
            error
          ],
          LogPrefix.Steam
        )
        refused += 1
      }
    }

    await pollUninstallOnce(deps, appName, 'native')

    logInfo(
      `removeAllSteamInstallCopies: appId ${appName} swept — removed ${removed}, refused ${refused}`,
      LogPrefix.Steam
    )

    return { removed, refused }
  } catch (error) {
    logWarning(
      [`removeAllSteamInstallCopies: sweep failed for appId ${appName}`, error],
      LogPrefix.Steam
    )
    return { removed, refused, error: 'sweep failed' }
  }
}
