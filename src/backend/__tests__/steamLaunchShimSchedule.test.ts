/**
 * The Phase 90.2 launch schedule (90.2-16, SC3): 90.2 deletes the TS launch files by name (D-08) — `gameLaunch.ts`,
 * `gameLaunchOverlay.ts`, `launchUpdateGate.ts` and `directLaunch/` — and the router replaces `gameLaunch.ts`. The bridge
 * and bottle code inside them does not port in 90.2: it moves, unchanged (H6, the 62-06 precedent), into bridge files the
 * bridge phases delete (96 launch and bottle lifecycle, 97 DRM mode, overlay and known fixes). This test schedules those
 * relocations, and (from 90.2-19, -21, -23 and -24) the router and the launch shims, so a moved piece cannot sit in a
 * bridge file unscheduled and cannot outlive its row. 90.2-24 adds the D-04 source gate on the router itself: what it
 * may import, the constructs it may not hold, at most one Rust call per member, and a scheduled row for each bridge or
 * bottle branch it calls.
 *
 * It is `steamServicesShimSchedule.test.ts`'s relocated-row shape (90-19): each row names the export, the file it lives
 * in now, the file it moved out of (`from`), why it survives, the non-test files that name it (`usedBy`, exactly), and
 * the phase that deletes it. `deletedBy` is an integer in 90..99, an inserted decimal phase the roadmap declares
 * (`### Phase N.M:` with N in 90..99), or an integer phase above 99 the roadmap declares (`### Phase N:`), as in that
 * schedule (widened by 90.2-14, ruling 7).
 *
 * The schedule must not be empty (a schedule with no rows checks nothing), and the planted fixtures below keep each
 * detector proven rather than vacuous (82 D-05).
 *
 * 96-26 (2026-12-10): rows still scheduled for 96 moved to 96.4, the 96 family's final-deletion sub-phase
 * (D-05), as an upper bound; 96.1 to 96.3 pull a row forward when they delete it (the ROADMAP split rule).
 *
 * 96.4-04 (2026-12-12): the remaining 96.4 rows re-dated by last caller (D-964-01): install and maintenance drivers 98,
 * launch-head rows 97; no row is dated 96.4.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { RUST_STEAMLAUNCH_CHANNELS } from 'common/types/sidecarTransport'
import {
  findExportedValues,
  findImporters,
  findRustCalls,
  REPO_ROOT,
  walkStripped
} from 'backend/testUtils/infoPortGate'
import type { StrippedFile } from 'backend/testUtils/infoPortGate'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join, posix } from 'path'
import * as ts from 'typescript'

/** Non-test .ts/.tsx files under src and meta, measured 1,300+ at 90.2-16; the floor sits well under that. Never lower it. */
const SOURCE_FILES_FLOOR = 400
const STEAM_DIR = 'src/backend/storeManagers/steam'
const BRIDGE_DIR = `${STEAM_DIR}/bridge`
const SESSION_DIR = `${STEAM_DIR}/session`
const LAUNCH_SHIMS = `${SESSION_DIR}/launchShims.ts`
const LAUNCH_REPLIES = `${SESSION_DIR}/launchReplies.ts`

interface ScheduleRow {
  /**
   * `relocated`: a value (function or const) moved unchanged out of a file 90.2 deletes. `type`: an exported interface or
   * type alias (90.2-21's `SteamGameHandle`), checked against the file's type exports rather than its values.
   * `rust-shim` (90.2-23, D-23): one steamlaunch shim, exactly one `requestRustInvoke` on its row `channel` and one
   * strict parse, returned. `reply`: the strict parser a shim answers through. `router` (90.2-24): the Steam `Game`
   * class itself, new code held to D-04 by the source gate below. `residue` (96.2-14, D-06): new code that serves an arm
   * whose session-time logic stays TypeScript until its phase ports it, so it moved out of nothing and has no channel.
   */
  shape: 'relocated' | 'type' | 'rust-shim' | 'reply' | 'router' | 'residue'
  /** The exported name. */
  name: string
  /** Repo-relative file holding it now. */
  file: string
  /**
   * A relocated or type row: the repo-relative file 90.2 deletes that it moved out of (a `type` row: the file whose
   * class it narrows). A shim, reply or router row is new code and has none.
   */
  from?: string
  /** A rust-shim row: the `RUST_STEAMLAUNCH_*` constant its one call sends. */
  channel?: string
  /** Why it survives 90.2. */
  why: string
  /** The repo-relative non-test files (other than `file`) that name it, exactly. */
  usedBy: readonly string[]
  /**
   * A row no file calls yet: the plan that wires its first caller. `usedBy` stays empty and no other file may name it
   * until that plan lands and replaces this with `usedBy`.
   */
  wiredIn?: string
  /**
   * An export that only its own file calls and that is exported for its test (95.2-15): `usedBy` stays empty and no other
   * file may name it, like a `wiredIn` row, but no plan is waiting to wire it.
   */
  testSeam?: true
  /** The phase that deletes this row. */
  deletedBy: number
}

/** The non-test files naming each moved notice export, at 90.2-16. */
const NOTICE_USERS = {
  // 96.2-16: the head shows it after the op answers, from the op's helper word (the TS ran it just before the spawn).
  maybeNotifyBridgeLimited: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
  maybeNotifyDrmModeFailed: [
    `${BRIDGE_DIR}/bridgeSessionReactions.ts`,
    `${BRIDGE_DIR}/drm/drmModeLaunch.ts`,
    `${STEAM_DIR}/gameBridgeLaunch.ts`,
    `${STEAM_DIR}/gameBridgeWineLaunch.ts`
  ],
  sendLaunchDone: [
    `${BRIDGE_DIR}/bridgeLaunchRoute.ts`,
    `${STEAM_DIR}/gameBridgeLaunch.ts`
  ],
  // 96.3-04: Play runs the CrossOver-required route in Rust, so the handed-route branch no longer calls it; only the DRM
  // launch gate does.
  notifyCrossoverRequired: [`${STEAM_DIR}/gameBridgeLaunch.ts`],
  selectLaunchEngine: [`${STEAM_DIR}/gameBridgeLaunch.ts`]
  // 96.2-20: the fired-deadline stop (`onBridgeLaunchDeadline`) is deleted: the launch deadline and its effects are the Rust
  // session's (96.2-05).
} satisfies Record<string, readonly string[]>
/**
 * The phase that deletes each H6 notice row, one explicit entry per notice (no default; 96.4-04 made the Record complete
 * so a new notice cannot inherit a date). All five are 97: every caller is in the launch head (`gameBridgeWineLaunch.ts`,
 * `gameBridgeLaunch.ts`, `bridgeLaunchRoute.ts`, `bridgeSessionReactions.ts`, `drm/drmModeLaunch.ts`). `maybeNotifyBridgeLimited`
 * is shown by the head after the op answers, and `selectLaunchEngine` stays in the TypeScript head on purpose (96.2
 * plan-time decision Q3: engine selection is 97's, not an oversight of the cutover).
 */
const NOTICE_DELETED_BY: Record<keyof typeof NOTICE_USERS, number> = {
  maybeNotifyBridgeLimited: 97,
  maybeNotifyDrmModeFailed: 97,
  sendLaunchDone: 97,
  notifyCrossoverRequired: 97,
  selectLaunchEngine: 97
}
/** The non-test files naming each moved DRM mode export, at 90.2-16. */
const DRM_USERS = {
  readLaunchExeCegMarkers: [`${STEAM_DIR}/gameBridgeLaunch.ts`],
  launchDrmModeGame: [`${STEAM_DIR}/gameBridgeLaunch.ts`]
} satisfies Record<string, readonly string[]>
/** The non-test files naming each moved overlay export, at 90.2-16. */
const OVERLAY_USERS = {
  resolveLaunchOverlay: [`${BRIDGE_DIR}/drm/drmModeLaunch.ts`],
  notifyOverlaySetupFailed: [
    `${BRIDGE_DIR}/drm/drmModeLaunch.ts`,
    `${STEAM_DIR}/gameBridgeWineLaunch.ts`
  ],
  // 97.2-10: the overlay recorder rig (`overlayRig.ts`) names `overlayInputArg` and `prepareTcpOverlay` to record them; it
  // goes with the TypeScript in 97.3.
  overlayInputArg: [
    `${BRIDGE_DIR}/drm/drmModeLaunch.ts`,
    'src/backend/testUtils/steamBridgeOracle/overlayRig.ts'
  ],
  overlayProbeArg: [`${BRIDGE_DIR}/drm/drmModeLaunch.ts`],
  prepareTcpOverlay: [
    `${STEAM_DIR}/gameBridgeLaunch.ts`,
    'src/backend/testUtils/steamBridgeOracle/overlayRig.ts'
  ]
} satisfies Record<string, readonly string[]>

/**
 * The non-test files naming `SteamGameHandle` (90.2-21): the bridge and bottle modules that take it, and `games.ts`,
 * whose class implements it until the router class (90.2-24) does.
 */
const MEMBER_READS = `${STEAM_DIR}/router/memberReads.ts`
/** The Steam `Game` (90.2-24, D-04): `LibraryManager.getGame` answers it. */
const ROUTER = `${STEAM_DIR}/router/steamRouter.ts`

/** The files that name each member read (90.2-23). */
const MEMBER_READ_USERS = {
  // 90.2-25: games.ts, gameLaunch.ts, gameEligibility.ts, the route shells and directLaunch/ are deleted; the router is
  // the last reader of the eligibility rule (its two halves are private to memberReads.ts now, nothing else names them).
  isBottleEligibleFromMirror: [ROUTER],
  isNativeFromMirror: [ROUTER],
  // library/index.ts: LibraryManager.getGameInfo, the same mirror read (90.2-24, no SteamGame built for it).
  findSteamGameInfo: [`${STEAM_DIR}/library/index.ts`, ROUTER],
  steamExtraInfo: [ROUTER],
  isSteamGameAvailable: [ROUTER]
} satisfies Record<string, readonly string[]>

const HANDLE_USERS = [
  `${STEAM_DIR}/bottleInstallRoute.ts`,
  // 90.2-23: getSettings' bottle arm (96). (The update's bridge arm, bridgeUpdateRoute.ts, was deleted in 95.3-17: the
  // router calls driveBridgeUpdate, which takes the handle through bridgeMaintenanceDriver.ts below.)
  `${BRIDGE_DIR}/bottleGameSettings.ts`,
  `${BRIDGE_DIR}/bridgeLaunchNotices.ts`,
  `${BRIDGE_DIR}/bridgeLaunchRoute.ts`,
  `${BRIDGE_DIR}/bridgeLaunchUpdateGate.ts`,
  // 96.2-14: the session reactions carry the launch's handle to the direct-launch and DRM notices (type only).
  `${BRIDGE_DIR}/bridgeSessionReactions.ts`,
  `${BRIDGE_DIR}/bridgeStopProbe.ts`,
  `${BRIDGE_DIR}/directLaunchBridge.ts`,
  `${BRIDGE_DIR}/drm/drmModeLaunch.ts`,
  `${BRIDGE_DIR}/overlay/launchOverlay.ts`,
  `${STEAM_DIR}/bridgeInstallDriver.ts`,
  `${STEAM_DIR}/bridgeInstallState.ts`,
  // 95.3-14: the maintenance drivers take the handle (type only).
  `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
  // 95.2-12: ensureBuiltInEngineForInstall moved here from gameInstallBridge.ts (now bridgeInstallDriver.ts, 95.2-14); it takes the handle (type only).
  `${STEAM_DIR}/engine/pinnedEngine.ts`,
  // A callee the bridge passes the handle to, widened (types only): the direct-launch notice pair (90.2-25 moved it out
  // of directLaunch/).
  `${BRIDGE_DIR}/bridgeDirectLaunchOutcome.ts`,
  `${STEAM_DIR}/gameBridgeLaunch.ts`,
  `${STEAM_DIR}/gameBridgeLaunchGate.ts`,
  `${STEAM_DIR}/gameBridgeWineLaunch.ts`,
  `${STEAM_DIR}/gameEngineDialogs.ts`,
  `${STEAM_DIR}/gameMaintenance.ts`,
  `${STEAM_DIR}/installFlight.ts`,
  `${STEAM_DIR}/moveNative.ts`,
  `${STEAM_DIR}/noticeSeq.ts`,
  // 97-01 (named by 97-11): the head recorder rig builds the handle `launchBridgeGame` takes (type only). It records the head
  // the 97.3 cutover deletes, so it goes with it.
  'src/backend/testUtils/steamBridgeOracle/headRig.ts',
  // 97.2-10: the overlay recorder rig builds the handle `prepareTcpOverlay` takes (type only); it goes with 97.3's deletion.
  'src/backend/testUtils/steamBridgeOracle/overlayRig.ts',
  // 90.2-24: the router class implements it.
  ROUTER
] as const

/**
 * The top-level bridge and bottle modules that take a `SteamGameHandle` (90.2-21, D-04). With every non-test file under
 * `bridge/`, none may import `games.ts` (a type import counts), so deleting it (90.2-25) changes no bridge file.
 */
const BRIDGE_AND_BOTTLE_MODULES = [
  `${STEAM_DIR}/bottleInstallRoute.ts`,
  `${STEAM_DIR}/bridgeInstallDriver.ts`,
  `${STEAM_DIR}/bridgeInstallState.ts`,
  `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
  `${STEAM_DIR}/gameBridgeLaunch.ts`,
  `${STEAM_DIR}/gameBridgeLaunchGate.ts`,
  `${STEAM_DIR}/gameBridgeWineLaunch.ts`,
  `${STEAM_DIR}/gameEngineDialogs.ts`,
  `${STEAM_DIR}/gameMaintenance.ts`,
  `${STEAM_DIR}/installFlight.ts`,
  `${STEAM_DIR}/moveNative.ts`,
  `${STEAM_DIR}/noticeSeq.ts`
] as const

