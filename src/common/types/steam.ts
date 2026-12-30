import type {
  ExtraInfo,
  GameInfoCore,
  InstalledInfo,
  WineInstallation
} from '../types'

export interface SteamCredentials {
  refreshToken: string // encrypted via safeStorage; decrypted before use
}

export interface SteamUserData {
  username: string // persona name from steam-user after loggedOn
  steamId?: string // SteamID64 — optional, used for display
}

// Phase 26 (26-01): SteamUser.redeemKey()'s discriminated result shape. Every
// EPurchaseResult value (8) classifies into exactly one of these 4 outcome
// buckets (SPEC REQ5). `store` is a hidden, store-aware-ready parameter
// (REQ-26-06/D-05) — defaulted to 'steam' by callers, only 'steam' is wired
// today, no visible store selector exists yet.
export type RedeemKeyOutcome =
  | 'success'
  | 'already-owned'
  | 'invalid'
  | 'rate-limited'
  | 'error'

// Quick 261203-nwy: the cause an 'error' answer names. Produced by
// src-tauri/crates/gamelib-steamsvc/src/redeem.rs (`refusal_message` for a
// refused session, `redeem-failed` for a redeem that failed without a
// verdict); the two must change in step.
export type RedeemErrorMessage =
  | 'not-connected'
  | 'sign-in-expired'
  | 'session-unavailable'
  | 'redeem-failed'

export interface RedeemKeyResult {
  store: 'steam'
  outcome: RedeemKeyOutcome
  packageList?: Record<string, string> // packageID -> display name, from redeemKey()
  message?: RedeemErrorMessage // present on 'error': the cause, which picks the copy
}

// Phase 17 (17-02): dedicated Steam CrossOver bottle settings, persisted in
// its own `steamBottleConfigStore` — NOT a phantom GameConfig entry (see
// RESEARCH.md "Alternatives Considered"). Shared by
// src/backend/storeManagers/steam/stores.ts and the StoreStructure
// map below.
// NOTE: must stay a `type` alias (not `interface`) — TypeScript only permits
// implicit index-signature assignability (required by StoreStructure's
// `Record<string, unknown>` bound) for type-literal aliases, not interfaces.
export type SteamBottleConfig = {
  bottleName: string
  wineVersion?: WineInstallation
  wineCrossoverBottle?: string
  // WR-02 (17-17): the former `loggedIn` field was removed — bottled-Steam auth
  // is opaque (D-04), so no backend point could ever truthfully write it; it
  // always reported false. Leaving a dead always-false signal only invited a
  // future consumer to trust it. steamBottleStatus answers the bottle's
  // readiness on disk and bottleName; the row stores no readiness flag (96.3
  // review IN-10).
}

// quick 261230-bsh: where a bottled-Steam setup of this run stands, from the silent installer to a client that is updated
// and signed in. `percent` is the current download's, absent while Steam unpacks. `skipped`: the watch ended without a
// sign-in (the window was closed), so the first Play asks for it.
export interface SteamBottleFirstRun {
  phase:
    | 'installing'
    | 'starting'
    | 'updating'
    | 'signIn'
    | 'closing'
    | 'done'
    | 'skipped'
  percent?: number
}

// quick 261223-ujg: the install an install-triggered `steamBottleSetupRequired` frame asks the
// renderer to replay once the bottle is ready (Windows-via-bottle override and opt-in DLC list).
export interface SteamBottleResumeInstall {
  forceWindowsViaBottle: boolean
  optInDlc: string[]
}

