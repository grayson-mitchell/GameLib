/**
 * The interim install route shell (Phase 90.1, 90.1-22, user ruling 1 on SC4 versus D-05). Scheduled:
 * `deletedBy: 90.2`. A mechanical lift of `install()` out of `gameInstall.ts` (the 62-06 precedent: no behaviour
 * change), with `removeDemotedNativeOrphan` and the private helpers it uses, plus the Mac Steam adoption tail lifted
 * out of `gameInstallDepot.ts`. It is a new scheduled file, not a renamed `games.ts` (D-08).
 *
 * The routing stays TS until 90.2: the bridge versus bottle versus native choice, the bridge prescreen and its notice,
 * the bottle branch, the native-install setting check, and the adoption tail. The terminals it reaches are Rust,
 * through the steaminstall shims. The substitutions, and nothing else:
 *  - the resume pre-step calls `steaminstallResume` (was `library/resume.ts`);
 *  - the bridge prescreen calls `steaminstallPrescreen`, still on its own `prescreen` lease (was
 *    `prescreenBridgeDepots`);
 *  - the bottle-native and native terminals call `installDepotDownload` (`installFlight.ts`) with the same options as
 *    `installBottleNative` and `installNative`, and `afterRun` set to the adoption tail;
 *  - the adoption tail's InstallApp adoption request goes through `steaminstallHelperRequest` (kind `install`);
 *  - the `steam://install` branch calls `steaminstallHandoff` with `experimentalInstallApp` read from the setting
 *    here, its one reader.
 */

import i18next from 'i18next'
import { dirname, resolve } from 'node:path'
import { InstallArgs } from 'common/types'
import { InstallResult } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { isMac, isAppleSiliconMac } from 'backend/constants/environment'
import { pollUninstallOnce } from './library/uninstallPolling'
import { readAcfState, removeSteamInstallCopy } from './library/acfState'
import { startInstallPolling } from './library/installPolling'
import * as bottle from './bottle'
import * as bridgeBottle from './bridgeBottle'
import { isSteamNativeInstallEnabled } from './nativeInstallSetting'
import { isSteamExperimentalInstallAppEnabled } from './experimentalInstallAppSetting'
import { hostPlatform } from './playAdoption'
import * as adoption from './macSteamAdoption'
import {
  clearAndUnwatchPendingAdoption,
  readSteamAdoption,
  recordAndWatchPendingAdoption
} from './adoptionWatch'
import { hostSteamDepotOs } from './gameRequirements'
import {
  steaminstallHandoff,
  steaminstallHelperRequest,
  steaminstallPrescreen,
  steaminstallResume
} from './session/installShims'
import {
  parseInstallAppOutcome,
  parseInstallReply,
  parsePrescreenReply
} from './session/installReplies'
import { NOTICE_REASONS } from './bridge/bridgeRoute'
import {
  readBridgeVerdict,
  setBridgeSteamApiPrescreen
} from './bridge/bridgeVerdict'
import { markForcedWindowsViaBottle } from './gameSessionState'
import type SteamGame from './games'
import {
  bridgeRoute as resolveEligibilityBridgeRoute,
  clearStaleBridgeVerdict,
  ensurePlatformsCaptured,
  isBottleEligible
} from './gameEligibility'
import {
  installDepotDownload,
  installResultForRefusal,
  type InstallFlightReply
} from './installFlight'
import { installBridgeGame } from './gameInstallBridge'