/** Non-test files under `bridge/`, measured 67 at 90.2-21; the floor sits under that. Never lower it. */
const BRIDGE_FILES_FLOOR = 50

/**
 * The steamlaunch shims (90.2-23, D-23): one per op, each a row with its channel and why. A shim no file calls yet
 * carries the plan that wires its first caller; the rest name their callers (90.2-24: the router, and the bridge
 * branch's fallback through Play inside the adopted flight).
 */
const SHIM_ROWS: readonly ScheduleRow[] = (
  [
    {
      name: 'steamlaunchPlay',
      channel: 'RUST_STEAMLAUNCH_PLAY',
      why: "one press of Play (dispatchSteamLaunch): the launch's boolean, or the flight handed to the TS bridge branch",
      // bridgeLaunchRoute.ts names its answer type; directLaunchBridge.ts falls back to the Steam launch inside the
      // adopted flight (its flightId) when the without-Steam arm does not apply or meets late Steam DRM.
      usedBy: [
        `${BRIDGE_DIR}/bridgeLaunchRoute.ts`,
        `${BRIDGE_DIR}/directLaunchBridge.ts`,
        ROUTER
      ]
    },
    {
      name: 'steamlaunchLaunchWithoutSteamOnce',
      channel: 'RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE',
      why: 'the refused-restart notice\'s one-shot "Launch without Steam" (dispatchSteamLaunchWithoutSteamOnce)',
      usedBy: [ROUTER]
    },
    {
      name: 'steamlaunchStop',
      channel: 'RUST_STEAMLAUNCH_STOP',
      why: "the non-bridge halves of SteamGame.stop(), before and after the bridge's own stop",
      usedBy: [ROUTER]
    },
    {
      name: 'steamlaunchInstall',
      channel: 'RUST_STEAMLAUNCH_INSTALL',
      why: "SteamGame.install()'s route: the install's result, or the bridge or bottle route the TS half runs",
      usedBy: [ROUTER]
    },
    {
      name: 'steamlaunchUninstall',
      channel: 'RUST_STEAMLAUNCH_UNINSTALL',
      why: "SteamGame.uninstall()'s route over the TS-only removal facts: the result, or the bridge or bottle removal",
      usedBy: [ROUTER]
    },
    {
      name: 'steamlaunchUpdate',
      channel: 'RUST_STEAMLAUNCH_UPDATE',
      why: "SteamGame.update()'s route: the update's result, or the bridge update the TS runs",
      usedBy: [ROUTER]
    },
    {
      name: 'steamlaunchRoute',
      channel: 'RUST_STEAMLAUNCH_ROUTE',
      why: 'the route reads the router branches on (launch, install, uninstall, the bridge-install reads, bridge-route, bottle-eligible, is-native)',
      // The router branches on the answers instead. 90.2-25 was to wire installFormIpc's reads as its first caller, but
      // 90.2-22 had already made those reads native (`isSteamBottleEligible`, `getSteamBridgeRoute`) and 90.2-25 deleted
      // installFormIpc.ts, so no TS read is left to route through it. Rescheduled: the bridge install port (95), whose
      // bridge-install reads come from Rust in place of the TS prescreen (90.2-25 SUMMARY).
      // 97.3-02 (D-14): prepareBridgeLaunch reads the launch route before steamlaunch_play.
      usedBy: [`${BRIDGE_DIR}/bridgeLaunchUpdateGate.ts`]
    },
    {
      name: 'steamlaunchDirectLaunchVerdict',
      channel: 'RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT',
      why: 'whether a Mac-native copy can launch without Steam, or the bridge input for the TS bridge arm',
      usedBy: [ROUTER]
    },
    {
      name: 'steamlaunchEnrich',
      channel: 'RUST_STEAMLAUNCH_ENRICH',
      why: "fetchMetadataIfNeeded in Rust, fired from the library mirror read's need test",
      usedBy: [`${STEAM_DIR}/router/memberReads.ts`]
    }
  ] as const
).map(
  (r): ScheduleRow => ({
    shape: 'rust-shim',
    file: LAUNCH_SHIMS,
    deletedBy: 98,
    ...r
  })
)

/** The strict parsers (90.2-23, T-90.2-52): each is named by the shims that answer through it. */
const REPLY_ROWS: readonly ScheduleRow[] = (
  [
    [
      'parsePlayAnswer',
      "steamlaunch_play's and steamlaunch_launch_without_steam_once's answer, strictly"
    ],
    ['parseStopAnswer', "steamlaunch_stop's phase answer, strictly"],
    ['parseInstallAnswer', "steamlaunch_install's answer, strictly"],
    ['parseUninstallAnswer', "steamlaunch_uninstall's answer, strictly"],
    ['parseUpdateAnswer', "steamlaunch_update's answer, strictly"],
    ['parseRouteAnswer', "each steamlaunch_route read's answer, strictly"],
    [
      'parseDirectLaunchVerdictAnswer',
      "steamlaunch_direct_launch_verdict's answer, strictly"
    ],
    ['parseEnrichAnswer', "steamlaunch_enrich's answer, strictly"]
  ] as const
).map(
  ([name, why]): ScheduleRow => ({
    shape: 'reply',
    name,
    file: LAUNCH_REPLIES,
    why,
    usedBy: [LAUNCH_SHIMS],
    deletedBy: 98
  })
)

