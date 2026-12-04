import type { SteamGameInfo } from 'common/types/steam'
import type { ManagerDeps } from 'backend/services/types'
import {
  ExecResult,
  InstallPlatform,
  InstallInfo,
  LaunchOption
} from 'common/types'
import { LibraryManager } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import SteamGame from '../games'
import { SteamRouterGame } from '../router/steamRouter'
import { steamlibReconcile } from '../mirror/libraryShims'
import { refreshThroughRust } from '../session/refreshShim'
import { refreshInstallState, verifyFlippedNative } from './installReconcile'
import { steaminstallDetectUpdates } from '../session/installShims'
import { parseUpdateStates } from '../session/installReplies'
import type { SteamUpdateState } from '../mirror/updateTypes'
import { wasAutoUpdateAttempted } from '../autoUpdateAttempts'
import type { SteamLaunchWatchRegistry } from '../steamLaunchWatch'

/** The collaborators SteamLibraryManager uses; narrowed by its own plan. */
export type SteamManagerDeps = ManagerDeps

export default class SteamLibraryManager implements LibraryManager {
  constructor(private readonly deps: SteamManagerDeps) {}

  /**
   * Per-boot holder of the Steam launch watches (261111-9mj). An instance
   * field by design, not module state (backend-di-ceilings).
   */
  readonly launchWatches: SteamLaunchWatchRegistry = new Map()

  /**
   * On startup: the owner serves the persisted library at once (it hydrates the mirror at boot), then one bounded boot
   * reconcile (D-13) SURFACES (never auto-drives) any in-progress install detected on disk or by breadcrumb as
   * resumable (D-07, softened by steam-startup-resume-crash / D-04), clears a breadcrumb whose manifest is already
   * fully installed (260821-rb5), diffs the install state and rewrites stale art URLs, all in Rust. It is bounded at
   * 12 s here over the owner's 10 s: on a timeout or a refusal one line is logged and startup goes on. The native
   * installs in flight are named in the call so the surface skips a title a live install owns (T-23-14). Then a
   * background sync when online and logged in (D-01 / D-09).
   */
  async init(): Promise<void> {
    // quick 261029-pkp / D-09: the shell used to re-arm persisted "Restart Steam to finish" holds
    // at start. Phase 81 removed that re-arm; boot migrates any hold an older build persisted into
    // a watched pending-adoption record (adoptionWatch.migrateRestartHolds) and no hold survives.
    try {
      const outcome = await steamlibReconcile(this.deps, { mode: 'boot' })
      await verifyFlippedNative(this.deps, outcome.flippedNative)
    } catch (err) {
      logWarning(
        [
          'Steam: the boot install-state reconcile did not finish (never blocks startup):',
          err
        ],
        LogPrefix.Steam
      )
    }

    // Background sync once per session (D-01 / D-03). quick-260817-d61: names
    // the deferral's log line 'startup' rather than an empty label — the gate
    // itself lives at the top of refresh() below, not here; this call never
    // unlocks anything (noteSteamAuthTrigger('startup') is never deliberate).
    if (this.deps.steamUser.isLoggedIn()) {
      this.deps.steamSession.authTrigger.noteSteamAuthTrigger('startup')
      this.deps.onlineMonitor.runOnceWhenOnline(() => this.refresh())
    }
  }

  /** The thin router over Rust's Steam launch, install and route ops (90.2-24, SC3). */
  getGame(id: string): SteamRouterGame {
    return new SteamRouterGame(id, this.deps)
  }

  async refresh(): Promise<ExecResult | null> {
    return refreshThroughRust(this.deps)
  }

  /**
   * Returns the GameInfo for a given appName.  Delegates to SteamGame so that
   * the lazy metadata fetch (artwork, description, genres — LIB-04) is
   * triggered regardless of whether callers use the library manager or the
   * per-game entry point. The library is the read-only mirror of Rust's owner (D-01),
   * hydrated at boot; an app it does not hold is a miss.
   */
  getGameInfo(
    appName: string,
    _forceReload?: boolean
  ): SteamGameInfo | undefined {
    // Delegate to SteamGame — reads shared library Map and fires lazy fetch
    // (fetchMetadataIfNeeded) when art_cover is empty (plan 02-03)
    const fromGame = new SteamGame(appName, this.deps).findGameInfo()
    return fromGame?.app_name ? fromGame : undefined
  }

