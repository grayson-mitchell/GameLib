/**
 * The bottle-or-bridge half of the Steam install (D-04, 90.2-19). Scheduled: `deletedBy: 96`. The bottle-eligible
 * branch of `installRouteShell.ts`'s `install()`, moved unchanged (the 62-06 precedent: no behaviour change) with its
 * helpers `removeDemotedNativeOrphan`, `installBottleNative` and `crossoverRequiredError`. The router's install member
 * (90.2-24) calls it with Rust's answer; the bridge install ports in 95 and the bottle in 96.
 *
 * The route answer. Rust's `install_route` (90.2-18) answers a bridge or bottle install as `{ route,
 * forceWindowsViaBottle, notice }` and runs no install step; `installBottleOrBridge` runs the TS half from that shape.
 * It reads the answer through `routeAnswer()` AFTER the CrossOver probe and the demoted-orphan removal, because those
 * two ran first in `install()` and the route reads after them (the route goldens pin the order). The route verdict, the
 * WR-08 keep-bottled check and the bridge prescreen that built the answer in TS are Rust's (`route.rs`); 90.2-25
 * deleted their TS twins with the install route shell.
 *
 * One deliberate difference from the shell: the bottled depot install passes no `afterRun`. The shell's was the Mac
 * Steam adoption tail, which returns at once without a `handoff`, and `steaminstall_install` never answers a handoff
 * for a `pollerSource` install (gamelib-steaminstall install.rs: the bottle or bridge install polls its own steamapps).
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import i18next from 'i18next'
import { InstallArgs } from 'common/types'
import { InstallResult } from 'common/types/game_manager'
import type {
  SteamBridgeKnownBadReason,
  SteamBridgeRouteReason
} from 'common/types/steam'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { isMac, isAppleSiliconMac } from 'backend/constants/environment'
import { pollUninstallOnce } from './library/uninstallPolling'
import { readAcfState, removeSteamInstallCopy } from './library/acfState'
import * as bottle from './bottle'
import { markForcedWindowsViaBottle } from './gameSessionState'
import type { SteamGameHandle } from './router/steamGameHandle'
import { installDepotDownload } from './installFlight'
import { installBridgeGame } from './bridgeInstallDriver'

/** The `steamBridgeRouteNotice` payload a route owes before any install. */
export interface BridgeRouteNotice {
  appName: string
  reason: SteamBridgeRouteReason
  knownBadReason: SteamBridgeKnownBadReason | null
  missingSymbols: string[]
  route: 'bridge' | 'bottle'
  userRoute: 'bridge' | 'bottle' | null
  forceWindowsViaBottle?: true
}

/** A bridge or bottle route answer: Rust's `install_route` `{ route, forceWindowsViaBottle, notice }`. */
export interface BottleOrBridgeRoute {
  route: 'bridge' | 'bottle'
  /** The Windows-via-bottle override was requested and accepted. */
  forceWindowsViaBottle: boolean
  /** The notice owed before any install, `null` when none is. */
  notice: BridgeRouteNotice | null
  /** The verdict's reason, for the forced-Windows bridge log line only (Rust's answer does not carry it). */
  reason?: SteamBridgeRouteReason | null
}

/** What `routeAnswer()` answers: the route, or the install result that ends the install (a refused prescreen lease). */
export type BottleOrBridgeAnswer =
  | BottleOrBridgeRoute
  | { refusal: InstallResult }

/**
 * The bottle-eligible (or forced Windows-via-bottle) install: the CrossOver probe, the demoted native orphan, then
 * the route answer's notice, bridge install, bottle setup request or bottled depot install, and the forced mark.
 */
export async function installBottleOrBridge(
  steamGame: SteamGameHandle,
  args: InstallArgs,
  routeAnswer: () => Promise<BottleOrBridgeAnswer>
): Promise<InstallResult> {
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

  const answer = await routeAnswer()
  // Phase 54: a refused prescreen lease ends the install here.
  if ('refusal' in answer) return answer.refusal
  const { forceWindowsViaBottle, notice } = answer

  if (crossoverMissing && answer.route !== 'bridge') {
    logWarning(
      `SteamGame: CrossOver is not installed — bottled-Steam install of appId ${steamGame.appId} stopped (precondition, not a bridge failure)`,
      LogPrefix.Steam
    )
    return crossoverRequiredError(steamGame)
  }

  if (notice !== null) {
    logInfo(
      `SteamGame: appId ${steamGame.appId} ${notice.route} route (${notice.reason}) requires a user notice before any install -- deferring to the in-app dialog`,
      LogPrefix.Steam
    )
    steamGame.deps.sendFrontendMessage('steamBridgeRouteNotice', notice)
    return { status: 'done', deferredToSetup: true }
  }

  if (answer.route === 'bridge') {
    if (forceWindowsViaBottle) {
      logInfo(
        `SteamGame: forced-Windows install of appId ${steamGame.appId} routed by the bridge verdict: ${answer.route}/${String(answer.reason)}`,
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
  // (non-bottle-eligible) native opt-in branch uses, just with the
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

/**
 * An install Rust finished itself (90.2-18: a native install, or a CrossOver-required, session-refused or setup-required
 * refusal): the TS half that remains is the demoted native orphan, which Rust flags (`nativeOrphan`) but cannot remove,
 * because the removal needs the TS-only removal reads (90.2-19). `removeDemotedNativeOrphan` re-checks its own three
 * gates, the ones behind Rust's flag. Then the install's own result.
 */
export async function settleInstallAnswer(
  steamGame: SteamGameHandle,
  answer: { result: InstallResult; nativeOrphan: boolean }
): Promise<InstallResult> {
  if (answer.nativeOrphan) await removeDemotedNativeOrphan(steamGame)
  return answer.result
}

/**
 * The bottle-native terminal (D-15): the Windows depot into the GameLibSteam bottle's steamapps, its own poll. No
 * `afterRun`: a `pollerSource` install answers no handoff, so the shell's adoption tail never acted here.
 */
async function installBottleNative(
  steamGame: SteamGameHandle,
  args: InstallArgs
): Promise<InstallResult> {
  const targetSteamappsDir = bottle.getBottleSteamappsDir(
    steamGame.deps.paths,
    steamGame.deps.steamBottle.getSteamBottleSettings().wineCrossoverBottle
  )
  return installDepotDownload(steamGame, args, {
    targetSteamappsDirOverride: targetSteamappsDir,
    os: 'windows',
    pollerSource: 'bottle'
  })
}

/**
 * quick-260821-le0: closes the 32-bit Mac Steam orphan defect at the
 * "stop creating new ones" end. `installBottleOrBridge()` calls this before
 * the route answer is read, after only the CrossOver probe — a demoted
 * title can be bridge-eligible AND already hold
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
 * same shape as the resume pre-step's own call site in `install()`.
 */
async function removeDemotedNativeOrphan(
  steamGame: SteamGameHandle
): Promise<void> {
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

function crossoverRequiredError(_steamGame: SteamGameHandle): InstallResult {
  return {
    status: 'error',
    error: i18next.t(
      'gamelib:steam.install.crossoverRequired',
      'CrossOver is required to install Windows games on macOS. Install it from codeweavers.com, then try again.'
    )
  }
}