const SCHEDULE: readonly ScheduleRow[] = [
  // Ruling 8 (90.2-14): the TS dialog over steaminstallUpdatePromptPlan/Answer. Only the bridge launch branch calls it;
  // the native route never prompts (golden launch--native-update-pending-no-prompt), so it goes with that branch (96).
  {
    shape: 'residue',
    name: 'prepareBridgeLaunch',
    file: `${BRIDGE_DIR}/bridgeLaunchUpdateGate.ts`,
    why: "the router's one pre-step before steamlaunch_play (97.3-02, D-14): the route read, the per-game Launch without Steam skip, the per-boot in-flight join, then the bridge pre-launch update gate (the notice, the three-button dialog and the queue add, relocated from launchUpdateGate.ts by 90.2-16 and now private to this file)",
    usedBy: [ROUTER],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 97. 97-11 (D-14, 2026-12-13): 97 -> 93. The update gate stays a TS pre-step in the 98
    // router, run when the launch route answers a bridge route and before steamlaunch_play; it needs the TS download queue
    // (93) and Rust never calls TS (95 D-03). 97.3-02 moved it ahead of Play as this one scheduled function.
    deletedBy: 93
  },
  // H6 (90.2-16): the bridge launch notices and the TCP engine choice, moved unchanged out of gameLaunch.ts. Their callers
  // are the bridge launch and its wine launch (96) and games.ts (sendLaunchDone, until the router's stop replaces it).
  ...(
    [
      [
        'maybeNotifyBridgeLimited',
        'the one-time limited-features notice and the every-launch [bridge-notice] line'
      ],
      [
        'maybeNotifyDrmModeFailed',
        'the DRM mode step-failure notice and dialog, once per (appId, step) per session'
      ],
      [
        'sendLaunchDone',
        "the terminal 'done' status for a bridge launch that will not start, and for stop()"
      ],
      [
        'notifyCrossoverRequired',
        'the CrossOver-required dialog for a DRM mode or bottled-Steam launch'
      ],
      [
        'selectLaunchEngine',
        'the per-launch engine pre-flight, decision, bottle prepare and record for a TCP bridge launch'
      ]
    ] as const
  ).map(
    ([name, why]): ScheduleRow => ({
      shape: 'relocated',
      name,
      file: `${BRIDGE_DIR}/bridgeLaunchNotices.ts`,
      from: `${STEAM_DIR}/gameLaunch.ts`,
      why,
      usedBy: NOTICE_USERS[name],
      deletedBy: NOTICE_DELETED_BY[name]
    })
  ),
  // H6 (90.2-16): the steamclient-layer DRM mode launch, moved unchanged out of gameLaunch.ts (97). (The DRM wrapper scan
  // and the mode verdict of `prefetchBridgeDrmDownloads` moved to Rust and the function was deleted in 95.3-19.)
  ...(
    [
      [
        'readLaunchExeCegMarkers',
        "the launch exe's CEG markers through the ranged PE scan, read before drmLaunchSetup"
      ],
      [
        'launchDrmModeGame',
        'the steamclient-layer DRM mode launch (anchor, trace, overlay tokens, wine launch)'
      ]
    ] as const
  ).map(
    ([name, why]): ScheduleRow => ({
      shape: 'relocated',
      name,
      file: `${BRIDGE_DIR}/drm/drmModeLaunch.ts`,
      from: `${STEAM_DIR}/gameLaunch.ts`,
      why,
      usedBy: DRM_USERS[name],
      deletedBy: 97
    })
  ),
  // 97.1-12 (D-03, D-15): the DRM prefetch's TS half and its row are gone. The importer pass (raw, comments intact) found
  // only the two 98 drivers, which now call the `steambridge_drm_prefetch` op through `steambridgeDrmPrefetch`
  // (`steamServicesShimSchedule.test.ts`).
  // H6 (90.2-16): gameLaunchOverlay.ts, moved whole to bridge/overlay/launchOverlay.ts; the bridge overlay ports in 97.
  ...(
    [
      [
        'resolveLaunchOverlay',
        'whether the overlay is on for this bridge launch, and why'
      ],
      [
        'notifyOverlaySetupFailed',
        'the overlay setup-failure notice; the launch goes on without the overlay'
      ],
      [
        'overlayInputArg',
        'the overlay input-fix argument for a bridge launch route'
      ],
      [
        'overlayProbeArg',
        'the overlay input probe argument from the environment'
      ],
      [
        'prepareTcpOverlay',
        'the TCP bridge overlay runner clone and env for a bridge launch'
      ]
    ] as const
  ).map(
    ([name, why]): ScheduleRow => ({
      shape: 'relocated',
      name,
      file: `${BRIDGE_DIR}/overlay/launchOverlay.ts`,
      from: `${STEAM_DIR}/gameLaunchOverlay.ts`,
      why,
      usedBy: OVERLAY_USERS[name],
      deletedBy: 97
    })
  ),
  // D-04 (90.2-16): the bridge half of SteamGame.stop(); the router's stop calls it between Rust's before-bridge and
  // after-bridge halves (90.2-24). 96.2-18 made it a one-call adapter over the Rust session's Stop (D-03) with the bottled
  // monitor fallback (96.3's). Its last caller is the router, which phase 98 (`### Phase 98: Shell cutover`) cuts over, so
  // the row is re-dated from 96.4 to 98.
  {
    shape: 'relocated',
    name: 'stopBridgeSession',
    file: `${BRIDGE_DIR}/bridgeStopProbe.ts`,
    from: `${STEAM_DIR}/games.ts`,
    why: "the user's Stop of a bridged game as one steambridge_session_stop (the own-bottle stop, the helper, the flag and the monitors are Rust's), then a live bottled-Steam launch monitor",
    // 90.2-24: the router's stop, between Rust's before-bridge and after-bridge phases.
    usedBy: [ROUTER],
    deletedBy: 98
  },
  // D-04 (90.2-19): the bottle-eligible branch of installRouteShell.ts's install(), lifted whole with its helpers. The
  // install shell calls it until the router's install member passes Rust's install_route answer (90.2-24); the bridge
  // install ports in 95 and the bottled depot install in 96.
  {
    shape: 'relocated',
    name: 'installBottleOrBridge',
    file: `${STEAM_DIR}/bottleInstallRoute.ts`,
    from: `${STEAM_DIR}/installRouteShell.ts`,
    why: "the bridge install after the route answer (installBridgeGame (the bridge install driver, bridgeInstallDriver.ts) and the forced mark), the one function the router install member calls with Rust's bridge answer; since 96.3-13 the CrossOver probe, the route notice, the bottle setup request and the bottled depot install are Rust's",
    // 90.2-24: the router's install, on Rust's bridge or bottle answer.
    usedBy: [ROUTER],
    // 96.3-18 (D-03, D-06): 96.4 -> 98. The importer pass finds one live caller outside the file, the router's install member
    // (router/steamRouter.ts:131), and the router is cut over in 98, so the row waits for it (a row moves to its last
    // caller's phase, never retires early).
    deletedBy: 98
  },
  // 95.2-14 (D-02): the TS half of the bridge install, renamed with its file (gameInstallBridge.ts to bridgeInstallDriver.ts).
  // Bottle provisioning stays TS until 96, so the driver is scheduled with it; 95.2-15 replaced the lease-held body with
  // the Rust install op.
  {
    shape: 'relocated',
    name: 'installBridgeGame',
    file: `${STEAM_DIR}/bridgeInstallDriver.ts`,
    from: `${STEAM_DIR}/gameInstallBridge.ts`,
    why: "the TS half of the bridge install: the sign-in lease, the per-game bottle, the engine settings and removal facts, the Rust install op, the DRM tail and the owed finish; its last caller is bottleInstallRoute.ts (the router's install member), so 98 cuts it over and it is not ported in 96.4 (D-964-01)",
    // bridgeInstallState.ts names it as the caller tag of persistBridgeDrmSignal.
    usedBy: [
      `${STEAM_DIR}/bottleInstallRoute.ts`,
      `${STEAM_DIR}/bridgeInstallState.ts`
    ],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bottleInstallRoute.ts (the router install member) and bridgeInstallState.ts (a caller tag).
    // The router (98) is the last caller.
    deletedBy: 98
  },
  {
    shape: 'relocated',
    name: 'resolveInstallEngineSettings',
    file: `${STEAM_DIR}/bridgeInstallDriver.ts`,
    from: `${STEAM_DIR}/gameInstallBridge.ts`,
    why: "the engine settings a bridge install runs its bottle steps with (the CrossOver bottle's settings, a fallback for a fresh non-CrossOver bottle, or the launch decision for an existing one); the maintenance driver decides the update's and the verify's redist engine with it before the op (95.3-14, OD-B), and its last caller is bridgeMaintenanceDriver.ts, which 98 cuts over (D-964-01)",
    usedBy: [`${STEAM_DIR}/bridgeMaintenanceDriver.ts`],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts.
    // The maintenance driver (98) is the last caller.
    deletedBy: 98
  },
  // 95.2-15: the install itself, over the Rust op: the settings, the facts, the joined flight, the tail and the finish.
  // Exported so the driver's test can drive it without a provisioning run; `installBridgeGame` is its one caller. The body
  // is what `installBridgeGameLeased` was in gameInstallBridge.ts (the lease-held download, shim, redist and tail), now Rust's.
  {
    shape: 'relocated',
    name: 'runBridgeInstallFlight',
    file: `${STEAM_DIR}/bridgeInstallDriver.ts`,
    from: `${STEAM_DIR}/gameInstallBridge.ts`,
    why: 'the bridge install over steambridge_install: the redist engine settings (OD-B) and the removal facts (OD-C) as arguments, one joined flight that runs the op, the DRM tail its drmPrefetch answer asks for and the owed finish in a finally; installBridgeGame calls it in the same file, and it is exported for the driver test, which drives it without a provisioning run; it has no other caller, so it dies with installBridgeGame (98, D-964-01)',
    usedBy: [],
    testSeam: true,
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds no non-test caller (a test seam); its in-file caller is installBridgeGame.
    // It dies with installBridgeGame (98).
    deletedBy: 98
  },
  // 95.3-14: two install-driver helpers the maintenance drivers share (the removal facts are the one `bridgeRemovalFacts`
  // read with its fallback; the DRM runner's bin dir is read the same way for every redist pass).
  {
    shape: 'relocated',
    name: 'removalFactsFor',
    file: `${STEAM_DIR}/bridgeInstallDriver.ts`,
    from: `${STEAM_DIR}/gameInstallBridge.ts`,
    why: "the facts the bridge bottle removal's guard decides on, from the one bridgeRemovalFacts with a read failure falling back to unreadable known installs (null), which Rust refuses; the install driver sends them as `removal` and the maintenance driver sends the same to the uninstall; its last caller is bridgeMaintenanceDriver.ts, which 98 cuts over (D-964-01)",
    usedBy: [`${STEAM_DIR}/bridgeMaintenanceDriver.ts`],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts.
    // The maintenance driver (98) is the last caller.
    deletedBy: 98
  },
  {
    shape: 'relocated',
    name: 'drmWineserverBinDir',
    file: `${STEAM_DIR}/bridgeInstallDriver.ts`,
    from: `${STEAM_DIR}/gameInstallBridge.ts`,
    why: "a registered DRM runner's bin dir, so an op's redist pass can end that runner's wineserver; the install driver and the maintenance driver's update and verify send it beside the engine settings; its last caller is bridgeMaintenanceDriver.ts, which 98 cuts over (D-964-01)",
    usedBy: [`${STEAM_DIR}/bridgeMaintenanceDriver.ts`],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts.
    // The maintenance driver (98) is the last caller.
    deletedBy: 98
  },
  // 95.3-14: the three maintenance drivers, one per op (OD-A), each wired by its cutover plan and deleted with the bridge
  // path in 96. Each replaces the TS flow it is named for: the keep-TS-only-state half of it, over the Rust op.
  {
    shape: 'relocated',
    name: 'driveBridgeUninstall',
    file: `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
    from: `${STEAM_DIR}/uninstallBridge.ts`,
    why: 'the bridge uninstall over steambridge_uninstall: the removal facts and the observation facts as arguments, the removal-refusal and uninstall-failed notices (OD-F) on the typed outcome; replaced uninstallBridgeGame, which 95.3-15 deleted when it cut the router over; its last caller is the uninstall member of the router, which 98 cuts over (D-964-01)',
    usedBy: [ROUTER],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds router/steamRouter.ts (the uninstall member).
    // The router (98) is the last caller.
    deletedBy: 98
  },
  {
    shape: 'relocated',
    name: 'driveBridgeVerify',
    file: `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
    from: `${STEAM_DIR}/verifyBridge.ts`,
    why: "the bridge verify over steambridge_verify: running and busy as the driver read them from the monitors and the in-flight table, the engine settings (OD-B), the in-flight entry, the abort signal and the DRM tail; a verified answer says whether anything was repaired; replaced verifyBridgeGame, which 95.3-16 deleted when it cut the repair over; its last caller is gameMaintenance.ts's repair (imported by the router), which 98 cuts over (D-964-01)",
    usedBy: [`${STEAM_DIR}/gameMaintenance.ts`],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds gameMaintenance.ts (repair), which the router imports.
    // The router and its callee gameMaintenance.ts (98) are the last callers.
    deletedBy: 98
  },
  {
    shape: 'relocated',
    name: 'driveBridgeUpdate',
    file: `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
    from: `${STEAM_DIR}/updateBridge.ts`,
    why: "the bridge update over steambridge_update, with updateBridgeAnswer's rules: an opt-in DLC change runs with Rust's ids and never unattended, an unattended run records its attempt first (CR-02), a live update is joined and the queue's live abort signal reused, and the owed finish is sent in a finally after the DRM tail; replaced updateBridgeGame and updateBridgeAnswer, which 95.3-17 deleted when it cut the router over; its last caller is the router's update member, which 98 cuts over (D-964-01)",
    usedBy: [ROUTER],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98. The importer pass finds router/steamRouter.ts (the update member).
    // The router (98) is the last caller.
    deletedBy: 98
  },
  // 96.3-13 (PD-08): the demoted native orphan's removal, exported so the router's install runs it before it asks Rust
  // (the bottled terminal runs in Rust now). Its removal needs the TS-only removal reads (90.2-19), so it stays TS.
  {
    shape: 'relocated',
    name: 'removeDemotedNativeOrphan',
    file: `${STEAM_DIR}/bottleInstallRoute.ts`,
    from: `${STEAM_DIR}/installRouteShell.ts`,
    why: "quick-260821-le0's demoted native orphan removal (the Apple Silicon, mac_arch 32 and native-ACF-installed gates over removeSteamInstallCopy), run by the router install member before steamlaunch_install and by settleInstallAnswer",
    usedBy: [ROUTER],
    // 96.3-18 (D-03, D-06): 96.4 -> 98. The importer pass finds the router's install member (router/steamRouter.ts:127) and
    // settleInstallAnswer in the same file (bottleInstallRoute.ts:89), whose own caller is the router: the router (98) is the
    // last caller.
    deletedBy: 98
  },
  // 90.2-24: a finished install answer's TS half: the demoted native orphan Rust flags but cannot remove (90.2-19).
  {
    shape: 'relocated',
    name: 'settleInstallAnswer',
    file: `${STEAM_DIR}/bottleInstallRoute.ts`,
    from: `${STEAM_DIR}/installRouteShell.ts`,
    why: "the router install member's finished-answer arm: removeDemotedNativeOrphan when Rust flags nativeOrphan, then the result; the orphan removal is the bottle's (96)",
    usedBy: [ROUTER],
    // 96.3-18 (D-03, D-06): 96.4 -> 98. The importer pass finds one live caller, the router's install member
    // (router/steamRouter.ts:130); the router is cut over in 98.
    deletedBy: 98
  },
  // H8 (90.2-19): the native uninstall's TS-only facts (poll roots, the bridge-authoritative read, other stores' installs
  // with titles, protected roots), gathered by one call. The uninstall shell calls it until the router's uninstall
  // member replaces the shell (90.2-24/25 repoint usedBy); its last input, the bridge-authoritative read, is 95's.
  {
    shape: 'relocated',
    name: 'gatherRemovalFacts',
    file: `${STEAM_DIR}/router/uninstallFacts.ts`,
    from: `${STEAM_DIR}/uninstallRouteShell.ts`,
    why: 'the removal facts only the TS holds, which steaminstallUninstallNative takes beside the appId and mode: the native poll roots, isBridgeAuthoritativeForInstallState, collectKnownInstalls with titles and protectedRootsFor',
    // 90.2-23: steamlaunchUninstall takes its facts (a type import).
    // 90.2-24: the router's uninstall gathers them for steamlaunchUninstall.
    usedBy: [LAUNCH_SHIMS, ROUTER],
    // 95-04 (D-05): 95 -> 95.3. The router's uninstall member is the one live caller and launchShims.ts imports only its type.
    // 95.3-15 (OD-E): 95.3 -> 98. The bridge uninstall's own facts now cross as the op's arguments (the driver gathers them), but the
    // router's uninstall still gathers this file's facts for the native route (steamlaunchUninstall), and `knownInstalls` spans every
    // other store's TS library until 98, so the row waits for the router (D-06: a row moves to its last caller's phase, never retires early).
    deletedBy: 98
  },
  // D-04 (90.2-21, RESEARCH H9): the handle the bridge and bottle modules take in place of the SteamGame class, so the
  // router (90.2-24) hands them a handle and deleting games.ts (90.2-25) changes no bridge file. Its five members are
  // the reads the bridge makes. It goes with the last bridge module that takes it (97).
  {
    shape: 'type',
    name: 'SteamGameHandle',
    file: `${STEAM_DIR}/router/steamGameHandle.ts`,
    from: `${STEAM_DIR}/games.ts`,
    why: 'the bridge and bottle modules take appId, deps, getGameInfo, findGameInfo and restorePinEngine through it instead of the SteamGame class; SteamGame implements it until the router class does',
    usedBy: HANDLE_USERS,
    deletedBy: 97
  },
  // D-23 (90.2-23): the steamlaunch shims. One per op, each one call and one strict parse; their caller is the router
  // (90.2-24), which goes with `LibraryManager.getGame` (98).
  ...SHIM_ROWS,
  // 90.2-23 (ruling 4, Pitfall 6): the sync bottle-eligibility rule, lifted unchanged out of gameEligibility.ts over the
  // metadata mirror. A rustInvoke is async and isNative() is sync, so the router reads the mirror; the parity replay in
  // memberReads.test.ts holds it to Rust's rule. It goes with the metadata mirror (97).
  ...(
    [
      [
        'isBottleEligibleFromMirror',
        'the bottle-eligibility verdict the launch, install, uninstall, settings and direct-launch reads branch on'
      ],
      ['isNativeFromMirror', 'SteamGame.isNative(), sync, for launcher.ts']
    ] as const
  ).map(
    ([name, why]): ScheduleRow => ({
      shape: 'relocated',
      name,
      file: MEMBER_READS,
      from: `${STEAM_DIR}/gameEligibility.ts`,
      why,
      usedBy: MEMBER_READ_USERS[name],
      deletedBy: 97
    })
  ),
  // 90.2-23: the library mirror reads, lifted out of games.ts; findGameInfo's metadata fetch is the Rust enrichment now.
  // They go with LibraryManager.getGame (98).
  ...(
    [
      [
        'findSteamGameInfo',
        'SteamGame.findGameInfo()/getGameInfo(): the library mirror entry, firing steamlaunchEnrich on the need test'
      ],
      [
        'steamExtraInfo',
        'SteamGame.getExtraInfo(): the cached extra, labelled game-page'
      ],
      [
        'isSteamGameAvailable',
        'SteamGame.isGameAvailable(): installed and on disk'
      ]
    ] as const
  ).map(
    ([name, why]): ScheduleRow => ({
      shape: 'relocated',
      name,
      file: MEMBER_READS,
      from: `${STEAM_DIR}/games.ts`,
      why,
      usedBy: MEMBER_READ_USERS[name],
      deletedBy: 98
    })
  ),
  // 90.2-23 (D-04): the last two bridge arms in games.ts, moved unchanged so the router's getSettings and update are a
  // branch and one call.
  {
    shape: 'relocated',
    name: 'getBottleGameSettings',
    file: `${BRIDGE_DIR}/bottleGameSettings.ts`,
    from: `${STEAM_DIR}/games.ts`,
    why: "getSettings' bottle arm: the bottle's GameSettings with the title's engine and overlay overrides merged",
    usedBy: [ROUTER],
    // 96.3-18 (D-03, D-06): 96.4 -> 98. The importer pass finds one live caller, the router's getSettings member
    // (router/steamRouter.ts:77); the router is cut over in 98.
    deletedBy: 98
  },
  // 90.2-24 (D-16): the TS bridge branch of a Play or one-shot, inside the flight Rust adopted for it. It ends that flight
  // once for both arms, so it lives until the later of them: the without-Steam arm (97).
  {
    shape: 'relocated',
    name: 'launchBridgeRouteInFlight',
    file: `${BRIDGE_DIR}/bridgeLaunchRoute.ts`,
    from: `${STEAM_DIR}/launchDispatch.ts`,
    why: 'the handed route run inside the adopted flight (live monitor, the bridge launch, CrossOver-required, bottled Steam, or the without-Steam arm), the recent game on a launch, and the one flight end in a finally (T-90.2-54)',
    usedBy: [ROUTER],
    deletedBy: 97
  },
  // Ruling 6 (90.2-24): the bridge arm of Launch without Steam, moved out of directLaunch/launchWithoutSteam.ts, and the
  // bridge arm of the verdict over the input Rust hands back. The bridge DRM slice ports them (97).
  {
    shape: 'relocated',
    name: 'launchBridgeWithoutSteam',
    file: `${BRIDGE_DIR}/directLaunchBridge.ts`,
    from: `${STEAM_DIR}/directLaunch/launchWithoutSteam.ts`,
    why: "the bridge launch without Steam over Rust's handed input: the verdict, the bridge launch with its args, and the fall back through steamlaunchPlay with the adopted flightId (verdict not applying, late Steam DRM); a one-shot never falls back (T-81-24)",
    usedBy: [`${BRIDGE_DIR}/bridgeLaunchRoute.ts`],
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/bridgeLaunchRoute.ts, which the cutover deletes; 97-10 ported it to `head::run::run` with `HeadOptions::without_steam`.
    deletedBy: 97.3
  },
  {
    shape: 'relocated',
    name: 'bridgeDirectLaunchVerdict',
    file: `${BRIDGE_DIR}/directLaunchBridge.ts`,
    from: `${STEAM_DIR}/directLaunch/directLaunchProbes.ts`,
    why: "the router getDirectLaunchVerdict member's bridge arm: the verdict over the bridge input Rust handed back",
    usedBy: [ROUTER],
    deletedBy: 97
  },
  // 90.2-25 (D-08): the bridge arm's verdict core, moved unchanged out of directLaunch/directLaunchVerdict.ts (with
  // `computeBridge`, the argument split and the v4 cache record, now private to it) when directLaunch/ was deleted. The
  // bridge DRM slice ports it (97).
  {
    shape: 'relocated',
    name: 'getBridgeDirectLaunchVerdict',
    file: `${BRIDGE_DIR}/directLaunchVerdictCore.ts`,
    from: `${STEAM_DIR}/directLaunch/directLaunchVerdict.ts`,
    why: "getDirectLaunchVerdict's bridge arm over injected probes: the host and install gates, the v4 cache record in steam_direct_launch_verdict, else computeBridge",
    usedBy: [`${BRIDGE_DIR}/directLaunchBridge.ts`],
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/directLaunchBridge.ts, which the cutover deletes; 97-06 ported it to `gamelib_steamlaunch::direct::bridge_direct_launch_verdict`.
    deletedBy: 97.3
  },
  {
    shape: 'relocated',
    name: 'toView',
    file: `${BRIDGE_DIR}/directLaunchVerdictCore.ts`,
    from: `${STEAM_DIR}/directLaunch/directLaunchVerdict.ts`,
    why: "the renderer's view of a bridge verdict (the launch plan dropped), for the sidecar's getSteamDirectLaunchVerdict answer",
    usedBy: [`src/backend/sidecar/steamFlowRegistration.ts`],
    deletedBy: 97
  },
  // 90.2-25 (D-08): the direct-launch outcome reporting, moved unchanged out of directLaunch/directLaunchOutcome.ts. The
  // bridge's wine launch is the one route left that reports through it (the Mac-native route is Rust's, 90.2-12).
  ...(
    [
      [
        'isDirectLaunchEarlyExit',
        'whether a without-Steam launch ended inside the early-exit window'
      ],
      [
        'formatDirectLaunchStartedLine',
        'the started log line of a without-Steam launch'
      ],
      [
        'pushDirectLaunchNotice',
        'the closed-kind direct-launch notice push (T-pvk-01)'
      ],
      [
        'reportDirectLaunchEarlyExit',
        'the early-exit log line and notice of a without-Steam launch'
      ]
    ] as const
  ).map(
    ([name, why]): ScheduleRow => ({
      shape: 'relocated',
      name,
      file: `${BRIDGE_DIR}/bridgeDirectLaunchOutcome.ts`,
      from: `${STEAM_DIR}/directLaunch/directLaunchOutcome.ts`,
      why,
      // 96.2-14, 96.2-16: the session reactions call the early-exit test and the early-exit report, the head still shows
      // the started line, and both the head (a head step that threw) and the reactions push the failure notice.
      usedBy:
        name === 'formatDirectLaunchStartedLine'
          ? [`${STEAM_DIR}/gameBridgeWineLaunch.ts`]
          : name === 'pushDirectLaunchNotice'
            ? [
                `${BRIDGE_DIR}/bridgeSessionReactions.ts`,
                `${STEAM_DIR}/gameBridgeWineLaunch.ts`
              ]
            : [`${BRIDGE_DIR}/bridgeSessionReactions.ts`],
      deletedBy: 97
    })
  ),
  // 96.2-14 (D-06): the session-time reactions of the DRM, overlay and without-Steam arms, driven by Rust's one-way
  // `steamBridgeSessionEvent` frame. 97's session-time logic stays TS until 97 ports it, and Rust never calls TS (95 D-03),
  // so the launch moving onto the Rust op (96.2-16) leaves these three arms their reactions through events. New code, not
  // moved, and the whole file goes with the arms it serves.
  {
    shape: 'residue',
    name: 'registerBridgeSessionEvents',
    file: `${BRIDGE_DIR}/bridgeSessionReactions.ts`,
    why: "the boot registration of Rust's steamBridgeSessionEvent frame (D-06): it validates the frame strictly and runs the arms' reactions of the launch it names",
    usedBy: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 97
  },
  {
    shape: 'residue',
    name: 'expectBridgeSessionReactions',
    file: `${BRIDGE_DIR}/bridgeSessionReactions.ts`,
    why: "registers a launch's DRM, overlay and without-Steam reactions before it calls the Rust op (D-06); the per-boot table holds them, not module state",
    usedBy: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
    deletedBy: 97
  },
  {
    shape: 'residue',
    name: 'bindBridgeSessionGeneration',
    file: `${BRIDGE_DIR}/bridgeSessionReactions.ts`,
    why: "fixes a launch's reactions to the session generation the Rust op answered, so an older session's events are ignored (D-06)",
    usedBy: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
    deletedBy: 97
  },
  // 96.2-15 (D-06, Q1): the one pure builder of the `steambridge_launch` payload. The Rust op takes the launch's prepared
  // inputs as data, and the TS head that prepares them (known fixes, DLL overrides, DRM and overlay staging, engine
  // selection) stays until 97 moves it, so the payload's builder is 97 residue like the reactions above. New code; its caller,
  // `fireBridgeWineLaunch`, is the head 96.2-16 cut over. `BridgeLaunchOpParts` is a type, so it has no row.
  {
    shape: 'residue',
    name: 'buildBridgeLaunchOpInput',
    file: `${BRIDGE_DIR}/bridgeLaunchOp.ts`,
    why: "builds the steambridge_launch payload of every arm (bridge, no-helper, without-Steam, DRM, overlay) from the head's prepared parts, one pure function proven against the wire's strict tuple (D-06, Q1)",
    usedBy: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/bridgeLaunchOp.ts (its own file) and gameBridgeWineLaunch.ts; 97-10 ported it to `head::input::build_launch_input`.
    deletedBy: 97.3
  },
  // 96.2-18 (Pitfall 8): the one awaited answer to "which phase is this app's launch in", covering both monitors (the TS
  // bottled-Steam one until 96.3, Rust's bridged session). New code; its callers were the engine facts of the 97 head, the
  // maintenance driver's running check and the handed route's single-flight guard. 97.1-12 (D-15) took the first two to
  // `steambridgeSessionPhase` directly (both hold Steam appIds only), so the handed route's guard is its one caller left (97).
  {
    shape: 'residue',
    name: 'liveLaunchPhase',
    file: `${BRIDGE_DIR}/livePhase.ts`,
    why: "answers a live bottled-Steam monitor's phase, else Rust's session phase, so no TS reader sees null for a live bridged session (Pitfall 8); the handed route's single-flight guard awaits it",
    usedBy: [`${BRIDGE_DIR}/bridgeLaunchRoute.ts`],
    deletedBy: 97
  },
  // 96.3-18 (D-03, D-06): the two log helpers `bottleLaunchSignals.ts` keeps after 96.3-16 deleted the bottled launch and monitor
  // that were its other callers. Not moved: the file was shrunk in place, so they are new rows of no origin (`residue`). The
  // importer pass finds one live caller, the 97 overlay attach watch (bridge/overlay/overlayAttachWatch.ts, the only non-test
  // file that names either), so 97 deletes them with it.
  {
    shape: 'residue',
    name: 'readBoundedTail',
    file: `${STEAM_DIR}/bottleLaunchSignals.ts`,
    why: "reads the bounded tail of a log file (T-51-18's cap) for the overlay attach watch's attach and failure signals; the one function of the file that does real I/O",
    usedBy: [`${BRIDGE_DIR}/overlay/overlayAttachWatch.ts`],
    deletedBy: 97
  },
  {
    shape: 'residue',
    name: 'parseTimestampedLine',
    file: `${STEAM_DIR}/bottleLaunchSignals.ts`,
    why: 'parses one timestamped log line into its time and text for the overlay attach watch, so a line older than the watch is ignored',
    usedBy: [`${BRIDGE_DIR}/overlay/overlayAttachWatch.ts`],
    deletedBy: 97
  },
  // 96.2-16 (D-06, Q1): the 97 head of a bridged Play. It keeps its name and signature for its callers; it prepares what
  // only the TypeScript still decides (known fixes, DLL overrides, DRM env and registry writes, overlay merges, command
  // parts, start folder, wine log), makes the one `steambridge_launch` call and answers its `started`. The whole file goes
  // with the DRM and overlay arms it prepares (97).
  {
    shape: 'residue',
    name: 'fireBridgeWineLaunch',
    file: `${STEAM_DIR}/gameBridgeWineLaunch.ts`,
    why: "the 97 head of a bridged Play: prepares the launch's inputs and makes the one steambridge_launch call (D-06, Q1); the three launch arms of gameBridgeLaunch.ts and the DRM launch of drmModeLaunch.ts call it",
    usedBy: [
      `${BRIDGE_DIR}/drm/drmModeLaunch.ts`,
      `${STEAM_DIR}/gameBridgeLaunch.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'residue',
    name: 'withUserGameEnv',
    file: `${STEAM_DIR}/gameBridgeWineLaunch.ts`,
    why: "folds the game's own per-game env into the bridge bottle settings before the known fixes and the overlay merge; only the head calls it, and it is exported for its own test (bridgeUserGameEnv.test.ts)",
    usedBy: [],
    testSeam: true,
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds only gameBridgeWineLaunch.ts, its own file; 97-07 ported it to `head::known_fixes::with_user_game_env`.
    deletedBy: 97.3
  },
  // 90.2-25 (D-08): the install form's two bridge-and-bottle writes, moved unchanged out of installFormIpc.ts (its read,
  // isSteamBottleEligible, is Rust's since 90.2-22). 96.3-09 moved the first (the bottle engine write) to Rust, so its
  // row is gone; the second goes with the verdict store it writes.
  {
    shape: 'relocated',
    name: 'handleSetSteamBridgeUserRoute',
    file: `${BRIDGE_DIR}/bridgeInstallForm.ts`,
    from: `${STEAM_DIR}/installFormIpc.ts`,
    why: "the setSteamBridgeUserRoute channel: the user's bridge or bottle override and the notice acknowledgement, validated (T-51-30); its one caller is the setSteamBridgeUserRoute registration, which goes with the verdict store (97)",
    usedBy: [`src/backend/sidecar/steamAuthFlowRegistration.ts`],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 97. The importer pass finds one caller, the setSteamBridgeUserRoute registration in
    // sidecar/steamAuthFlowRegistration.ts; the channel writes the verdict store 97 owns (RESEARCH section E), so the
    // registration and this row go with the verdict store, not with the sidecar's boot glue (98).
    deletedBy: 97
  },
  // 90.2-24 (SC3, D-04): the Steam Game itself. LibraryManager.getGame answers it; it goes with getGame (98). The D-04
  // source gate below holds it thin.
  {
    shape: 'router',
    name: 'SteamRouterGame',
    file: ROUTER,
    why: 'the Steam Game: one Rust shim call and one branch per routed member, one call per other member',
    usedBy: [
      `${STEAM_DIR}/library/index.ts`,
      `${STEAM_DIR}/library/macArch.ts`
    ],
    deletedBy: 98
  },
  // D-23 (90.2-23): the strict parsers the shims answer through, deleted with them (98).
  ...REPLY_ROWS
]