// D-17 (34.13-01): the return shape of the `isSteamBottleEligible` IPC
// channel, registered by 34.13-07 in BOTH `main.ts` and
// `steamAuthFlowRegistration.ts`. `wineVersion` / `bottleName` are shaped
// after `getSteamBottleSettings()`'s own fields and exist so ONE round-trip
// also closes D-15's exposure half — `SteamBottleSetup.tsx` (34.13-09) reads
// the persisted `wineVersion` from here instead of re-deriving it via
// `resolveSteamBottleEngine`. The `AsyncIPCFunctions` signature for the
// channel is 34.13-07's edit to `src/common/types/ipc.ts`, not this plan's.
export interface SteamBottleEligibilityVerdict {
  eligible: boolean
  /** D-03 (34.14): the backend's `steamMetadataStore` read of
   * `is_windows_native === true`, captured AFTER `checkBottleEligibility()`
   * has already awaited `ensurePlatformsCaptured()`. MEANINGLESS on its own:
   * this field must never be read without `platformsCaptured === true` also
   * holding — see D-03's single-seam obligation, discharged by read order
   * inside `resolveSteamSectionGating`. */
  hasWindowsDepot: boolean
  /** D-12 (34.15): the backend's `steamMetadataStore` read of
   * `is_mac_native === true`, captured on the SAME round trip and after the
   * SAME `ensurePlatformsCaptured()` await as `hasWindowsDepot` above.
   * MEANINGLESS on its own, exactly like `hasWindowsDepot`: it must never be
   * read without `platformsCaptured === true` also holding.
   *
   * It exists because `library.ts:785` collapses `is_mac_native ?? false` at
   * the `GameInfo`-build boundary, so the renderer's seed cannot distinguish
   * "no mac build" from "never captured". The Windows field is deliberately
   * NOT collapsed there; the mac one is. This verdict field is how the mac
   * question reaches the renderer un-collapsed. */
  hasMacDepot: boolean
  /** D-03 (34.14): whether the appdetails fetch actually landed. `false`
   * covers offline, an errored fetch, AND the `METADATA_FETCH_TIMEOUT_MS`
   * expiry — `ensurePlatformsCaptured()` returns unconditionally at its
   * deadline, so without this field a timed-out probe is indistinguishable
   * from a confirmed absent Windows depot, which is the exact defect Phase
   * 34.14 exists to end. */
  platformsCaptured: boolean
  wineVersion?: WineInstallation
  bottleName?: string
  /** D-51-09: the composed bridge-vs-bottle route verdict for this game,
   * carried on the SAME round trip as the rest of this interface so the
   * install dialog's wine section can render the route line ("Native Steam
   * bridge" / "Bottled Steam client") without a second IPC call. Produced by
   * 51-07's pure resolver (seed ∪ persisted verdict ∖ known-bad ∖
   * forced-bottle) and populated here by 51-09's backend read. Optional and
   * absent on every pre-Phase-51 caller — existing producers of
   * `SteamBottleEligibilityVerdict` compile unchanged. */
  bridgeRoute?: SteamBridgeRouteVerdict
}

/** D-51-08: why a title is known-bad, named by the pre-attempt dialog so the
 * user is told WHY a title routes to bottled Steam instead of being silently
 * steered there. The one reason is 'drm-wrapped': a detected CEG verdict or a
 * known fix's `drm: "ceg"`, resolved in `route.rs` and shown by the known-bad
 * notice. Quick 261205-ugd retired the bundled known-bad list and its other
 * reasons. */
export type SteamBridgeKnownBadReason = 'drm-wrapped'

/** D-51-05/07/08/09/10/11: every reason the composed bridge route resolver
 * (51-07) can land on 'bridge', 'bottle', or 'not-eligible'. Produced by
 * 51-07's pure resolver; consumed by 51-09's backend (persistence / IPC
 * surface), 51-13's IPC handlers, and 51-16's UI (route line, notice,
 * known-bad dialog). `'seed'` = present in the bundled seed list with no
 * scan yet; `'scan-clean'` = a persisted scan found full coverage;
 * `'pending-scan'` = never scanned (or a prior scan was invalidated by a
 * shim release, D-51-07's auto-clear); `'no-steam-api'` = the game ships no
 * `steam_api*.dll` at all; `'user-forced-bridge'` = D-51-11's "Try the
 * bridge anyway" override; `'scan-miss'` = a persisted scan found missing
 * symbols; `'known-bad'` = a drm-wrapped (CEG) title; `'win64-no-
 * shim'` = a `steam_api64.dll` import with no Win64 shim target (D-51-13
 * fail-closed default); `'user-forced-bottle'` = D-51-10's toggle;
 * `'failed-this-session'` = the existing session-scoped circuit breaker
 * (`bridgeFailedThisSession`, games.ts) fired. */