export async function install(
  steamGame: SteamGame,
  args: InstallArgs
): Promise<InstallResult> {
  // quick-260817-d61: Install is a deliberate Steam action — unlock the
  // keyring deferral gate as the first statement, before anything else in
  // this method runs.
  steamGame.deps.steamSession.authTrigger.noteSteamAuthTrigger('user-install')
  // D-51-07: auto-clear a stale persisted scan-miss before any routing
  // decision below reads it — the top of install(), before the resume
  // check, so a bridge route taken later in this same call already sees
  // the cleared state.
  clearStaleBridgeVerdict(steamGame)
  // steam-startup-resume-crash (2026-07-18) / D-04 softened: a
  // startup-detected interrupted install is surfaced (steamResumePending)
  // but never auto-driven — the user's own Install click IS the resume
  // trigger. Run the honest verify-and-finalize pass first (fast: sha1-
  // reconciles what's already on disk and only reports genuine gaps, it
  // never itself re-downloads), then fall through into the normal install
  // flow below, which will pick up and complete anything the reconcile pass
  // left as a gap. A failure here must never block the real install attempt
  // beneath it (hardening). The pass is Rust's (steaminstall_resume, 90.1-22).
  //
  // 260821-rb5 (Rule 1 fix, found writing this quick task): the same flag
  // is now ALSO set at install START (the markStarted breadcrumb) for the
  // case-C crash-survival breadcrumb, so steamResumePending can be true while
  // a native download is genuinely still LIVE for this appId — e.g. a second
  // install() call joining the T-23-12 single-flight guard, or a real
  // double-click. Without the isNativeInstallInFlight guard here, that live
  // call would misread its OWN in-flight download as "a leftover from a
  // previous session" and run the resume's locate/finalize pass concurrently
  // with it — the same live-install-owns-this-appId rule init()'s startup
  // surfacing loop already applies.
  if (
    steamGame.deps.steamSession.libraryState.library.get(steamGame.appId)
      ?.install?.steamResumePending &&
    !steamGame.deps.steamSession.gameSession.isNativeInstallInFlight(
      steamGame.appId
    )
  ) {
    await steaminstallResume(steamGame.deps, steamGame.appId).catch(
      (err: unknown) => {
        logWarning(
          [
            `SteamGame: resume-surface finalize failed for appId ${steamGame.appId}, continuing to normal install:`,
            err
          ],
          LogPrefix.Steam
        )
      }
    )
  }

  await ensurePlatformsCaptured(steamGame)

  // D-17 (34.13-06): whether the renderer explicitly requested the
  // Windows-via-bottle override. The ONLY line in this method that reads
  // args.steamForceWindowsViaBottle — see SteamGame.install()'s JSDoc for
  // why platformToInstall is never read instead.
  const overrideRequested = args.steamForceWindowsViaBottle === true

  // Triple-gated: overrideRequested AND isMac (host containment, D-18)
  // AND the persisted Windows-depot verdict proven true. Any gate failing
  // fails closed — routing stays byte-identical to today's.
  // Read ONCE and reused by the rejection log below (34.13 review WR-07):
  // the log has to be able to name WHICH gate refused, and the most likely
  // one in practice is a cold/absent metadata cache, not the host check.
  const windowsDepotVerdict =
    steamGame.deps.stores.steam.steamMetadataStore.get(
      steamGame.appId
    )?.is_windows_native

  const forceWindowsViaBottle =
    overrideRequested && isMac && windowsDepotVerdict === true

  // A silently-dropped user choice is a recurring defect class in this
  // repo — log why a requested-but-rejected override fell through instead
  // of failing silently. Both gates are named: logging `isMac` alone
  // produced `isMac=true` with no explanation whenever the real cause was
  // an uncaptured `is_windows_native`, which actively misdirects
  // diagnosis. `undefined` (never captured) and `false` (confirmed no
  // Windows depot) are deliberately distinguishable in the output.
  if (overrideRequested && !forceWindowsViaBottle) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} requested a Windows-via-bottle install override but it was rejected ` +
        `(isMac=${isMac}, is_windows_native=${String(windowsDepotVerdict)}) — falling through to legacy routing`,
      LogPrefix.Steam
    )
  }

  const routeThroughBottle =
    forceWindowsViaBottle || isBottleEligible(steamGame)

  if (routeThroughBottle) {
    // quick 261024-cjq (todo no-crossover-notice): a missing CrossOver is a
    // PRECONDITION failure, not a bridge failure. It must NOT call
    // markBridgeFailedThisSession: that flips resolveBridgeRoute to
    // 'failed-this-session' and silently reroutes the next Install to
    // bottled Steam, which needs the same CrossOver. Bottled Steam is a
    // narrow fallback and is never the answer to a missing engine.
    //
    // Phase 59 (D-04): a missing CrossOver blocks only the bottled-Steam
    // route. The bridge route installs on the built-in engine, so the gate
    // is applied once the final route is known (below).
    const crossoverMissing =
      isMac &&
      !(await steamGame.deps.steamBottle.isCrossoverInstalled(steamGame.deps))

    // quick-260821-le0: remove a leftover unrunnable native i386 install
    // BEFORE anything else in this branch runs — HOARD proved a demoted
    // title can be bridge-eligible AND hold a native orphan at the same
    // time, so this must precede the isBridgeEligible() check below.
    await removeDemotedNativeOrphan(steamGame)

    // Phase 24 Plan 08 (R4/D-01): allowlisted-title bridge routing — the
    // FIRST check inside this block, BEFORE the Phase 17 isBottleReady()
    // gate below, because the bridge bottle has its own dedicated
    // readiness/provisioning path (installBridgeGame -> isBridgeBottleReady
    // / provisionBridgeBottle, 24-04) that must not be blocked by the
    // unrelated Phase 17 GameLibSteam bottle's own state (BLOCKER 1).
    // D-51-08/11/13 (Plan 13): compute the composed route ONCE and act on
    // it, rather than re-deriving eligibility via isBridgeEligible() alone
    // -- a route whose noticeRequired is true (bottle: drm-wrapped
    // known-bad/win64-no-shim; bridge: a non-DRM known-bad title or a
    // persisted scan-miss, both informational, per the D-51-08 amendments
    // of 2026-10-23 (og0, oq7); unless already acknowledged for that same
    // reason) must pause for the user's explicit in-app
    // choice BEFORE any bottled-Steam dispatch or bridge install below
    // runs. A bridge-route notice is informational: the bridge is still
    // attempted once the user proceeds. Mirrors the
    // steamBottleSetupRequired deferral immediately below so the
    // DownloadManager clears the transient 'installing' badge the same
    // way -- nothing is installed and no ACF poller starts on this path.
    let bridgeRoute = resolveEligibilityBridgeRoute(steamGame, {
      windowsBuildChosen: forceWindowsViaBottle
    })

    // 51-REVIEW WR-08: launch() and uninstall() route by LOCATION, but the
    // widened pending-scan default routes every non-seed bottle-eligible
    // title to the bridge by ELIGIBILITY. A title whose partial bits
    // already live in the Phase 17 GameLibSteam bottle (the native-download
    // breadcrumb of an interrupted pre-upgrade install that the resume
    // pass above just ran against) would otherwise be downloaded a second
    // time into a fresh bridge bottle, orphaning the first copy. Keep the
    // bottled path for it. The user's own "Try the bridge anyway" choice is
    // the one exception: an explicit choice is honoured.
    if (
      bridgeRoute.route === 'bridge' &&
      bridgeRoute.reason !== 'user-forced-bridge' &&
      hasBottledSteamCopy(steamGame)
    ) {
      logInfo(
        `SteamGame: appId ${steamGame.appId} already has bits in the GameLibSteam bottle -- keeping the bottled install path instead of starting a second download into a bridge bottle (51-REVIEW WR-08)`,
        LogPrefix.Steam
      )
      bridgeRoute = { ...bridgeRoute, route: 'bottle', noticeRequired: false }
    }

    // D-51-06 (Plan 17): the cheap pre-install screen ROADMAP sub-decision
    // 2 left open -- measured by research as NOT free (a second, separate
    // depot plan), so it only runs for a title that would otherwise land on
    // 'pending-scan' with no steamApi screened yet (a title already carrying
    // a steamApi value -- even one that itself still resolves to
    // 'pending-scan', e.g. a screened x64 title with the shim present --
    // has already paid this cost once and must not pay it again). A screen
    // failure ('unknown') never blocks the install -- the Rust prescreen
    // never fails, and its narrower reads a rejection as 'unknown'.
    if (
      bridgeRoute.route === 'bridge' &&
      bridgeRoute.reason === 'pending-scan' &&
      readBridgeVerdict(steamGame.deps, steamGame.appId)?.steamApi === undefined
    ) {
      const bridgeBottleName = bridgeBottle.bridgeBottleNameFor(steamGame.appId)
      // Phase 54: a short lease for the screen alone, so a refusal here
      // stops before a second wrap attempt in installBridgeGame.
      const prescreenLease =
        await steamGame.deps.steamUser.acquireAuthenticated({
          reason: 'prescreen',
          appName: steamGame.appId
        })
      if (!prescreenLease.ok) {
        return installResultForRefusal(steamGame, prescreenLease.reason)
      }
      try {
        const prescreenResult = await steaminstallPrescreen(steamGame.deps, {
          appId: steamGame.appId,
          opts: {
            os: 'windows',
            targetSteamappsDir: bridgeBottleName
              ? bottle.getBottleSteamappsDir(
                  steamGame.deps.paths,
                  bridgeBottleName
                )
              : '',
            installdir: steamGame.appId,
            defaultSteamPath:
              steamGame.deps.config.getSettings().defaultSteamPath
          }
        }).then(parsePrescreenReply, parsePrescreenReply)
        setBridgeSteamApiPrescreen(
          steamGame.deps,
          steamGame.appId,
          prescreenResult
        )
      } finally {
        prescreenLease.release()
      }
      bridgeRoute = resolveEligibilityBridgeRoute(steamGame, {
        windowsBuildChosen: forceWindowsViaBottle
      })
    }

    if (crossoverMissing && bridgeRoute.route !== 'bridge') {
      logWarning(
        `SteamGame: CrossOver is not installed — bottled-Steam install of appId ${steamGame.appId} stopped (precondition, not a bridge failure)`,
        LogPrefix.Steam
      )
      return crossoverRequiredError(steamGame)
    }

    if (
      bridgeRoute.route !== 'not-eligible' &&
      bridgeRoute.noticeRequired &&
      bridgeRoute.reason !== null
    ) {
      // Bridge rows 8-11 can only owe a known-bad notice; bridge row 7
      // carries 'scan-miss' (quick 261023-oq7). Anything outside the
      // notice vocabulary is a known-bad notice.
      const noticeReason = NOTICE_REASONS.includes(bridgeRoute.reason)
        ? bridgeRoute.reason
        : 'known-bad'
      logInfo(
        `SteamGame: appId ${steamGame.appId} ${bridgeRoute.route} route (${noticeReason}) requires a user notice before any install -- deferring to the in-app dialog`,
        LogPrefix.Steam
      )
      steamGame.deps.sendFrontendMessage('steamBridgeRouteNotice', {
        appName: steamGame.appId,
        reason: noticeReason,
        knownBadReason: bridgeRoute.knownBadReason,
        missingSymbols: bridgeRoute.missingSymbols,
        route: bridgeRoute.route,
        userRoute: bridgeRoute.userRoute,
        // quick 261107-lum: replay the Windows-build choice on retry.
        ...(forceWindowsViaBottle
          ? { forceWindowsViaBottle: true as const }
          : {})
      })
      return { status: 'done', deferredToSetup: true }
    }

    if (bridgeRoute.route === 'bridge') {
      if (forceWindowsViaBottle) {
        logInfo(
          `SteamGame: forced-Windows install of appId ${steamGame.appId} routed by the bridge verdict: ${bridgeRoute.route}/${String(bridgeRoute.reason)}`,
          LogPrefix.Steam
        )
      }
      const bridgeResult = await installBridgeGame(steamGame, args)
      // quick 261107-lum (DC-2): persist the forced verdict only when THIS
      // install was forced and completed, so launch()/isNative() follow it.
      if (
        forceWindowsViaBottle &&
        bridgeResult.status === 'done' &&
        !bridgeResult.deferredToSetup
      ) {
        markForcedWindowsViaBottle(steamGame.deps, steamGame.appId)
      }
      return bridgeResult
    }

    if (!steamGame.deps.steamBottle.isBottleReady()) {
      logInfo(
        `SteamGame: appId ${steamGame.appId} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of installing`,
        LogPrefix.Steam
      )
      steamGame.deps.sendFrontendMessage('steamBottleSetupRequired', {
        appName: steamGame.appId
      })
      // Nothing was installed and no ACF poller starts here — flag the
      // deferral so the DownloadManager clears the transient 'installing'
      // badge instead of leaving the game stuck "installing" (the guided
      // setup, or the user's "Not now", owns what happens next).
      return { status: 'done', deferredToSetup: true }
    }

    // quick 261107-lum: a forced-Windows install reaches this terminal only as
    // the bridge verdict's own bottle fallback (user-forced-bottle, drm-wrapped,
    // failed-this-session, win64-no-shim, WR-08), never by bypassing the verdict.
    //
    // quick 261030-o77: every bottle-route install (bottle-eligible or
    // forced Windows-via-bottle) always uses GameLib's own depot installer:
    // depot-download the WINDOWS depot directly into the bottle's OWN
    // steamapps/ filesystem path — the SAME depot mechanism the
    // (non-bottle-eligible) native opt-in branch below uses, just with the
    // write target swapped to the bottle's steamapps dir and os hard-coded
    // 'windows'. The enableSteamNativeInstall toggle does not apply here
    // (it only chooses between depot and steam://install for mac-native
    // titles): bottled Windows Steam cannot download or adopt installs.
    //
    // D-17 (34.13-14): persist the forced verdict ONLY when this specific
    // install was forced (never for a game that was already ordinarily
    // bottle-eligible) AND the depot download actually completed.
    const bottleNativeResult = await installBottleNative(steamGame, args)
    if (
      bottleNativeResult.status === 'done' &&
      !bottleNativeResult.deferredToSetup
    ) {
      if (forceWindowsViaBottle) {
        markForcedWindowsViaBottle(steamGame.deps, steamGame.appId)
      }
    }
    return bottleNativeResult
  }

  // D-13 opt-in: route a (non-bottle-eligible) native install through the
  // depot installer instead of the steam://install handoff. Reading the
  // setting is the ONLY new branch condition — OFF keeps the
  // steam://install path below (D-13 safety valve), gated since D-UAT-19 on
  // a Steam client being there to handle it.
  if (isSteamNativeInstallEnabled(steamGame.deps.config)) {
    return installNative(steamGame, args)
  }

  // The steam://install hand-off is Rust's (steaminstall_handoff, 90.1-15): the appId check, the D-UAT-19 client
  // gate (a missing or never-launched client defers to the guided setup), the opt-in macOS InstallApp route
  // (quick 261105-ord), else the steam://install link, then the delegated ACF poll (quick 261024-exo, 261121-97s).
  return steaminstallHandoff(steamGame.deps, {
    appId: steamGame.appId,
    experimentalInstallApp: isSteamExperimentalInstallAppEnabled(
      steamGame.deps.config
    ),
    path: args?.path
  })
    .then(parseInstallReply, parseInstallReply)
    .then((reply) => reply.result)
}

/** The native terminal (opt-in ON, non-bottle-eligible): the host's depot OS into the native library. */
async function installNative(
  steamGame: SteamGame,
  args: InstallArgs
): Promise<InstallResult> {
  return installDepotDownload(steamGame, args, {
    os: hostSteamDepotOs(),
    afterRun: async (reply) => adoptionTail(steamGame, reply)
  })
}

/** The bottle-native terminal (D-15): the Windows depot into the GameLibSteam bottle's steamapps, its own poll. */
async function installBottleNative(
  steamGame: SteamGame,
  args: InstallArgs
): Promise<InstallResult> {
  const targetSteamappsDir = bottle.getBottleSteamappsDir(
    steamGame.deps.paths,
    steamGame.deps.steamBottle.getSteamBottleSettings().wineCrossoverBottle
  )
  return installDepotDownload(steamGame, args, {
    targetSteamappsDirOverride: targetSteamappsDir,
    os: 'windows',
    pollerSource: 'bottle',
    afterRun: async (reply) => adoptionTail(steamGame, reply)
  })
}

/**
 * The Mac Steam adoption tail, lifted from `gameInstallDepot.ts` `runNativeDepotDownload` (D-12 item 4). It runs from
 * the `handoff` a finished native route answers; a bottle or bridge install (its own poll, Rust started it) answers
 * none, so it does nothing there.
 *
 * Quick 261029-ji2 / Phase 81 D-14: the native route on macOS, Windows and Linux.
 * `steam://install` only opens Steam's install dialog (needs a click), so it is no
 * longer fired. A RUNNING Steam never notices the ACF GameLib wrote, but a Steam
 * that starts afterwards adopts it. If Steam is running now, remember its PID so
 * Play can restart it once (playAdoption.ts); if not, the next Steam start adopts
 * it and any stale record is dropped. This is the ONLY place a pending-adoption
 * record is written: GameLib's own depot download finished here (the lease is
 * released first so the go-offline wrap is restored). Steam-performed installs
 * (steam-client, bottle, bridge, pollerSource) never reach this branch.
 * quick 261105-ord (macOS only, experimental setting): with InstallApp ON, a
 * running Steam is first asked to adopt the install directly; only a non-ok
 * outcome falls through to the record below.
 * quick 261120-963: the one-shot adoption reading comes AFTER the InstallApp verdict and
 * BEFORE the record. It seeds Steam's signed-in state into the record's first push (7b: a
 * null there rendered the restart-on-Play note for a signed-out Steam until the watch's
 * first tick), and a reading that already says Steam adopted the install writes no record.
 */