const key = (file: string, name: string): string => `${file}#${name}`

/** The exported interfaces and type aliases of a source file (`findExportedValues` skips both). */
function findExportedTypes(path: string, source: string): string[] {
  const sf = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, true)
  const names: string[] = []
  for (const st of sf.statements) {
    if (
      (ts.isInterfaceDeclaration(st) || ts.isTypeAliasDeclaration(st)) &&
      (ts.getModifiers(st) ?? []).some(
        (m) => m.kind === ts.SyntaxKind.ExportKeyword
      )
    )
      names.push(st.name.text)
  }
  return names
}

/** Why the schedule as a whole cannot be trusted: an empty schedule checks nothing. */
function scheduleProblems(schedule: readonly ScheduleRow[]): string[] {
  return schedule.length === 0
    ? ['the schedule is empty, so it checks nothing']
    : []
}

/** Why a row's file or export does not exist. */
function existenceProblems(
  row: ScheduleRow,
  base: string = REPO_ROOT
): string[] {
  const label = `${row.name} (${row.shape})`
  const filePath = join(base, row.file)
  if (!existsSync(filePath))
    return [`${label}: file ${row.file} does not exist`]
  const source = readFileSync(filePath, 'utf8')
  const exported =
    row.shape === 'type'
      ? findExportedTypes(row.file, source)
      : findExportedValues(row.file, source)
  return exported.includes(row.name)
    ? []
    : [`${label}: ${row.file} does not export '${row.name}'`]
}