export type SteamBridgeRouteReason =
  | 'seed'
  | 'scan-clean'
  | 'pending-scan'
  | 'no-steam-api'
  | 'user-forced-bridge'
  | 'scan-miss'
  | 'known-bad'
  | 'win64-no-shim'
  | 'user-forced-bottle'
  | 'failed-this-session'

/** D-51-07/08/09/10/11: the composed bridge-vs-bottle route verdict — the
 * single value 51-07's pure resolver produces from seed ∪ persisted verdict
 * ∖ known-bad ∖ forced-bottle, and every later plan in this phase reads
 * instead of re-deriving the composition. Consumed by 51-09 (backend
 * persistence/read), 51-13 (IPC handlers), and 51-16 (install dialog route
 * line, game-page line, known-bad dialog, notice).
 *
 * `installedIn` is the ONE field the pure resolver (51-07) never fills — it
 * answers "where does an EXISTING install's bits already live", which only
 * 51-09's `getBridgeRouteVerdict` (a backend read, not a pure function) can
 * know. The pure resolver always returns `installedIn: null`; this is
 * declared here (not as a 51-09-only extension) so the single shared type
 * never has two incompatible shapes across the phase. */
export interface SteamBridgeRouteVerdict {
  route: 'bridge' | 'bottle' | 'not-eligible'
  reason: SteamBridgeRouteReason | null
  knownBadReason: SteamBridgeKnownBadReason | null
  /** D-51-07/09: the symbols a persisted scan found missing, surfaced
   * verbatim on the game page and the D-05 fallback dialog. Empty when the
   * route was not decided by a scan miss. */
  missingSymbols: string[]
  /** D-51-02: true when this game launches through a stubbed interface or
   * an identity fallback (D-51-04) — drives the one-time per-game notice. */
  noticeRequired: boolean
  /** D-51-02: the interface families served as stubs for this game (from
   * 51-02's `evaluateShimCoverage`), named in the one-time notice. */
  stubbedInterfaces: string[]
  /** D-51-04: true when the bridge helper fell back to AppID 480
   * identity-only for this game (real-AppID init failed). */
  identityFallback: boolean
  /** Steam's app info lists save folders Steam syncs itself (Auto-Cloud). The
   * bridge does not sync them, so the game page says so. `false` also means
   * "not read yet". */
  autoCloud: boolean
  /** D-51-10/11: the user's own override, persisted beside the scan verdict
   * (`bridge.userRoute` on `SteamMetadataCacheEntry`) — `null` means no
   * override has ever been set. */
  userRoute: 'bottle' | 'bridge' | null
  /** Where an EXISTING install's bits already live, or `null` when nothing
   * is installed yet. See this interface's own doc comment: the pure
   * resolver (51-07) always returns `null` here; only 51-09's backend read
   * fills it in. */
  installedIn: 'bridge' | 'bottle' | null
}

/** D-51-16 (folded todo): the three causes 51-16's "Waiting for Steam…"
 * state distinguishes when a bottled-Steam fallback launch has produced no
 * game process within the grace window — detected from the bottle's
 * `logs/bootstrap_log.txt` / `console_log.txt` per the todo's own
 * prescription. Produced by the bottle-launch waiting-state detector;
 * consumed by the `steamBottleLaunchWaiting` frontend message below. */
export type SteamBottleLaunchWaitingCause =
  | 'self-update'
  | 'login'
  | 'other-session'

// quick 261027-tot: first-run Steam setup payload downloads (the native Steam
// client installer, and SteamSetup.exe going into the CrossOver bottle) are
// not DM-queue work; they push this shape so the Downloads view can show them.
// Deliberately carries no url/dest -- progress only.
export type SteamSetupDownloadKind = 'steam-client' | 'steam-bottle'

export interface SteamSetupDownloadProgress {
  kind: SteamSetupDownloadKind
  state: 'running' | 'done' | 'error'
  bytes: number
  percent: number
}

/**
 * quick 261231-gjo: one update the Steam client runs by itself, as `client_updates.rs` sends it on
 * `steamClientUpdates`.
 */
