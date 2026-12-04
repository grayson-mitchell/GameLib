import type { SteamGameInfo } from 'common/types/steam'
import i18next from 'i18next'
import {
  ExtraInfo,
  GameInfo,
  GameSettings,
  ExecResult,
  InstallArgs,
  LaunchOption
} from 'common/types'
import { GOGCloudSavesLocation } from 'common/types/gog'
import { Game, InstallResult, RemoveArgs } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type LogWriter from 'backend/logger/targetWriter'
import {
  addShortcuts as addShortcutsUtil,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import type { ManagerDeps } from 'backend/services/types'
import { cancelDelegatedInstall } from './library/installPolling'
import type { NonCrossoverEngine } from 'common/types/engine'
import type { EnginePin } from 'common/types/engine'
import {
  findSteamGameInfo,
  isBottleEligibleFromMirror,
  isNativeFromMirror,
  isSteamGameAvailable,
  steamExtraInfo
} from './router/memberReads'
import { getBottleGameSettings } from './bridge/bottleGameSettings'
import { updateBridgeRoute } from './bridge/bridgeUpdateRoute'
import { install } from './installRouteShell'
import { ensureBuiltInEngineForInstall } from './gameInstallBridge'
import { launch } from './gameLaunch'
import { sendLaunchDone } from './bridge/bridgeLaunchNotices'
import { stopBridgeSession } from './bridge/bridgeStopProbe'
import { getSteamDirectLaunchVerdict } from './directLaunch/directLaunchProbes'
import { launchWithoutSteam } from './directLaunch/launchWithoutSteam'
import {
  STEAM_DIRECT_TRACK_RUNNER,
  type DirectLaunchVerdict
} from './directLaunch/directLaunchVerdict'
import { stopSteamLaunchedGame } from './stopSteamLaunchedGame'
import { cancelSteamLaunchWatch } from './steamLaunchWatch'
import { steamLaunchedStopDeps } from './steamLaunchedDeps'
import { moveInstall, repair, syncSaves } from './gameMaintenance'
import { uninstall } from './uninstallRouteShell'
import { clearAutoUpdateAttempt } from './autoUpdateAttempts'
import { isSteamExperimentalInstallAppEnabled } from './experimentalInstallAppSetting'
import { steaminstallUpdateNative } from './session/installShims'
import { parseInstallResult } from './session/installReplies'
import { steamlibInstallClear } from './mirror/libraryShims'
import { readAcfUpdateState } from './library/acfUpdateState'
import type { SteamGameHandle } from './router/steamGameHandle'

export default class SteamGame implements SteamGameHandle, Game {
  readonly appId: string
  /** Read by the install/uninstall/launch entry modules (66.1 R3). */
  readonly deps: ManagerDeps

  constructor(appId: string, deps: ManagerDeps) {
    this.appId = appId
    this.deps = deps
  }

  /**
   * Returns the Heroic GameConfig defaults for this game.
   * autoSyncSaves resolves false by default — Steam Cloud is Steam-managed;
   * launcher.ts:151 skips syncSaves when autoSyncSaves is false.
   * Analog: nile/games.ts lines 65-68.
   *
   * D-11/Phase 17: a confirmed-not-native macOS game resolves the dedicated
   * bottle's GameSettings (getSteamBottleSettings) instead of an empty
   * per-appId GameConfig — launcher.ts's pre-launch checkWineBeforeLaunch
   * (which now runs for these games since isNative() is false) must see the
   * bottle's real wineVersion/wineCrossoverBottle, not an empty config.
   */
  async getSettings(): Promise<GameSettings> {
    if (isBottleEligibleFromMirror(this.deps, this.appId)) {
      return getBottleGameSettings(this)
    }
    const gameConfig = this.deps.gameConfigs.get(this.appId)
    return gameConfig.config || (await gameConfig.getSettings())
  }

  /**
   * Returns the in-memory library entry for this game synchronously.
   * When artwork is missing (first access), fires a non-blocking metadata
   * fetch as a side effect — caller gets the current entry immediately
   * and the frontend receives an updated push once the fetch resolves.
   *
   * The entry comes from the library mirror, the read-only view of Rust's owner (Phase 89, D-01); the owner hydrates
   * it at boot, so an owned, previously-installed game is there before the first caller asks. A miss would resolve as
   * "not installed" and get persisted into the frontend's `nonAvailableGames` localStorage exclusion list (debug
   * session steam-library-22-games-missing), which is why the boot pull and the owner's full frame at READY fill the mirror
   * before the first read matters.
   *
   * Quick task 260905-luf (D-01): when the mirror misses (below), this deliberately still returns the `{}`
   * sentinel rather than a populated stub — that is a DECISION, not an
   * oversight. `{}` is a cross-runner protocol shared by five store
   * managers: `dispatch.ts:88` converts it to `null` for the frontend,
   * `appShellFlowRegistration.ts:536`'s tray runner resolution relies on a
   * falsy `app_name` to skip this runner, and `library.ts:1257`'s own
   * persisted-cache fallback relies on the same falsy check. Populating a
   * stub here would silently break all three. What WAS silent — the miss
   * itself — is now logged once per appId (T-luf-01/T-luf-02) so it is at
   * least observable; every DownloadManager title consumer is expected to
   * fall back through `resolveGameTitle` (downloadmanager/utils.ts) rather
   * than assume this method never returns an empty object.
   *
   * WR-07: the sentinel is typed `GameInfo` (the union), not `SteamGameInfo`, so
   * `isStoreGame(gi, 'steam')` and `gi.runner === 'steam'` agree (both false on a
   * miss). Steam-internal code that needs Steam-only fields, or forwards the whole
   * object, must call `findGameInfo()` and handle `undefined`.
   */
  getGameInfo(): GameInfo {
    return this.findGameInfo() ?? ({} as GameInfo)
  }

  /**
   * The cached SteamGameInfo, or `undefined` on a double cache miss (the library mirror).
   * Does everything `getGameInfo()` documents above except returning the `{}` sentinel.
   */
  findGameInfo(): SteamGameInfo | undefined {
    return findSteamGameInfo(this.deps, this.appId)
  }

  /**
   * Returns the in-memory GameInfo.extra (populated by fetchMetadataIfNeeded)
   * or a safe default when extra is absent.
   * Analog: nile/games.ts lines 95-107.
   */
  async getExtraInfo(): Promise<ExtraInfo> {
    return steamExtraInfo(this.deps, this.appId)
  }

  async importGame(): Promise<ExecResult> {
    logWarning(
      `SteamGame.importGame not implemented until Phase 2 (appId: ${this.appId})`,
      LogPrefix.Steam
    )
    return { stdout: '', stderr: 'Steam library not implemented until Phase 2' }
  }

  onInstallOrUpdateOutput(
    _action: 'installing' | 'updating',
    _data: string,
    _totalDownloadSize: number
  ): void {
    logWarning(
      `SteamGame.onInstallOrUpdateOutput not implemented until Phase 2 (appId: ${this.appId})`,
      LogPrefix.Steam
    )
  }

  /**
   * Delegates install to the Steam client via the steam://install protocol.
   * The appId is validated by buildSteamProtocolUrl (T-03-01 mitigation) before
   * any URL is constructed.
   *
   * Does NOT call sendProgressUpdate itself — Steam owns the download. The
   * OFF-path pollInstallOnce() poller (library.ts) DOES stream a live
   * percent/downSpeed/eta over the same progressUpdate channel, derived from
   * the ACF's own byte counters, so the frontend still shows real progress
   * even though install() here never drives it directly. Install state is
   * never optimistically flipped on click (D-02); badge reconciliation
   * happens when the user tabs back (focus → ACF re-read, D-01).
   *
   * Phase 17 (D-10/D-11): a confirmed-not-native macOS game routes through the
   * bottled Steam client instead of native steam:// — see isBottleEligible().
   *
   * D-17 (34.13-06): an explicit install-time override
   * (args.steamForceWindowsViaBottle) can additionally route a CONFIRMED
   * mac-native game into that same bottled path. Read ONLY from this
   * explicit InstallArgs field — never from platformToInstall, which
   * installSteamGame() hardcodes to 'Windows' for EVERY Steam install and
   * which this backend reads nowhere else; keying on it would flip every
   * mac-native install into the bottle. Triple-gated at the top of the
   * method body: the field is `=== true`, the host isMac (D-18 — GameLib
   * owns no Windows-compat path for Steam on Linux/Windows), and the
   * persisted steamMetadataStore is_windows_native verdict is `=== true`.
   * false/undefined on any gate fails closed to today's routing. It is a
   * boolean OR at the branch head — it can only turn a false
   * isBottleEligible() verdict true, never remove an already-eligible game
   * from the bottle path, and it deliberately does NOT extend
   * isBridgeEligible() (a forced install never enters the Phase 24 bridge).
   * ⚠ Unplanned lifecycle divergence (T-34.13-06-06): the override is
   * install-time only and is not persisted, so getSettings()/isNative()/
   * launch()/uninstall() remain unaware of a forced install after this call
   * returns — see 34.13-06-SUMMARY.md's handoffs for the full escalation.
   */
  install(args: InstallArgs): Promise<InstallResult> {
    return install(this, args)
  }

  /**
   * the engine switch's pin source: downloads with the same engine-download statuses as a launch.
   *
   * @internal Public only so lifted modules reach it via
   * steamGame.restorePinEngine() (class-bound callback handed to the engine switch
   * by gameInstall/gameLaunch); do not call from outside steam/.
   */
  restorePinEngine = async (
    pin: EnginePin
  ): Promise<NonCrossoverEngine | null> => {
    const result = await ensureBuiltInEngineForInstall(this, pin)
    return 'status' in result ? null : result
  }

  /**
   * Per-OS confirmed-not-native check (D-11).
   *
   * Non-macOS (Linux/Windows) always returns true — those platforms keep the
   * native steam:// delegation unchanged; Proton is Steam's own concern.
   *
   * On macOS, returns true (native path) UNLESS the game has been CONFIRMED
   * not-native via a completed appdetails fetch: `platformsCaptured === true`
   * (a lazy-fetch has actually recorded platform data) AND `is_mac_native ===
   * false`. A never-synced entry defaults `is_mac_native` to false in
   * library.ts (D-11 nuance), which is ambiguous on its own — requiring
   * platformsCaptured===true prevents a freshly-synced game (whose real
   * platform support isn't known yet) from being misrouted into the bottle.
   */
  isNative(): boolean {
    return isNativeFromMirror(this.deps, this.appId)
  }

  /**
   * Writes the per-OS shortcut through the shared shortcuts module. The target is
   * `gamelib://launch?appName={appId}&runner=steam`; protocol.ts hands that to
   * dispatchSteamLaunch, so a shortcut launch takes the same bridge/bottle/native route as the
   * Play button. It deliberately does not open `steam://rungameid` directly, which would skip
   * that routing.
   */
  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts(): Promise<void> {
    await removeShortcutsUtil(this.deps, this)
  }

  /**
   * Delegates launching to the Steam client through a steam:// URL:
   * `steam://launch/<appId>/Dialog` on Windows (quick 261029-i1n) and
   * `steam://rungameid/<appId>` on macOS and Linux.
   * The appId is validated by buildSteamProtocolUrl (T-03-01 mitigation) before
   * any URL is constructed or passed to shell.openExternal.
   *
   * isNative() returns true for non-eligible games, so launcher.ts skips
   * checkWineBeforeLaunch — Proton selection is fully delegated to Steam
   * (GAME-04 / D-06). For a bottle-eligible confirmed-not-native macOS game
   * (D-10/D-11), isNative() is false, so launcher.ts's launchEventCallback
   * runs checkWineBeforeLaunch BEFORE calling this method (using the
   * getSteamBottleSettings() result from getSettings()) — this method then
   * dispatches the actual launch to the bottled Steam client.
   *
   * Does NOT call sendGameStatusUpdate — Steam client owns the 'playing' state.
   */
  launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    return launch(this, _logWriter, _launchArguments, _args, _skipVersionCheck)
  }

  /** quick 261117-p38: whether this game may launch without the Steam client. */
  getDirectLaunchVerdict(): Promise<DirectLaunchVerdict> {
    return getSteamDirectLaunchVerdict(this)
  }

  /** quick 261117-p38: launch without Steam (Mac-native spawn or bridge hand-off). */
  launchWithoutSteam(): Promise<boolean> {
    return launchWithoutSteam(this)
  }

  moveInstall(_newInstallPath: string): Promise<InstallResult> {
    return moveInstall(this, _newInstallPath)
  }

  /**
   * quick 261026-lif: restores the game-original steam_api(64).dll behind every
   * placed bridge shim as `<shim>.gamelib-orig`, from the Steam depot. Scope is
   * bridge titles' steam_api originals only; a full-depot verify is out of
   * scope. The next launch sees the new backup and rescans (shimGenerate.ts).
   */
  repair(): Promise<ExecResult> {
    return repair(this)
  }

  syncSaves(
    _arg: string,
    _path: string,
    _gogSaves?: GOGCloudSavesLocation[]
  ): Promise<string> {
    return syncSaves(this, _arg, _path, _gogSaves)
  }

  /**
   * debug/steam-bottle-uninstall-reverts (OPERATOR PRODUCT DECISION, LOCKED):
   * uninstall routing is driven SOLELY by where the library entry's own
   * recorded `install.install_path` resolves (resolveInstallRoot(deps), library.ts)
   * — never by title attributes (isBottleEligible() / forcedWindowsViaBottle /
   * forcedWindowsViaBottle). Those attributes may still legitimately decide OTHER
   * things (install destination, getSettings()/launch() routing) — only the
   * UNINSTALL routing decision changed here.
   *
   * This closes a real data-loss defect: for a DUAL-installed title (one copy
   * in the CrossOver bottle, one native — concretely reproduced with Hoard),
   * title-attribute routing deleted whichever root the ATTRIBUTES pointed at,
   * which could be the copy the user was NOT looking at, while the library
   * entry (and its "uninstalled" toast) kept representing the OTHER, untouched
   * copy. install_path is the single source of truth for what the user is
   * actually looking at, so it is now the single source of truth for what gets
   * deleted:
   *   - resolves inside the bottle's steamapps/common/  -> direct bottle
   *     deletion (uninstallBottleGameDirectly(), unchanged mechanism —
   *     LIVE-CONFIRMED correct, do not re-diagnose)
   *   - resolves inside ANY registered native Steam library's
   *     steamapps/common/ (libraryfolders.vdf can register more than one) ->
   *     native steam://uninstall delegation (unchanged mechanism, below)
   *   - resolves inside NEITHER -> refuse and report an error, delete
   *     nothing. A stale/empty/unresolvable install_path must never fall
   *     through to deleting anything anyway — this is the branch that closes
   *     the wrong-root defect for good.
   *
   * Two pre-existing routing checks are kept EXACTLY as before, ahead of the
   * install_path decision (neither is part of the bottle-vs-native routing bug
   * this fix addresses):
   *   - Phase 24 bridge routing (isBridgeEligible()): the bridge bottle
   *     (GameLibSteamBridge) is a THIRD, separately-provisioned root that
   *     resolveInstallRoot(deps) does not model — see its own JSDoc.
   *   - bottle-eligible-but-unprovisioned (D-10/D-11): nothing could
   *     legitimately be installed in a bottle that was never provisioned;
   *     request guided setup rather than a generic refuse.
   *
   * quick 261106-s3n: with "Delete Steam games directly in GameLib" ON the
   * native root is handled by uninstallNativeInGameLib() instead (refuse while
   * running, Steam's UninstallApp, else GameLib deletes the files itself); no
   * steam:// URL is opened. OFF keeps the delegation below.
   *
   * Native delegation itself is unchanged (one exception, quick 261029-l9w: a
   * Mac install the running Steam never adopted is removed directly, see
   * uninstallUnadoptedNativeDirectly()): does NOT show a GamerLib
   * confirmation dialog — Steam owns its own confirm dialog (D-05). Install
   * state is never optimistically flipped from a click (D-02); badges flip
   * only after confirmed ACF data. After the URL fires we poll the ACF (D-07)
   * so the badge updates without a focus round-trip; the focus re-read (D-01)
   * remains as a backstop.
   */
  uninstall(_args: RemoveArgs): Promise<ExecResult> {
    return uninstall(this, _args)
  }

  async update(
    overwrites?: Parameters<Game['update']>[0]
  ): Promise<InstallResult> {
    const unattended = overwrites?.unattended === true
    // quick-260817-d61: a user-started Update is a deliberate Steam action —
    // unlock the keyring deferral gate as the first statement. An unattended
    // auto-update must not: it may only use a session already unlocked this boot.
    if (!unattended) {
      this.deps.steamSession.authTrigger.noteSteamAuthTrigger('user-install')
      // CR-02: the user acting re-arms auto-update for this game.
      clearAutoUpdateAttempt(this.deps, this.appId)
    }
    // Phase 74: bridge installs get the chunk-level delta (an opt-in DLC change included, quick 261122-rgi);
    // Steam-registered installs are handed to Steam; Phase 17 bottle installs are neither.
    const bridge = updateBridgeRoute(this, overwrites)
    if (bridge) return bridge
    // Quick 261122-rgi (D-01/D-04): GameLib applies an opt-in DLC change only to a bridge install; any other copy is
    // Steam's to change (Phase 74).
    if (overwrites?.steamOptInDlc !== undefined) {
      return {
        status: 'error',
        error: i18next.t(
          'gamelib:steam.optInDlc.steamManaged',
          "Steam manages this copy's optional content. Turn it on or off in Steam."
        )
      }
    }
    if ((await readAcfUpdateState(this.deps, this.appId, 'native')) !== null) {
      if (unattended) {
        logInfo(
          `SteamGame: not auto-updating Steam-registered appId ${this.appId} (D-02)`,
          LogPrefix.Steam
        )
        return { status: 'abort' }
      }
      // 90.1-22: the hand-off to Steam (the running-game refusal, the already-current check, InstallApp or the
      // steam:// details page, the update-aware poll) is Rust's; the setting is read here, its one reader.
      return steaminstallUpdateNative(this.deps, {
        appId: this.appId,
        experimentalInstallApp: isSteamExperimentalInstallAppEnabled(
          this.deps.config
        )
      }).then(parseInstallResult, parseInstallResult)
    }
    return {
      status: 'error',
      error: i18next.t(
        'gamelib:steam.update.notBridgeOrNative',
        'Steam updates this game inside its bottle.'
      )
    }
  }

  /**
   * Marks the game not-installed in the in-memory library Map (keep-entry —
   * mirrors pollUninstallOnce()'s 'absent' branch in library.ts) and notifies
   * the frontend to update its install badge immediately (is_installed: false).
   * This is for cases where Steam's own uninstall dialog has already completed
   * but the in-memory state has not been reconciled via the focus ACF re-read.
   *
   * The entry is intentionally KEPT: removing it would orphan an owned game
   * and drop badge-relevant fields (e.g. mac_arch:'32') during an
   * i386-recovery forceUninstall, which — if a subsequent bottle reinstall
   * does not complete — would leave the game permanently missing from both
   * the library and the persisted store (GAP-18-06-FORCEUNINSTALL-ORPHAN).
   * The owner's `install_clear` op preserves every other field and fabricates
   * no entry for an appId it does not hold (Phase 89).
   */
  async forceUninstall(): Promise<void> {
    // Phase 89 (D-01, D-10): the owner's `install_clear` op keeps the entry, marks it not installed with its install
    // fields dropped, persists it and pushes it; this resolves once the reply is in the mirror.
    await steamlibInstallClear(this.deps, this.appId)
    logInfo(
      `SteamGame: force-uninstalled appId ${this.appId} — kept in-memory library entry marked not-installed`,
      LogPrefix.Steam
    )
  }

  /**
   * Stop the game, by route:
   * - native depot download in flight (D-02, SNI-07): abort it;
   * - Steam-owned (delegated) install poll: stop GameLib's wait (261105-vfq);
   * - bridge launch (GameLib spawned the Wine command itself, quick
   *   261024-urq): `wineserver -k` the game's own per-game bottle, stop the
   *   helper, and end the monitor (terminal `done`, UI leaves Playing). A game
   *   in the legacy shared bridge bottle gets the helper/monitor teardown but
   *   no kill, since a bottle-wide kill would take out other games;
   * - bottled-Steam launch (261024-gvu): end the monitor only, nothing is
   *   killed (separate decision, left as is);
   * - Steam-launched (native Mac/Linux titles, steam://rungameid; quick
   *   261111-9b7): SIGTERM the PIDs whose executable is inside the install
   *   folder, bounded grace, SIGKILL survivors, then terminal `done`. On
   *   win32 (quick 261111-9p6) the PIDs come from a PowerShell CIM listing by
   *   executable path, the close request is `taskkill /PID` without force, and
   *   survivors are force-ended. Only "nothing found" stays a no-op.
   * Mirrors downloadqueue.ts's own stopCurrentDownload ->
   * aborts.call(appName) call site. Analog: gog/games.ts lines
   * 1291-1295.
   */
  async stop(_stopWine?: boolean): Promise<void> {
    const inFlight =
      this.deps.steamSession.gameSession.nativeInstallsInFlight.get(this.appId)
    if (inFlight) {
      logInfo(
        `SteamGame: aborting in-flight native depot download for appId ${this.appId}`,
        LogPrefix.Steam
      )
      // T-23-15: flip the tracked entry's abort state alongside the real
      // AbortController so a subsequent installDepotDownload() call (pause ->
      // resume) can tell this run is tearing down rather than still live.
      this.deps.steamSession.gameSession.nativeInstallsInFlight.markAborted(
        this.appId
      )
      this.deps.aborts.call(this.appId)
      return
    }

    // Delegated-install cancel route (IPC kill -> dispatch.kill -> stop();
    // quick 261105-vfq): stops GameLib's wait for a Steam-owned install.
    // A rejected cancel invoke falls through to the bridge route below, so a
    // running bridge game can still be stopped (80-REVIEW C-WR-01).
    let cancelledDelegated = false
    try {
      cancelledDelegated = await cancelDelegatedInstall(this.deps, this.appId)
    } catch (error) {
      logWarning(
        `SteamGame.stop: delegated-install cancel failed for appId ${this.appId}, continuing: ${String(error)}`,
        LogPrefix.Steam
      )
    }
    if (cancelledDelegated) return

    // quick 261117-p38: a Mac-native game launched without Steam is a GameLib
    // child (tracked at spawn), so Stop ends it directly.
    if (
      this.deps.runner.killTracked({
        runner: STEAM_DIRECT_TRACK_RUNNER,
        key: this.appId
      }) > 0
    ) {
      logInfo(
        `SteamGame.stop: stopping directly-launched appId ${this.appId}`,
        LogPrefix.Steam
      )
      return
    }

    // 90.2-16 (D-04): the bridge half (a bridge-launched game's bottle, helper and monitor, then a pending bottle or
    // bridge launch monitor) lives in bridge/bridgeStopProbe.ts.
    if (await stopBridgeSession(this)) return

    // quick 261111-9mj: cancel the launch watch first so exactly one `done`
    // reaches the frontend whatever the stop outcome.
    const watch = cancelSteamLaunchWatch(
      this.deps.libraryManagers.steam.launchWatches,
      this.appId
    )
    const outcome = await stopSteamLaunchedGame(
      steamLaunchedStopDeps(this.deps),
      this.appId
    )
    if (outcome.kind === 'stopped') {
      sendLaunchDone(this)
      return
    }
    if (watch.shown) {
      logInfo(
        `SteamGame.stop: ending Playing state for appId ${this.appId} (${outcome.kind})`,
        LogPrefix.Steam
      )
      sendLaunchDone(this)
    }

    logWarning(
      `SteamGame.stop: Steam owns process lifecycle for appId ${this.appId}; no-op (${outcome.kind}${outcome.kind === 'failed' ? `: ${outcome.error}` : ''})`,
      LogPrefix.Steam
    )
  }

  /**
   * Checks if the game is installed and its install_path exists on disk.
   * Uses existsSync from graceful-fs (same as nile/gog analogs).
   * Analog: nile/games.ts lines 570-580, gog/games.ts lines 1298-1313.
   */
  async isGameAvailable(): Promise<boolean> {
    return isSteamGameAvailable(this.deps, this.appId)
  }
}