/** The exports of each scheduled file that no row names: a moved file carries every export it holds on a row. */
function unscheduledExports(
  schedule: readonly ScheduleRow[],
  base: string = REPO_ROOT
): string[] {
  const problems: string[] = []
  for (const file of [...new Set(schedule.map((r) => r.file))].sort()) {
    const filePath = join(base, file)
    if (!existsSync(filePath)) continue
    const named = new Set(
      schedule.filter((r) => r.file === file).map((r) => r.name)
    )
    for (const name of findExportedValues(file, readFileSync(filePath, 'utf8')))
      if (!named.has(name)) problems.push(`${key(file, name)}: no row`)
  }
  return problems
}

/**
 * Why a row is not complete: every row says why; a relocated or type row names the file it moved out of, and a shim or
 * reply row (new code) names none; a rust-shim row names its channel and no other row does.
 */
function relocatedProblems(row: ScheduleRow): string[] {
  const label = `${row.name} (${row.shape})`
  const problems: string[] = []
  const moved = row.shape === 'relocated' || row.shape === 'type'
  if (moved && !row.from) problems.push(`${label}: no from`)
  if (moved && row.from === row.file)
    problems.push(`${label}: from is the file it lives in`)
  if (!moved && row.from !== undefined)
    problems.push(`${label}: a ${row.shape} row moved out of nothing`)
  if (row.shape === 'rust-shim' && !row.channel)
    problems.push(`${label}: no channel`)
  if (row.shape !== 'rust-shim' && row.channel !== undefined)
    problems.push(`${label}: only a rust-shim row has a channel`)
  if (row.why.length === 0) problems.push(`${label}: no why`)
  return problems
}

/** The non-test files in `files`, other than `row.file`, that name `row.name` as a word. */
function namedBy(files: readonly StrippedFile[], row: ScheduleRow): string[] {
  const word = new RegExp(`\\b${row.name}\\b`)
  return files
    .filter((f) => f.path !== row.file && word.test(f.code))
    .map((f) => f.path)
    .sort()
}

/** Why a row's `usedBy` is not exactly the files that name it. */
function usedByProblems(
  files: readonly StrippedFile[],
  row: ScheduleRow
): string[] {
  const usedBy = [...row.usedBy].sort()
  const actual = namedBy(files, row)
  if (row.wiredIn !== undefined) {
    if (usedBy.length > 0)
      return [
        `${row.name} (${row.shape}): wiredIn '${row.wiredIn}' but usedBy is not empty`
      ]
    return actual.length === 0
      ? []
      : [
          `${row.name} (${row.shape}): wiredIn '${row.wiredIn}' but named by [${actual.join(', ')}]; drop wiredIn for usedBy`
        ]
  }
  if (row.testSeam) {
    if (usedBy.length > 0)
      return [`${row.name} (${row.shape}): a testSeam but usedBy is not empty`]
    return actual.length === 0
      ? []
      : [
          `${row.name} (${row.shape}): a testSeam but named by [${actual.join(', ')}]`
        ]
  }
  if (usedBy.length === 0) return [`${row.name} (${row.shape}): no usedBy`]
  return usedBy.join('\n') === actual.join('\n')
    ? []
    : [
        `${row.name} (${row.shape}): usedBy [${usedBy.join(', ')}] but named by [${actual.join(', ')}]`
      ]
}

const ROADMAP_FILE = '.planning/ROADMAP.md'

/**
 * The legal `deletedBy` values: the integers 90..99, every inserted decimal phase the roadmap declares with a
 * `### Phase N.M:` heading whose N lies in 90..99, and every integer phase above 99 the roadmap declares with a
 * `### Phase N:` heading. A missing roadmap contributes no decimal and no later phase.
 */