export interface SteamClientUpdate {
  appName: string
  /** a whole number, 0 to 99 */
  percent: number
  /** the downloaded amount; left out while the total is unknown */
  bytes?: string
}

/** The whole state, never a change to it. */
export interface SteamClientUpdatesPayload {
  updates: SteamClientUpdate[]
  /** the apps that finished since the last snapshot */
  finished: string[]
}

/**
 * quick 261106-pvk: Steam never picked up a delegated request. The renderer
 * maps `kind` to catalogue strings and shows each notice once per `seq`.
 */
export interface SteamRequestNoticePayload {
  appId: string
  title: string
  kind: SteamRequestNoticeToastKind | SteamDirectExitDialogKind
  /** only for uninstall-steam-error */
  code?: number
  /** only for uninstall-bottle-left and uninstall-bottle-kept: the bridge bottle that stayed */
  bottle?: string
  /** only for adopt-restart-* kinds: the backend's direct-launch verdict applies (Phase 81 D-05) */
  launchWithoutSteam?: boolean
  /**
   * Frontend-only (90.5-18, D-12 case (a)): for `direct-launch-exit-steam-took-over` the handler
   * sets it from the confirmed write turning Launch without Steam off for the game. Any value the
   * push carries is replaced.
   */
  turnedOff?: boolean
  seq: number
}

/** A request notice the toast slot shows (every kind except the early-exit dialog's). */
export interface SteamRequestToastNoticePayload extends Omit<
  SteamRequestNoticePayload,
  'kind'
> {
  kind: SteamRequestNoticeToastKind
}

/**
 * 90.5 D-12 case (b): the early-exit dialog's kinds, pushed on `steamRequestNotice` but never
 * shown as a toast (D-08). offer-play opens the Play with Steam dialog (the game quit and nothing
 * came back), retract closes it for that game when the game was taken over. Steam taking the
 * launch over is a toast notice (case (a)), not a dialog kind.
 */
export type SteamDirectExitDialogKind =
  | 'direct-launch-exit-offer-play'
  | 'direct-launch-exit-retract'

type SteamRequestNoticeToastKind =
  | 'install-not-started'
  | 'uninstall-not-started'
  | 'uninstall-refused-running'
  | 'uninstall-steam-error'
  | 'uninstall-check-failed'
  | 'verify-helper-failed'
  | 'uninstall-refused-unverified'
  | 'uninstall-refused-installing'
  /** quick 261231-cdj: the bridge bottle holds something the uninstall box did not show; nothing was removed */
  | 'uninstall-refused-bottle-contents'
  /** quick 261231-cdj: the game in a bridge bottle has an unfinished download or update; nothing was removed */
  | 'uninstall-refused-unfinished'
  | 'uninstall-failed'
  /** quick 261230-l5r: "Remove all Steam installs" deleted the bridge files and could not delete the bottle */
  | 'uninstall-bottle-left'
  /** quick 261231-cdj: the bridge files went and the bottle was kept, because it holds more than was shown */
  | 'uninstall-bottle-kept'
  | 'adopt-restart-game-running'
  | 'adopt-restart-busy'
  | 'adopt-restart-quit-timeout'
  /** quick 261120-8hb: a launch without Steam did not start, or its process ended within the early-exit window */
  | 'direct-launch-failed'
  | 'direct-launch-needs-steam'
  /**
   * 90.5-17/90.5-18, D-12 case (a): Steam started the game after a launch without Steam ended
   * early while the setting was on. The renderer turns the setting off for that game and shows a
   * notice with Undo; no dialog opens.
   */
  | 'direct-launch-exit-steam-took-over'
  /** quick 261220-kck: a Stop GameLib was not allowed to make; the game is still running */
  | 'stop-not-permitted'
  /**
   * quick 261227-hqg: a launch through Steam whose start window ended with no game. The first says
   * Steam is updating it, the second that the Steam client is signed in to another account than
   * GameLib, the third only that it did not seem to start.
   */
  | 'launch-steam-updating'
  | 'launch-steam-other-account'
  | 'launch-not-started'
  /**
   * debug bridged-launch-steam-signed-out: a bridged Play is holding (up to a minute) for Mac
   * Steam to start / finish signing in. These two are PERSISTENT (no auto-hide); the renderer
   * keeps one until `bridge-wait-end` for the same appId, a dismiss, or a replacement.
   */
  | 'bridge-wait-steam-not-running'
  | 'bridge-wait-steam-not-signed-in'
  /** the hold ended (launched, or the Steam dialog took over): retracts the wait notice for `appId`; shows nothing itself */
  | 'bridge-wait-end'