async function adoptionTail(
  steamGame: SteamGame,
  reply: InstallFlightReply
): Promise<void> {
  if (!(reply.handoff && reply.result.status === 'done')) return
  const handoff = reply.handoff
  const pid = await adoption
    .probeSteamPid({ runner: steamGame.deps.runner }, hostPlatform())
    .catch(() => null)
  // One flag: Steam owns this install now (InstallApp ok, or the reading says it adopted).
  let steamAdopted = false
  if (
    pid !== null &&
    isSteamExperimentalInstallAppEnabled(steamGame.deps.config)
  ) {
    const outcome = await steaminstallHelperRequest(steamGame.deps, {
      kind: 'install',
      appId: steamGame.appId,
      libraryPath: dirname(dirname(handoff.manifestPath))
    }).then(parseInstallAppOutcome, parseInstallAppOutcome)
    if (outcome.kind === 'ok') {
      steamAdopted = true
      clearAndUnwatchPendingAdoption(steamGame.deps, steamGame.appId)
      logInfo(
        `SteamGame: Steam adopted appId ${steamGame.appId} via InstallApp without a restart`,
        LogPrefix.Steam
      )
    } else {
      logWarning(
        `SteamGame: InstallApp adoption of ${steamGame.appId} not used (${
          outcome.kind === 'error'
            ? `EAppUpdateError ${outcome.code}`
            : outcome.reason
        }) — recording restart-on-Play instead`,
        LogPrefix.Steam
      )
    }
  }
  if (steamAdopted) {
    // Steam already knows the install and its ACF is Steam's; nothing to record, and no poll
    // flag: with no restart hold there is nothing to release (Phase 81 D-11).
  } else if (pid !== null) {
    const baseline = await adoption.readAcfSnapshot(
      steamGame.deps,
      handoff.manifestPath
    )
    if (baseline) {
      const candidate = {
        steamPid: pid,
        manifestPath: handoff.manifestPath,
        baseline,
        recordedAt: Date.now()
      }
      const reading = await readSteamAdoption(
        steamGame.deps,
        steamGame.appId,
        candidate
      )
      logInfo(
        `SteamGame: adoption reading for ${steamGame.appId} at install end: ${
          reading === null
            ? 'unavailable'
            : `signedIn ${String(reading.signedIn)}`
        }`,
        LogPrefix.Steam
      )
      if (reading?.adopted === true) {
        steamAdopted = true
        clearAndUnwatchPendingAdoption(steamGame.deps, steamGame.appId)
        logInfo(
          `SteamGame: Steam already adopted appId ${steamGame.appId} at install end (${
            reading.evidence ?? 'no evidence word'
          }); no restart-on-Play record`,
          LogPrefix.Steam
        )
      } else {
        await recordAndWatchPendingAdoption(
          steamGame.deps,
          steamGame.appId,
          candidate,
          reading
        )
        logInfo(
          `SteamGame: recorded pending Steam adoption for ${steamGame.appId} (Steam pid ${pid})`,
          LogPrefix.Steam
        )
      }
    } else {
      logWarning(
        `SteamGame: no manifest at ${handoff.manifestPath}; not recording pending adoption for ${steamGame.appId}`,
        LogPrefix.Steam
      )
    }
  } else {
    clearAndUnwatchPendingAdoption(steamGame.deps, steamGame.appId)
  }
  // 7a (quick 261120-963): once Steam has adopted the install its ACF is Steam's, so a
  // StateFlags 1026 there is Steam's own InstallApp validation or repair, never GameLib's
  // finished handoff (spike mac-steam-client-integration.md section 3: the UI must not read
  // that as waiting for a Steam restart; install_once.rs is_waiting needs isNativeHandoff).
  // An in-flight poll is left as it is: Rust's upgrade only acts on isNativeHandoff true.
  // Not adopted (including Steam not running) keeps the handoff flag.
  await startInstallPolling(steamGame.deps, steamGame.appId, {
    isNativeHandoff: !steamAdopted,
    skippedDepots: handoff.skippedDepots
  })
}