function allowedDeletedBy(roadmap: string): ReadonlySet<number> {
  const allowed = new Set<number>()
  for (let n = 90; n <= 99; n++) allowed.add(n)
  for (const m of roadmap.matchAll(/^### Phase (\d+)\.(\d+):/gm)) {
    const major = Number(m[1])
    if (major >= 90 && major <= 99) allowed.add(Number(`${m[1]}.${m[2]}`))
  }
  for (const m of roadmap.matchAll(/^### Phase (\d+):/gm)) {
    const phase = Number(m[1])
    if (phase > 99) allowed.add(phase)
  }
  return allowed
}

const ROADMAP_TEXT = existsSync(join(REPO_ROOT, ROADMAP_FILE))
  ? readFileSync(join(REPO_ROOT, ROADMAP_FILE), 'utf8')
  : ''
const ALLOWED_DELETED_BY = allowedDeletedBy(ROADMAP_TEXT)

/** Why a row's `deletedBy` is not a phase in 90..99 or a roadmap-declared phase above 99. */
function deletedByProblems(
  schedule: readonly ScheduleRow[],
  allowed: ReadonlySet<number> = ALLOWED_DELETED_BY
): string[] {
  return schedule
    .filter((r) => !allowed.has(r.deletedBy))
    .map(
      (r) =>
        `${key(r.file, r.name)}: deletedBy ${String(r.deletedBy)} is not a phase in 90..99 or a roadmap-declared phase above 99`
    )
}

/** The channel prefix the steamlaunch shims send on (90.2-23). */
const LAUNCH_PREFIXES = ['RUST_STEAMLAUNCH_'] as const

/** Every call expression under `node`. */
function callsUnder(node: ts.Node): ts.CallExpression[] {
  const out: ts.CallExpression[] = []
  const visit = (n: ts.Node): void => {
    if (ts.isCallExpression(n)) out.push(n)
    ts.forEachChild(n, visit)
  }
  visit(node)
  return out
}

const calleeName = (call: ts.CallExpression): string | undefined =>
  ts.isIdentifier(call.expression)
    ? call.expression.text
    : ts.isPropertyAccessExpression(call.expression)
      ? call.expression.name.text
      : undefined

/**
 * Why a rust-shim row's function is not the D-23 shape: a declared function whose body is one `return
 * parseX(await <deps>.requestRustInvoke(<row channel>, ...), ...)`, with no other `requestRustInvoke` and no other
 * `parse*` call anywhere in it.
 */
function shimShapeProblems(row: ScheduleRow, source: string): string[] {
  const label = `${row.name} (rust-shim)`
  const sf = ts.createSourceFile(row.file, source, ts.ScriptTarget.Latest, true)
  const fn = sf.statements.find(
    (st): st is ts.FunctionDeclaration =>
      ts.isFunctionDeclaration(st) && st.name?.text === row.name
  )
  if (!fn?.body) return [`${label}: not a function declaration in ${row.file}`]
  const [only, ...rest] = fn.body.statements
  if (
    only === undefined ||
    rest.length > 0 ||
    !ts.isReturnStatement(only) ||
    only.expression === undefined
  )
    return [`${label}: the body is not one return`]
  const parse = only.expression
  if (
    !ts.isCallExpression(parse) ||
    !ts.isIdentifier(parse.expression) ||
    !/^parse[A-Z]/.test(parse.expression.text)
  )
    return [`${label}: it does not return one parse* call`]
  const awaited = parse.arguments[0]
  const invoke =
    awaited !== undefined && ts.isAwaitExpression(awaited)
      ? awaited.expression
      : undefined
  if (
    invoke === undefined ||
    !ts.isCallExpression(invoke) ||
    calleeName(invoke) !== 'requestRustInvoke'
  )
    return [`${label}: the parse does not read an awaited requestRustInvoke`]
  const channel = invoke.arguments[0]
  if (
    channel === undefined ||
    !ts.isIdentifier(channel) ||
    channel.text !== row.channel
  )
    return [`${label}: it does not send its row channel ${String(row.channel)}`]
  const calls = callsUnder(fn.body)
  const invokes = calls.filter((c) => calleeName(c) === 'requestRustInvoke')
  const parses = calls.filter((c) => /^parse[A-Z]/.test(calleeName(c) ?? ''))
  if (invokes.length !== 1 || parses.length !== 1)
    return [
      `${label}: ${String(invokes.length)} requestRustInvoke and ${String(parses.length)} parse calls, not one each`
    ]
  return []
}

/**
 * Both directions over the `RUST_STEAMLAUNCH_*` calls in `files`: every typed call sits in a rust-shim row's function
 * and sends that row's channel, and every rust-shim row's function holds one.
 */
function launchCallProblems(
  files: readonly StrippedFile[],
  schedule: readonly ScheduleRow[]
): { unscheduled: string[]; orphaned: string[] } {
  const found = findRustCalls(files, LAUNCH_PREFIXES).map(
    (c) => `${key(c.path, c.fn)} -> ${c.constant}`
  )
  const rows = schedule
    .filter((r) => r.shape === 'rust-shim')
    .map((r) => `${key(r.file, r.name)} -> ${String(r.channel)}`)
  return {
    unscheduled: found.filter((k) => !rows.includes(k)).sort(),
    orphaned: rows.filter((k) => !found.includes(k)).sort()
  }
}

/** The files the games.ts import gate covers: every non-test file under `bridge/` and the listed bridge and bottle modules. */
function gamesImportGated(files: readonly StrippedFile[]): StrippedFile[] {
  const listed = new Set<string>(BRIDGE_AND_BOTTLE_MODULES)
  return files.filter(
    (f) => f.path.startsWith(`${BRIDGE_DIR}/`) || listed.has(f.path)
  )
}

/** Each gated file that imports `games.ts`, a type-only import included, named. */
function gamesImportProblems(files: readonly StrippedFile[]): string[] {
  return findImporters(gamesImportGated(files), `${STEAM_DIR}/games.ts`)
    .sort()
    .map((path) => `${path} imports games.ts; take a SteamGameHandle instead`)
}

/**
 * D-04 (90.2-24): the modules the router may take a value from. The Rust shims and the member reads, the removal facts,
 * the TS auto-update marker, the maintenance calls, the logger and the cross-store shortcut util; plus any bridge or
 * bottle module (every file under `bridge/` and `BRIDGE_AND_BOTTLE_MODULES`), each of whose values is a branch row in
 * `ROUTER_BRANCHES`. A type-only import may come from anywhere.
 */
const ROUTER_VALUE_MODULES: readonly string[] = [
  'backend/logger',
  'backend/humbleshortcuts/shortcuts',
  `${STEAM_DIR}/autoUpdateAttempts`,
  // 95.2-12: the built-in engine helper restorePinEngine calls. It is a pinned-engine util, not a bridge or bottle branch;
  // its schedule row (deletedBy 98, the router's) is in steamServicesShimSchedule.test.ts.
  `${STEAM_DIR}/engine/pinnedEngine`,
  `${STEAM_DIR}/gameMaintenance`,
  `${STEAM_DIR}/mirror/libraryShims`,
  `${STEAM_DIR}/router/memberReads`,
  `${STEAM_DIR}/router/uninstallFacts`,
  `${SESSION_DIR}/launchShims`
]

/** The Rust shim modules: a call to a value imported from one is a Rust call (at most one per member, `stop` two). */
const ROUTER_RUST_MODULES: readonly string[] = [
  `${STEAM_DIR}/mirror/libraryShims`,
  `${SESSION_DIR}/launchShims`
]

/** The one member that makes two Rust calls: Rust's before-bridge and after-bridge stop phases around the bridge's stop. */
const ROUTER_TWO_RUST_CALLS: ReadonlySet<string> = new Set(['stop'])

interface RouterBranch {
  /** The bridge or bottle export the router calls. */
  name: string
  /** Its repo-relative file. */
  file: string
  /** The bridge phase that ports it away (95.1 to 95.3 shared-redist, install, update/verify/uninstall, 96 launch and bottle lifecycle, 97 DRM/overlay, 98 the router's own cutover). */
  deletedBy: 93 | 95.1 | 95.2 | 95.3 | 96 | 97 | 98
}

/**
 * Each bridge or bottle branch the router calls, with the phase that ports it (D-04: every bridge branch is a scheduled
 * row). A branch that is also a row of this schedule must carry the same `deletedBy`; the rest are rows of
 * `steamServicesShimSchedule.test.ts` (the uninstall halves) or scheduled with their file (`bridgeInstallDriver.ts`, 96).
 */
const ROUTER_BRANCHES: readonly RouterBranch[] = [
  {
    // 96.3-18: re-dated 96.4 -> 98 with its schedule row (its last caller is the router, which 98 cuts over).
    name: 'getBottleGameSettings',
    file: `${BRIDGE_DIR}/bottleGameSettings.ts`,
    deletedBy: 98
  },
  {
    // 97.3-02 (D-14): the update gate as one TS pre-step before steamlaunch_play: route read, per-game setting, the
    // per-boot in-flight join, then the gate. launch() keeps one Rust shim call plus this one scheduled function.
    name: 'prepareBridgeLaunch',
    file: `${BRIDGE_DIR}/bridgeLaunchUpdateGate.ts`,
    deletedBy: 93
  },
  {
    name: 'launchBridgeRouteInFlight',
    file: `${BRIDGE_DIR}/bridgeLaunchRoute.ts`,
    deletedBy: 97
  },
  {
    name: 'bridgeDirectLaunchVerdict',
    file: `${BRIDGE_DIR}/directLaunchBridge.ts`,
    deletedBy: 97
  },
  {
    // 96.2-18: re-dated 96.4 -> 98 with its schedule row (its last caller is the router, which 98 cuts over).
    name: 'stopBridgeSession',
    file: `${BRIDGE_DIR}/bridgeStopProbe.ts`,
    deletedBy: 98
  },
  {
    // 95.3-17: the update's bridge arm over the Rust op; it replaced `updateBridgeAnswer` (bridgeUpdateRoute.ts, deleted).
    name: 'driveBridgeUpdate',
    file: `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98 with its schedule row. The importer pass finds router/steamRouter.ts.
    deletedBy: 98
  },
  {
    // 96.3-18: re-dated 96.4 -> 98 with its schedule row (its last caller is the router, which 98 cuts over).
    name: 'installBottleOrBridge',
    file: `${STEAM_DIR}/bottleInstallRoute.ts`,
    deletedBy: 98
  },
  {
    // 96.3-18: re-dated 96.4 -> 98 with its schedule row.
    name: 'settleInstallAnswer',
    file: `${STEAM_DIR}/bottleInstallRoute.ts`,
    deletedBy: 98
  },
  {
    // 96.3-13 (PD-08): the router's install removes a demoted native orphan before it asks Rust.
    // 96.3-18: re-dated 96.4 -> 98 with its schedule row.
    name: 'removeDemotedNativeOrphan',
    file: `${STEAM_DIR}/bottleInstallRoute.ts`,
    deletedBy: 98
  },
  {
    // 95.3-15: the uninstall's bridge arm over the Rust op; it replaced `uninstallBridgeGame` (uninstallBridge.ts, deleted).
    name: 'driveBridgeUninstall',
    file: `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
    // 96.4-04 (D-03, D-964-01): 96.4 -> 98 with its schedule row. The importer pass finds router/steamRouter.ts.
    deletedBy: 98
  }
  // 96.3-11: `requestBottleSetupForUninstall` and `uninstallBottleGameDirectly` are no longer router branches: the
  // uninstall route answers `{ result }` or the bridge route, and the bottled uninstall runs in Rust.
]

interface RouterImport {
  /** The imported module, repo-relative without extension (a relative specifier resolved; a bare one as written). */
  module: string
  /** The value names it imports (a type-only import or element contributes none). */
  values: string[]
}

/** The router's imports, resolved against its own path. */
function routerImports(file: string, sf: ts.SourceFile): RouterImport[] {
  const out: RouterImport[] = []
  for (const st of sf.statements) {
    if (!ts.isImportDeclaration(st) || !ts.isStringLiteral(st.moduleSpecifier))
      continue
    const spec = st.moduleSpecifier.text
    const module = spec.startsWith('.')
      ? posix.join(posix.dirname(file), spec)
      : spec
    const clause = st.importClause
    const values: string[] = []
    if (clause && !clause.isTypeOnly) {
      if (clause.name) values.push(clause.name.text)
      const bindings = clause.namedBindings
      if (bindings && ts.isNamespaceImport(bindings))
        values.push(bindings.name.text)
      if (bindings && ts.isNamedImports(bindings))
        for (const el of bindings.elements)
          if (!el.isTypeOnly) values.push(el.name.text)
    }
    out.push({ module, values })
  }
  return out
}

/** A bridge or bottle module: a file under `bridge/` or one of `BRIDGE_AND_BOTTLE_MODULES`, extension-free. */
const isBridgeOrBottleModule = (module: string): boolean =>
  module.startsWith(`${BRIDGE_DIR}/`) ||
  BRIDGE_AND_BOTTLE_MODULES.some((m) => m.replace(/\.ts$/, '') === module)

/** The banned constructs under `node` (D-04: no orchestration), each named by its kind. */
function bannedConstructs(node: ts.Node): string[] {
  const found: string[] = []
  const visit = (n: ts.Node): void => {
    if (
      ts.isForStatement(n) ||
      ts.isForOfStatement(n) ||
      ts.isForInStatement(n) ||
      ts.isWhileStatement(n) ||
      ts.isDoStatement(n)
    )
      found.push('a loop')
    if (ts.isTryStatement(n)) found.push('a try')
    if (
      ts.isNewExpression(n) &&
      ts.isIdentifier(n.expression) &&
      (n.expression.text === 'Map' || n.expression.text === 'Set')
    )
      found.push(`new ${n.expression.text}`)
    ts.forEachChild(n, visit)
  }
  visit(node)
  return found
}

/** The class members of `sf`'s classes with a body, named: methods, accessors and arrow-valued properties. */
function routerMembers(sf: ts.SourceFile): { name: string; body: ts.Node }[] {
  const members: { name: string; body: ts.Node }[] = []
  for (const st of sf.statements) {
    if (!ts.isClassDeclaration(st)) continue
    for (const m of st.members) {
      const name =
        m.name && (ts.isIdentifier(m.name) || ts.isStringLiteral(m.name))
          ? m.name.text
          : ts.isConstructorDeclaration(m)
            ? 'constructor'
            : '?'
      if (
        (ts.isMethodDeclaration(m) ||
          ts.isConstructorDeclaration(m) ||
          ts.isGetAccessorDeclaration(m)) &&
        m.body
      )
        members.push({ name, body: m.body })
      if (ts.isPropertyDeclaration(m) && m.initializer)
        members.push({ name, body: m.initializer })
    }
  }
  return members
}

/**
 * Why the router is not D-04's thin shape: an import from a module it may not take a value from, a banned construct (a
 * loop, a `try`, `new Map`/`new Set`) anywhere, a module-level `let`/`var`, or a member with more than one Rust call
 * (`stop`: two). Each problem names the member or the import.
 */
function routerGateProblems(file: string, source: string): string[] {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true)
  const problems: string[] = []
  const imports = routerImports(file, sf)
  for (const imp of imports) {
    if (imp.values.length === 0) continue
    if (
      !ROUTER_VALUE_MODULES.includes(imp.module) &&
      !isBridgeOrBottleModule(imp.module)
    )
      problems.push(
        `import ${imp.values.join(', ')} from ${imp.module}: not a shim, member read, bridge or bottle module, or allowed util`
      )
  }
  for (const st of sf.statements) {
    if (
      ts.isVariableStatement(st) &&
      (ts.getCombinedNodeFlags(st.declarationList) & ts.NodeFlags.Const) === 0
    )
      problems.push('module level: a let or var')
    if (!ts.isClassDeclaration(st) && !ts.isImportDeclaration(st))
      for (const what of bannedConstructs(st))
        problems.push(`module level: ${what}`)
  }
  const rustNames = new Set(
    imports
      .filter((i) => ROUTER_RUST_MODULES.includes(i.module))
      .flatMap((i) => i.values)
  )
  for (const member of routerMembers(sf)) {
    for (const what of bannedConstructs(member.body))
      problems.push(`${member.name}: ${what}`)
    const rustCalls = callsUnder(member.body).filter((c) =>
      rustNames.has(calleeName(c) ?? '')
    ).length
    const limit = ROUTER_TWO_RUST_CALLS.has(member.name) ? 2 : 1
    if (rustCalls > limit)
      problems.push(
        `${member.name}: ${String(rustCalls)} Rust calls, more than ${String(limit)}`
      )
  }
  return problems
}

/**
 * Both directions between the router's bridge and bottle value imports and `ROUTER_BRANCHES` (by file and name), and
 * each branch that is a row of `schedule` carries that row's `deletedBy`.
 */
function routerBranchProblems(
  file: string,
  source: string,
  branches: readonly RouterBranch[],
  schedule: readonly ScheduleRow[]
): string[] {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true)
  const called = routerImports(file, sf)
    // gameMaintenance.ts is listed among the bridge and bottle modules for the games.ts gate, but the router takes it as
    // an allowed module (the maintenance calls: move, verify, save sync), not as a bridge branch.
    .filter(
      (i) =>
        isBridgeOrBottleModule(i.module) &&
        !ROUTER_VALUE_MODULES.includes(i.module)
    )
    .flatMap((i) => i.values.map((v) => `${i.module}.ts#${v}`))
  const listed = branches.map((b) => key(b.file, b.name))
  const problems = [
    ...called
      .filter((k) => !listed.includes(k))
      .map(
        (k) => `${k}: a bridge or bottle branch with no ROUTER_BRANCHES row`
      ),
    ...listed
      .filter((k) => !called.includes(k))
      .map((k) => `${k}: a ROUTER_BRANCHES row the router does not call`)
  ]
  for (const b of branches) {
    const row = schedule.find((r) => r.file === b.file && r.name === b.name)
    if (row && row.deletedBy !== b.deletedBy)
      problems.push(
        `${key(b.file, b.name)}: branch deletedBy ${String(b.deletedBy)} but its schedule row says ${String(row.deletedBy)}`
      )
  }
  return problems.sort()
}