/**
 * Phase 81 D-01..D-03: what the game page may read about a Steam game's pending adoption. The
 * frontend never derives adoption; it renders this answer. `steamSignedIn` is null until the Rust
 * watch feeds it (81-09); false means Steam is running but signed out (D-03). `steamRunning` is the
 * last reading of whether the Steam client runs, null when unknown (G-90.4-2: false shows the
 * stopped-Steam note, and outranks a signed-out reading).
 */
export interface SteamAdoptionStatus {
  pending: boolean
  steamSignedIn: boolean | null
  steamRunning: boolean | null
}

/** Phase 81 D-07: one page-status push; `seq` rises strictly per boot, the renderer keeps the newest. */
export type SteamAdoptionStatusPayload = SteamAdoptionStatus & {
  appName: string
  seq: number
}

/** Phase 81 D-02: how a "Restart Steam now" ended; the three refusals mirror the Play gate's. */
export type SteamAdoptionRestartOutcome =
  | 'relaunched'
  | 'game-running'
  | 'steam-busy'
  | 'quit-timeout'
  | 'no-record'
  | 'in-progress'
  | 'error'

/** Phase 74 plan 11: what the renderer may read about a Steam game's update (D-15: unknown is never stale). */
export interface SteamUpdateInfo {
  kind: 'bridge' | 'registered'
  state: 'stale' | 'current' | 'unknown'
  installedBuild: string
  targetBuild?: string
  branch: string
  reason?: string
  estimate?: {
    downloadBytes: number
    peakBytes: number
    oldManifestAvailable: boolean
    isEstimate: true
    freeBytes?: number
  }
  sizeError?: string
}

/** Quick 261122-rgi: one opt-in DLC (`config.optionaldlc`) a Steam game offers. */
export interface SteamOptInDlcEntry {
  appId: string
  name: string
  /** Sum of the DLC's depot manifest sizes on the branch for the target OS. */
  bytes: number
  /** True/false from the licence list; null when no signed-in session is open (unknown). */
  owned: boolean | null
  /** Any of the DLC's depots is installed. */
  installed: boolean
}

/** Quick 261122-rgi: the opt-in DLC of one Steam game and who manages the installed copy. */
export interface SteamOptInDlcInfo {
  manage: 'gamelib' | 'steam' | 'not-installed'
  entries: SteamOptInDlcEntry[]
}

interface SteamExtraInfo extends ExtraInfo {
  /** total playtime in minutes from getUserOwnedApps() */
  steamPlaytimeMinutes?: number
  /** Unix-seconds timestamp of the last play session from getUserOwnedApps(); undefined/0 when never played */
  steamLastPlayed?: number
}

/**
 * quick 261231-cdj: what a game's bridge bottle holds beyond the game GameLib installed, as the Rust scan answers
 * it. `found` are paths relative to the bottle, as `drive_c/Games/Foo`; `complete: false` means that not
 * everything could be checked. The renderer shows it and sends back the one it showed.
 */
export interface BridgeBottleContents {
  found: string[]
  complete: boolean
}

/**
 * One Steam install of a title, as `getSteamInstallCopies` lists it and `steamRemoveAllCopies` takes it back.
 */
export interface SteamInstallCopy {
  source: 'native' | 'bottle' | 'bridge'
  /** The folder on disk. */
  installPath: string
  /** The bottle that is deleted with this install, or `null` when no bottle goes. */
  bottle: string | null
  /** What that bottle holds beyond the game; set exactly when `bottle` is. */
  bottleContents: BridgeBottleContents | null
  /** Another game uses the folder: only Steam's record of this game is removed. */
  folderShared: boolean
  /** Steam removes this install, after its own confirmation (`native` only). */
  steamAsks: boolean
}