  getListOfGames(): SteamGameInfo[] {
    return [...this.deps.steamSession.libraryState.library.values()]
  }

  /**
   * D-07 (phase 34.13): deliberate stub returning `undefined` — Steam
   * exposes no pre-install size, and computing one for real would need an
   * authenticated Steam CM connection plus per-depot round trips (D-06),
   * far more than this call should ever cost.
   * The Steam install dialog never calls the frontend `getInstallInfo`
   * helper and never gates Install on `diskSize`, so this stub can't hang
   * it — the historical failure mode it used to imply, `DownloadDialog`
   * spinning forever on the "download size" string, can't recur here.
   * `InstallGameModal.ts`'s short-circuit is no longer the only defense —
   * the dialog's own D-06 contract is.
   */
  async getInstallInfo(
    _appName: string,
    _installPlatform: InstallPlatform,
    _options: {
      branch?: string
      build?: string
      lang?: string
      retries?: number
    }
  ): Promise<InstallInfo | undefined> {
    return undefined
  }

  /**
   * checkGameUpdates calls listUpdateableGames then listAutoUpdateableGames, so the first hands
   * its detection pass to the second (one-shot): one refresh is one detection pass (todo
   * 2026-11-13).
   */
  private pendingDetection: Promise<SteamUpdateState[]> | undefined

  /**
   * One whole-library detection pass, in Rust (`steaminstall_detect_updates`, 90.1-25). A malformed reply is no
   * states; a rejection propagates to the callers' own catch, which logs it as the TS pass's failure did.
   */
  private detectUpdates(): Promise<SteamUpdateState[]> {
    return steaminstallDetectUpdates(this.deps).then(parseUpdateStates)
  }

  /** Phase 74: stale appIds (bridge and registered) for the badge list; 'unknown' is never listed (D-15). */
  async listUpdateableGames(): Promise<string[]> {
    const p = this.detectUpdates()
    this.pendingDetection = p
    // Nobody may await it (no auto list follows): never an unhandled rejection.
    p.catch(() => undefined)
    try {
      return (await p)
        .filter((s) => s.state === 'stale')
        .map((s) => s.appId)
        .sort()
    } catch (error) {
      logWarning(['Steam update detection failed:', error], LogPrefix.Steam)
      return []
    }
  }

  /** Phase 74 D-02: only bridge games are ever queued without a click; CR-02 drops an already-attempted build. */
  async listAutoUpdateableGames(): Promise<string[]> {
    const p = this.pendingDetection ?? this.detectUpdates()
    this.pendingDetection = undefined
    try {
      const out: string[] = []
      for (const s of await p) {
        if (s.state !== 'stale' || s.kind !== 'bridge') continue
        if (wasAutoUpdateAttempted(this.deps, s)) {
          logInfo(
            `Steam: skipping auto-update for appId ${s.appId}: build ${s.targetBuild ?? '?'} already attempted this session`,
            LogPrefix.Steam
          )
          continue
        }
        out.push(s.appId)
      }
      logInfo(`Steam: auto-update candidates=${out.length}`, LogPrefix.Steam)
      return out.sort()
    } catch (error) {
      logWarning(['Steam update detection failed:', error], LogPrefix.Steam)
      return []
    }
  }

  async changeGameInstallPath(
    _appName: string,
    _newPath: string
  ): Promise<void> {
    // Phase 3: install operations
  }

  changeVersionPinnedStatus(_appName: string, _status: boolean): void {
    // Phase 3: install operations
  }

  /**
   * Steam install state is always derived from ACF on disk (D-10).
   * This method is intentionally a no-op — callers that need to reconcile
   * install badges should use refreshInstallState() instead.
   * The LibraryManager interface requires this method, but for Steam the
   * source of truth is always the ACF StateFlags bit 4, never a boolean flag.
   */
  installState(_appName: string, _state: boolean): void {
    // Intentional no-op: Steam install state derives from ACF (D-10).
    // Use refreshInstallState() to reconcile badges from live ACF data.
  }

  async refreshInstallState(): Promise<void> {
    return refreshInstallState(this.deps)
  }

  getLaunchOptions(_appName: string): LaunchOption[] {
    return []
  }
}