/**
 * quick-260821-le0: closes the 32-bit Mac Steam orphan defect at the
 * "stop creating new ones" end. `install()`'s `routeThroughBottle` branch
 * calls this as its FIRST statement, before the bridge/bottle-provisioning
 * checks below — a demoted title can be bridge-eligible AND already hold
 * a leftover native i386 install at the same time (the HOARD/63000 shape
 * that made this defect visible).
 *
 * Triple-gated, ALL of:
 *  1. `isAppleSiliconMac` — the load-bearing safety gate. i386 STILL RUNS
 *     on an Intel Mac, so an Intel host must keep its native copy. Never
 *     widen this to a bare `isMac` or to a negated-Intel-probe equivalent
 *     (see environment.ts's own comment on the positive-probe requirement).
 *  2. `steamGame.deps.stores.steam.steamMetadataStore.get(appId)?.mac_arch === '32'` — the specific
 *     demotion signal, read directly rather than via `isBottleEligible()`,
 *     which is also true for a merely-not-mac-native title whose native
 *     install is a DIFFERENT case and out of scope here.
 *  3. `readAcfState(deps, appId, 'native').state === 'installed'` — the guard
 *     `install()` has never had.
 *
 * On a match: `removeSteamInstallCopy` deletes the native copy, then
 * `pollUninstallOnce('native')` is the ONLY state update on this path —
 * it is the existing honest reconciliation mechanism, re-probing bottle/
 * bridge for a survivor and re-resolving `install_path`, or flipping to
 * not-installed when nothing survives. No `library.set()` is hand-written
 * here and no badge is force-flipped in either direction (the badge
 * follows confirmed on-disk ACF state, per the locked constraint and
 * `60e89349a`) — a transient "Game Uninstalled" toast immediately before
 * the bottle install starts is ACCEPTED as honest, not papered over.
 *
 * A cleanup failure is never fatal to the install: the whole body is
 * wrapped in try/catch and only `logWarning`s on failure, following the
 * same shape as the resume pre-step's own call site above.
 */