/** @public Declared here and pinned to this file by common/__tests__/typesHomes.test.ts. */
export interface SteamInstalledInfo extends InstalledInfo {
  // steam-startup-resume-crash (2026-07-18) / D-04 softened: set true when
  // SteamLibraryManager.init() detects a leftover interrupted (StateFlags
  // 1026) download on startup. Surfaces the game as resumable without
  // auto-driving any heavy depot work unattended — the user's own Install
  // click (SteamGame.install()) clears this and performs the resume.
  // 260821-rb5: as of this task, this flag has a THIRD writer — the
  // install-start breadcrumb below — in addition to the startup ACF scan
  // and markSteamInstallIncomplete.
  steamResumePending?: boolean
  // 260821-rb5: crash-surviving resume breadcrumb. Written at native depot
  // install START (games.ts's runNativeDepotDownload, before the
  // downloadSteamDepots await) and persisted immediately to
  // steamLibraryStore so a kill -9 microseconds later still finds them on
  // disk. Closes case C of the aborted-depot-residue todo
  // (.planning/todos/pending/2026-08-16-aborted-depot-residue-has-no-acf.md):
  // no JS runs at teardown, so no appmanifest_*.acf is ever written and
  // scanDownloadingAppIds can never see the residue.
  //
  // The PRESENCE of steamResumeInstalldir is the breadcrumb discriminator.
  // steamResumePending alone is ambiguous — it is also set by the
  // ACF-derived startup scan and by markSteamInstallIncomplete. Only a
  // breadcrumb-carrying entry participates in init()'s startup self-heal
  // check.
  //
  // These hold the values ACTUALLY used by the run (including
  // opts.targetSteamappsDirOverride, i.e. a bottle steamapps root), never a
  // re-derived guess.
  //
  // They are cleared on the successful (status: 'done') route and by
  // init()'s self-heal; they deliberately SURVIVE an errored or cancelled
  // run, because those leave residue too.
  steamResumeTargetSteamappsDir?: string
  steamResumeInstalldir?: string
  // Captured at native job start (todo 2026-11-09): true means the title's
  // appmanifest had StateFlags & 4 when this job began, so cancel-delete must
  // never treat its tree as a partial, whatever finalize wrote afterwards.
  steamResumeInstalledAtStart?: boolean
}

/** Phase 70 (D-01, D-13): a Steam library entry. */
export interface SteamGameInfo extends GameInfoCore {
  runner: 'steam'
  extra?: SteamExtraInfo
  install: Partial<SteamInstalledInfo>
  installable?: boolean
  /** Delisted = confirmed unavailable on Steam (appdetails success:false).
   * When true the game is hidden from Console and not activatable. */
  is_delisted?: boolean
  /** Phase 17 D-08 reconciliation — mirrors steamMetadataStore.platformsCaptured
   * so the frontend bottle indicator matches the backend D-11 routing gate. */
  steamPlatformsCaptured?: boolean
}

/** quick 261117-q1t: what the "Launch without Steam" toggle warns about. */
type SteamDirectLaunchWarning = 'none' | 'steam-api' | 'unknown'

/**
 * quick 261117-q1t: why the "Launch without Steam" toggle is unavailable. 'error' is
 * only produced by the shell handler (`gamelib_app::steam_actions`) on bad input or a failed verdict.
 */
type SteamDirectLaunchUnavailableReason =
  | 'host-unsupported'
  /** The Mac binary has no slice this Mac can execute (i386/PPC only). */
  | 'mac-arch-unsupported'
  | 'not-installed'
  | 'route-unsupported'
  | 'steam-drm'
  | 'error'

/** quick 261117-q1t: the renderer-facing "Launch without Steam" verdict. */
export type SteamDirectLaunchView =
  | {
      applies: true
      kind: 'mac-native' | 'bridge' | 'windows' | 'linux-native' | 'proton'
      warning: SteamDirectLaunchWarning
    }
  | { applies: false; reason: SteamDirectLaunchUnavailableReason }
