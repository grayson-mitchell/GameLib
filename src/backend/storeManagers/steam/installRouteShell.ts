/**
 * The interim install route shell (Phase 90.1, 90.1-22, user ruling 1 on SC4 versus D-05). Scheduled:
 * `deletedBy: 90.2`. A mechanical lift of `install()` out of `gameInstall.ts` (the 62-06 precedent: no behaviour
 * change), plus the Mac Steam adoption tail lifted out of `gameInstallDepot.ts`. It is a new scheduled file, not a
 * renamed `games.ts` (D-08).
 *
 * The routing stays TS until 90.2: the bridge versus bottle versus native choice, the native-install setting check,
 * and the adoption tail. The bottle-eligible branch (the CrossOver check, `removeDemotedNativeOrphan`, the bridge
 * notice, the bottle setup request, the bridge and bottled installs and the forced mark) is
 * `bottleInstallRoute.ts`'s `installBottleOrBridge` (96), and the bridge prescreen with its re-resolve is
 * `bridge/bridgeInstallPrescreen.ts` (95), both moved out of here unchanged by 90.2-19 (D-04). The terminals it
 * reaches are Rust, through the steaminstall shims. The substitutions, and nothing else:
 *  - the resume pre-step calls `steaminstallResume` (was `library/resume.ts`);
 *  - the bridge prescreen calls `steaminstallPrescreen`, still on its own `prescreen` lease (was
 *    `prescreenBridgeDepots`);
 *  - the bottle-native and native terminals call `installDepotDownload` (`installFlight.ts`) with the same options as
 *    `installBottleNative` and `installNative`, and `afterRun` set to the adoption tail (the bottle-native terminal
 *    without it since 90.2-19: a bottle install answers no handoff);
 *  - the adoption tail's InstallApp adoption request goes through `steaminstallHelperRequest` (kind `install`);
 *  - the `steam://install` branch calls `steaminstallHandoff` with `experimentalInstallApp` read from the setting
 *    here, its one reader.
 */

import { dirname } from 'node:path'
import { InstallArgs } from 'common/types'
import { InstallResult } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { isMac } from 'backend/constants/environment'
import { startInstallPolling } from './library/installPolling'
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
  steaminstallResume
} from './session/installShims'
import {
  parseInstallAppOutcome,
  parseInstallReply
} from './session/installReplies'
import type SteamGame from './games'
import {
  clearStaleBridgeVerdict,
  ensurePlatformsCaptured
} from './gameEligibility'
import { isBottleEligibleFromMirror } from './router/memberReads'
import { installDepotDownload, type InstallFlightReply } from './installFlight'
import {
  bottleOrBridgeRouteAnswer,
  installBottleOrBridge
} from './bottleInstallRoute'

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
    forceWindowsViaBottle ||
    isBottleEligibleFromMirror(steamGame.deps, steamGame.appId)

  if (routeThroughBottle) {
    // D-04 (90.2-19): the bottle-eligible branch, lifted whole into bottleInstallRoute.ts. Its route answer is built
    // from the TS reads (bottleOrBridgeRouteAnswer) until the router passes Rust's install_route answer.
    return installBottleOrBridge(steamGame, args, () =>
      bottleOrBridgeRouteAnswer(steamGame, forceWindowsViaBottle)
    )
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