async function removeDemotedNativeOrphan(steamGame: SteamGame): Promise<void> {
  try {
    if (!isAppleSiliconMac) {
      return
    }

    if (
      steamGame.deps.stores.steam.steamMetadataStore.get(steamGame.appId)
        ?.mac_arch !== '32'
    ) {
      return
    }

    const nativeState = await readAcfState(
      steamGame.deps,
      steamGame.appId,
      'native'
    )
    if (nativeState.state !== 'installed') {
      return
    }

    const result = await removeSteamInstallCopy(
      steamGame.deps,
      steamGame.appId,
      'native'
    )
    logInfo(
      `SteamGame: removeDemotedNativeOrphan removed appId ${steamGame.appId}'s native install (result: ${result.status})`,
      LogPrefix.Steam
    )

    await pollUninstallOnce(steamGame.deps, steamGame.appId, 'native')
  } catch (error) {
    logWarning(
      [
        `SteamGame: removeDemotedNativeOrphan failed for appId ${steamGame.appId}, continuing with install:`,
        error
      ],
      LogPrefix.Steam
    )
  }
}

/**
 * 51-REVIEW WR-08: true when an interrupted native download for this appId
 * targeted the Phase 17 GameLibSteam bottle -- the install-start breadcrumb
 * (the markStarted resume op, written before the download and cleared only
 * on success) points at that bottle's steamapps dir. The breadcrumb, not an
 * ACF, is the signal: a hard kill runs no JS, so an interrupted download
 * leaves no `appmanifest_*.acf` at all. A COMPLETE GameLibSteam install never
 * reaches install() (it is already installed), so the breadcrumb covers the
 * resume case the review names.
 */
function hasBottledSteamCopy(steamGame: SteamGame): boolean {
  const breadcrumb = steamGame.deps.steamSession.libraryState.library.get(
    steamGame.appId
  )?.install?.steamResumeTargetSteamappsDir
  if (typeof breadcrumb !== 'string' || breadcrumb === '') {
    return false
  }
  const steamappsDir = bottle.getBottleSteamappsDir(
    steamGame.deps.paths,
    steamGame.deps.steamBottle.getSteamBottleSettings().wineCrossoverBottle
  )
  return resolve(breadcrumb) === resolve(steamappsDir)
}

function crossoverRequiredError(_steamGame: SteamGame): InstallResult {
  return {
    status: 'error',
    error: i18next.t(
      'gamelib:steam.install.crossoverRequired',
      'CrossOver is required to install Windows games on macOS. Install it from codeweavers.com, then try again.'
    )
  }
}