const ROUTER_SOURCE = readFileSync(join(REPO_ROOT, ROUTER), 'utf8')

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('steamLaunchShimSchedule', () => {
  it('anti-vacuity: the walk read a real src and meta tree', () => {
    assertAtOrAboveFloor(
      'steamLaunchShimSchedule src+meta files',
      allWalk.count,
      SOURCE_FILES_FLOOR
    )
  })

  it('the schedule is not empty', () => {
    expect(scheduleProblems(SCHEDULE)).toEqual([])
  })

  it('every row has a unique file and name', () => {
    const keys = SCHEDULE.map((r) => key(r.file, r.name))
    expect(new Set(keys).size).toBe(keys.length)
  })

  // One loop per check rather than `it.each`, so the checks share the walk and name the failing row.
  it('every row exists in its file as an export', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, problems: existenceProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every export of a scheduled file has a row', () => {
    expect(unscheduledExports(SCHEDULE)).toEqual([])
  })

  it('every relocated row says why and names the file it moved out of', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, problems: relocatedProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  // Every row's problems in one list, so a move that shifts several callers names them all in one run.
  it('every row is named by exactly its usedBy files', () => {
    expect(
      SCHEDULE.flatMap((row) => usedByProblems(allWalk.files, row))
    ).toEqual([])
  })

  it('every row is scheduled for deletion in a roadmap phase in 90..99 or a declared phase above 99', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })

  // D-23 (90.2-23): every steamlaunch shim is one call and one strict parse on its row channel.
  it('every rust-shim row is one requestRustInvoke on its row channel and one strict parse, returned', () => {
    for (const row of SCHEDULE.filter((r) => r.shape === 'rust-shim')) {
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({
        row: row.name,
        problems: shimShapeProblems(row, source)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('the rust-shim rows are exactly one per steamlaunch op (the nine RUST_STEAMLAUNCH_CHANNELS)', () => {
    const channels = SCHEDULE.filter((r) => r.shape === 'rust-shim').map((r) =>
      String(r.channel)
    )
    expect(channels).toHaveLength(9)
    expect([...channels].sort()).toEqual(
      RUST_STEAMLAUNCH_CHANNELS.map((c) => `RUST_${c.toUpperCase()}`).sort()
    )
  })

  it('every RUST_STEAMLAUNCH_ call in src and meta is a rust-shim row, and every rust-shim row holds one', () => {
    expect(launchCallProblems(allWalk.files, SCHEDULE)).toEqual({
      unscheduled: [],
      orphaned: []
    })
  })

  // D-04 (90.2-21): the bridge and bottle TS takes a SteamGameHandle, so the router can hand it one and games.ts can go.
  it('anti-vacuity: the games.ts import gate covers bridge/ and every listed bridge and bottle module', () => {
    const gated = gamesImportGated(allWalk.files).map((f) => f.path)
    assertAtOrAboveFloor(
      'steamLaunchShimSchedule bridge/ files',
      gated.filter((p) => p.startsWith(`${BRIDGE_DIR}/`)).length,
      BRIDGE_FILES_FLOOR
    )
    expect(BRIDGE_AND_BOTTLE_MODULES.filter((m) => !gated.includes(m))).toEqual(
      []
    )
  })

  it('no bridge or bottle module imports games.ts', () => {
    expect(gamesImportProblems(allWalk.files)).toEqual([])
  })

  // D-04 (90.2-24, T-90.2-56): the router stays a router, and each bridge branch it calls is scheduled.
  it('the router imports only shims, member reads, bridge and bottle modules and the allowed utils, holds no loop, try, new Map/Set or module-level let, and makes at most one Rust call per member (stop: two)', () => {
    expect(routerGateProblems(ROUTER, ROUTER_SOURCE)).toEqual([])
  })

  it('anti-vacuity: the router gate read the router class and its routed members', () => {
    const sf = ts.createSourceFile(
      ROUTER,
      ROUTER_SOURCE,
      ts.ScriptTarget.Latest,
      true
    )
    const names = routerMembers(sf).map((m) => m.name)
    for (const member of [
      'launch',
      'launchWithoutSteam',
      'install',
      'update',
      'uninstall',
      'stop',
      'getDirectLaunchVerdict'
    ])
      expect(names).toContain(member)
  })

  it('every bridge or bottle branch the router calls is a ROUTER_BRANCHES row in 95..97, matching its schedule row', () => {
    expect(
      routerBranchProblems(ROUTER, ROUTER_SOURCE, ROUTER_BRANCHES, SCHEDULE)
    ).toEqual([])
  })
})

describe('steamLaunchShimSchedule detector (planted fixtures)', () => {
  const row = (over: Partial<ScheduleRow> = {}): ScheduleRow => ({
    shape: 'relocated',
    name: 'f',
    file: `${BRIDGE_DIR}/f.ts`,
    from: `${STEAM_DIR}/gameLaunch.ts`,
    why: 'moved',
    usedBy: [`${STEAM_DIR}/user.ts`],
    deletedBy: 96,
    ...over
  })

  it('an empty schedule fails with one problem and a one-row schedule passes', () => {
    expect(scheduleProblems([])).toHaveLength(1)
    expect(scheduleProblems([row()])).toEqual([])
  })

  it('a type row is found among the type exports, not the values', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-launch-shim-schedule-'))
    const typeRow = row({ shape: 'type', name: 'H' })
    try {
      mkdirSync(join(dir, BRIDGE_DIR), { recursive: true })
      writeFileSync(join(dir, BRIDGE_DIR, 'f.ts'), 'export const H = 1\n')
      expect(existenceProblems(typeRow, dir)).toHaveLength(1)
      writeFileSync(join(dir, BRIDGE_DIR, 'f.ts'), 'interface H { a: 1 }\n')
      expect(existenceProblems(typeRow, dir)).toHaveLength(1)
      writeFileSync(
        join(dir, BRIDGE_DIR, 'f.ts'),
        'export interface H { a: 1 }\n'
      )
      expect(existenceProblems(typeRow, dir)).toEqual([])
      writeFileSync(join(dir, BRIDGE_DIR, 'f.ts'), 'export type H = 1\n')
      expect(existenceProblems(typeRow, dir)).toEqual([])
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('a missing file, a missing export and a present export are told apart', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-launch-shim-schedule-'))
    try {
      expect(existenceProblems(row(), dir)).toHaveLength(1)
      mkdirSync(join(dir, BRIDGE_DIR), { recursive: true })
      writeFileSync(join(dir, BRIDGE_DIR, 'f.ts'), 'export function g() {}\n')
      expect(existenceProblems(row(), dir)).toHaveLength(1)
      writeFileSync(
        join(dir, BRIDGE_DIR, 'f.ts'),
        'export async function f() {}\n'
      )
      expect(existenceProblems(row(), dir)).toEqual([])
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('an export of a scheduled file with no row fails with one problem', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-launch-shim-schedule-'))
    try {
      mkdirSync(join(dir, BRIDGE_DIR), { recursive: true })
      writeFileSync(
        join(dir, BRIDGE_DIR, 'f.ts'),
        'export function f() {}\nexport const g = 1\n'
      )
      expect(unscheduledExports([row()], dir)).toEqual([
        `${BRIDGE_DIR}/f.ts#g: no row`
      ])
      expect(unscheduledExports([row(), row({ name: 'g' })], dir)).toEqual([])
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('a row with no from, from equal to its file, or no why fails', () => {
    expect(relocatedProblems(row())).toEqual([])
    expect(relocatedProblems(row({ from: '' }))).toHaveLength(1)
    expect(relocatedProblems(row({ from: `${BRIDGE_DIR}/f.ts` }))).toHaveLength(
      1
    )
    expect(relocatedProblems(row({ why: '' }))).toHaveLength(1)
  })

  it('usedBy must equal the files that name the export: a missing, an extra and an empty usedBy each fail', () => {
    const files = [
      planted(`${BRIDGE_DIR}/f.ts`, 'export function f() {}'),
      planted(`${STEAM_DIR}/user.ts`, 'f(deps)'),
      planted(`${STEAM_DIR}/other.ts`, 'const ff = 1')
    ]
    expect(usedByProblems(files, row())).toEqual([])
    expect(
      usedByProblems(
        [...files, planted(`${STEAM_DIR}/second.ts`, 'f()')],
        row()
      )
    ).toHaveLength(1)
    expect(
      usedByProblems(files, row({ usedBy: [`${STEAM_DIR}/other.ts`] }))
    ).toHaveLength(1)
    expect(usedByProblems(files, row({ usedBy: [] }))).toHaveLength(1)
  })

  it('the games.ts import gate names a gated importer, a type import included, and ignores the rest', () => {
    const files = [
      planted(`${BRIDGE_DIR}/a.ts`, "import type SteamGame from '../games'"),
      planted(`${BRIDGE_DIR}/drm/b.ts`, "import SteamGame from '../../games'"),
      planted(
        `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
        "import type G from './games'"
      ),
      planted(`${STEAM_DIR}/library/index.ts`, "import G from '../games'"),
      planted(
        `${BRIDGE_DIR}/c.ts`,
        "import type { SteamGameHandle } from '../router/steamGameHandle'"
      )
    ]
    expect(gamesImportProblems(files)).toEqual([
      `${BRIDGE_DIR}/a.ts imports games.ts; take a SteamGameHandle instead`,
      `${BRIDGE_DIR}/drm/b.ts imports games.ts; take a SteamGameHandle instead`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts imports games.ts; take a SteamGameHandle instead`
    ])
  })

  it('a shim or reply row with a from, a rust-shim row with no channel, and a channel on another row each fail', () => {
    const shim = row({
      shape: 'rust-shim',
      from: undefined,
      channel: 'RUST_STEAMLAUNCH_PLAY'
    })
    expect(relocatedProblems(shim)).toEqual([])
    expect(
      relocatedProblems({ ...shim, from: `${STEAM_DIR}/games.ts` })
    ).toHaveLength(1)
    expect(relocatedProblems({ ...shim, channel: undefined })).toHaveLength(1)
    expect(
      relocatedProblems(row({ channel: 'RUST_STEAMLAUNCH_PLAY' }))
    ).toHaveLength(1)
  })

  it('a wiredIn row must have an empty usedBy and be named by no file', () => {
    const files = [
      planted(`${BRIDGE_DIR}/f.ts`, 'export function f() {}'),
      planted(`${STEAM_DIR}/other.ts`, 'const ff = 1')
    ]
    const wired = row({ usedBy: [], wiredIn: '90.2-24' })
    expect(usedByProblems(files, wired)).toEqual([])
    expect(
      usedByProblems([...files, planted(`${STEAM_DIR}/user.ts`, 'f()')], wired)
    ).toHaveLength(1)
    expect(
      usedByProblems(files, { ...wired, usedBy: [`${STEAM_DIR}/user.ts`] })
    ).toHaveLength(1)
  })

  it('a testSeam row must have an empty usedBy and be named by no other file', () => {
    const files = [
      planted(`${BRIDGE_DIR}/f.ts`, 'export function f() {}'),
      planted(`${STEAM_DIR}/other.ts`, 'const ff = 1')
    ]
    const seam = row({ usedBy: [], testSeam: true })
    expect(usedByProblems(files, seam)).toEqual([])
    expect(
      usedByProblems([...files, planted(`${STEAM_DIR}/user.ts`, 'f()')], seam)
    ).toHaveLength(1)
    expect(
      usedByProblems(files, { ...seam, usedBy: [`${STEAM_DIR}/user.ts`] })
    ).toHaveLength(1)
  })

  it('the shim shape check passes one call and one parse on the row channel, and fails each other shape', () => {
    const shim = row({
      shape: 'rust-shim',
      name: 'steamlaunchX',
      from: undefined,
      channel: 'RUST_STEAMLAUNCH_X'
    })
    const body = (inner: string): string =>
      `export async function steamlaunchX(rust: R, appId: string) {\n${inner}\n}\n`
    expect(
      shimShapeProblems(
        shim,
        body(
          'return parseX(await rust.requestRustInvoke(RUST_STEAMLAUNCH_X, [{ appId }]))'
        )
      )
    ).toEqual([])
    for (const bad of [
      // the wrong channel
      'return parseX(await rust.requestRustInvoke(RUST_STEAMLAUNCH_Y, [{ appId }]))',
      // a statement before the return
      'const a = appId\nreturn parseX(await rust.requestRustInvoke(RUST_STEAMLAUNCH_X, [{ appId }]))',
      // no parse: the raw reply returned
      'return rust.requestRustInvoke(RUST_STEAMLAUNCH_X, [{ appId }])',
      // a default substituted around the parse
      'return parseX(await rust.requestRustInvoke(RUST_STEAMLAUNCH_X, [{ appId }]).catch(() => null))',
      // a second call
      'return parseX(await rust.requestRustInvoke(RUST_STEAMLAUNCH_X, [{ appId: parseY(appId) }]))'
    ]) {
      expect(shimShapeProblems(shim, body(bad))).toHaveLength(1)
    }
    expect(
      shimShapeProblems(shim, 'export const steamlaunchX = 1\n')
    ).toHaveLength(1)
  })

  it('a RUST_STEAMLAUNCH_ call outside a rust-shim row, and a row with no call, are each named', () => {
    const shim = row({
      shape: 'rust-shim',
      name: 'steamlaunchX',
      file: LAUNCH_SHIMS,
      from: undefined,
      channel: 'RUST_STEAMLAUNCH_X'
    })
    const call =
      'export async function steamlaunchX(rust) { return parseX(await rust.requestRustInvoke(RUST_STEAMLAUNCH_X, [])) }'
    expect(launchCallProblems([planted(LAUNCH_SHIMS, call)], [shim])).toEqual({
      unscheduled: [],
      orphaned: []
    })
    expect(
      launchCallProblems(
        [
          planted(LAUNCH_SHIMS, call),
          planted(
            `${STEAM_DIR}/router.ts`,
            'async function go(rust) { await rust.requestRustInvoke(RUST_STEAMLAUNCH_X, []) }'
          )
        ],
        [shim]
      ).unscheduled
    ).toEqual([`${STEAM_DIR}/router.ts#go -> RUST_STEAMLAUNCH_X`])
    expect(launchCallProblems([], [shim]).orphaned).toEqual([
      `${LAUNCH_SHIMS}#steamlaunchX -> RUST_STEAMLAUNCH_X`
    ])
  })

  describe('the D-04 router gate', () => {
    const header = [
      "import { steamlaunchStop, steamlaunchInstall } from '../session/launchShims'",
      "import { stopBridgeSession } from '../bridge/bridgeStopProbe'",
      "import type { InstallArgs } from 'common/types'"
    ].join('\n')
    const routerOf = (body: string, preamble = ''): string =>
      `${header}\n${preamble}\nexport class R {\n${body}\n}\n`
    const clean = routerOf(
      [
        '  async install(args: InstallArgs) { const a = await steamlaunchInstall(this.deps, this.appId, args); return a }',
        "  async stop() { const b = await steamlaunchStop(this.deps, this.appId, 'before-bridge'); if (b.stopped !== null) return",
        '    if (await stopBridgeSession(this)) return',
        "    await steamlaunchStop(this.deps, this.appId, 'after-bridge') }"
      ].join('\n')
    )

    it('a thin router passes, with two Rust calls in stop', () => {
      expect(routerGateProblems(ROUTER, clean)).toEqual([])
    })

    // The mutation check the plan names: a planted try in a member is flagged, by member.
    it('a planted try is flagged, naming its member', () => {
      const planted = clean.replace(
        'const a = await steamlaunchInstall(this.deps, this.appId, args); return a',
        'try { return await steamlaunchInstall(this.deps, this.appId, args) } catch { return null }'
      )
      expect(planted).not.toBe(clean)
      expect(routerGateProblems(ROUTER, planted)).toEqual(['install: a try'])
    })

    it('a loop, new Map, new Set and a module-level let are each flagged', () => {
      expect(
        routerGateProblems(
          ROUTER,
          routerOf(
            '  update() { for (const x of [1]) void x; return new Set([new Map()]) }',
            'let cache = 0'
          )
        )
      ).toEqual([
        'module level: a let or var',
        'update: a loop',
        'update: new Set',
        'update: new Map'
      ])
    })

    it('a second Rust call outside stop is flagged; a value from a disallowed module is flagged; a type import is not', () => {
      expect(
        routerGateProblems(
          ROUTER,
          routerOf(
            '  async install(args: InstallArgs) { await steamlaunchInstall(this.deps, this.appId, args); return steamlaunchInstall(this.deps, this.appId, args) }'
          )
        )
      ).toEqual(['install: 2 Rust calls, more than 1'])
      expect(
        routerGateProblems(
          ROUTER,
          routerOf(
            '',
            "import SteamGame from '../games'\nimport type { Game } from 'common/types/game_manager'"
          )
        )
      ).toEqual([
        `import SteamGame from ${STEAM_DIR}/games: not a shim, member read, bridge or bottle module, or allowed util`
      ])
    })

    it('a bridge branch with no ROUTER_BRANCHES row, a row the router does not call, and a deletedBy off its schedule row are each named', () => {
      const branch: RouterBranch = {
        name: 'stopBridgeSession',
        file: `${BRIDGE_DIR}/bridgeStopProbe.ts`,
        deletedBy: 96
      }
      expect(routerBranchProblems(ROUTER, clean, [branch], [])).toEqual([])
      expect(routerBranchProblems(ROUTER, clean, [], [])).toEqual([
        `${BRIDGE_DIR}/bridgeStopProbe.ts#stopBridgeSession: a bridge or bottle branch with no ROUTER_BRANCHES row`
      ])
      expect(
        routerBranchProblems(
          ROUTER,
          clean,
          [branch, { ...branch, name: 'gone' }],
          []
        )
      ).toEqual([
        `${BRIDGE_DIR}/bridgeStopProbe.ts#gone: a ROUTER_BRANCHES row the router does not call`
      ])
      expect(
        routerBranchProblems(
          ROUTER,
          clean,
          [branch],
          [
            row({
              name: 'stopBridgeSession',
              file: `${BRIDGE_DIR}/bridgeStopProbe.ts`,
              deletedBy: 97
            })
          ]
        )
      ).toEqual([
        `${BRIDGE_DIR}/bridgeStopProbe.ts#stopBridgeSession: branch deletedBy 96 but its schedule row says 97`
      ])
    })
  })

  it('deletedBy accepts 90..99 and declared phases, and refuses the rest', () => {
    const allowed = allowedDeletedBy(
      '### Phase 90.2: Launch\n### Phase 101: Verify\n### Phase 89.1: Old\n'
    )
    expect(
      deletedByProblems(
        [row({ deletedBy: 96 }), row({ deletedBy: 90.2 })],
        allowed
      )
    ).toEqual([])
    expect(deletedByProblems([row({ deletedBy: 101 })], allowed)).toEqual([])
    for (const bad of [89, 89.1, 90.3, 100, 102]) {
      expect(
        deletedByProblems([row({ deletedBy: bad })], allowed)
      ).toHaveLength(1)
    }
  })
})
