/**
 * The TS half of the Steam install (D-04, 90.2-19): the bridge install and the demoted native orphan's removal.
 * Scheduled: `deletedBy: 96.4` (both are 98's per the RESEARCH inventory; 96.3-18 re-dates them).
 *
 * Since 96.3-13 the bottle terminal is Rust's. `steamlaunch_install` runs the bottled depot install into the
 * `GameLibSteam` bottle's own `steamapps`, sends the route notice and the bottle setup request, marks a forced finished
 * install, and answers the CrossOver-required and session-refused refusals, so what this file runs from Rust's answer
 * is the bridge arm alone: `installBridgeGame`, then for a forced finished install the forced mark. The wire carries
 * `{ route: 'bridge', forceWindowsViaBottle, nativeOrphan }` for it, with no notice and no bottle target.
 *
 * The demoted native orphan (quick-260821-le0) is removed by the router's `install()` BEFORE it asks Rust (96.3-13,
 * PD-08): the bottle terminal runs inside `steamlaunch_install`, so the removal can no longer follow the answer. The
 * removal needs the TS-only removal reads (90.2-19). `settleInstallAnswer` keeps the arm for a finished answer that
 * still flags one and re-checks the same gates.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { InstallArgs } from 'common/types'
import { InstallResult } from 'common/types/game_manager'
import type {
  SteamBridgeKnownBadReason,
  SteamBridgeRouteReason
} from 'common/types/steam'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { isAppleSiliconMac } from 'backend/constants/environment'
import { pollUninstallOnce } from './library/uninstallPolling'
import { readAcfState, removeSteamInstallCopy } from './library/acfState'
import { markForcedWindowsViaBottle } from './gameSessionState'
import type { SteamGameHandle } from './router/steamGameHandle'
import { installBridgeGame } from './bridgeInstallDriver'

/** The `steamBridgeRouteNotice` payload a route owes before any install (Rust sends it; the shape is its read schema). */
export interface BridgeRouteNotice {
  appName: string
  reason: SteamBridgeRouteReason
  knownBadReason: SteamBridgeKnownBadReason | null
  missingSymbols: string[]
  route: 'bridge' | 'bottle'
  userRoute: 'bridge' | 'bottle' | null
  forceWindowsViaBottle?: true
}

/** A bridge route answer: Rust's `install_route` `{ route: 'bridge', forceWindowsViaBottle }`. */
export interface BottleOrBridgeRoute {
  route: 'bridge'
  /** The Windows-via-bottle override was requested and accepted. */
  forceWindowsViaBottle: boolean
}

/**
 * The bridge install Rust routed to the TS half: `installBridgeGame`, and for a forced install that finished, the mark
 * that makes launch() and isNative() follow the forced verdict.
 */
export async function installBottleOrBridge(
  steamGame: SteamGameHandle,
  args: InstallArgs,
  answer: BottleOrBridgeRoute
): Promise<InstallResult> {
  const { forceWindowsViaBottle } = answer
  if (forceWindowsViaBottle) {
    logInfo(
      `SteamGame: forced-Windows install of appId ${steamGame.appId} routed by the bridge verdict`,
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
 * quick-260821-le0: closes the 32-bit Mac Steam orphan defect at the
 * "stop creating new ones" end. The router's `install()` calls this before
 * it asks Rust to route and install (96.3-13, PD-08: the bottle terminal runs
 * in Rust now, so it can no longer follow the answer) — a demoted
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
export async function removeDemotedNativeOrphan(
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
