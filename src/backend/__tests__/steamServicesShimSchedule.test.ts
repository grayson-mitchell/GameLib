/**
 * The Phase 90 survivor schedule (90-03, P-01): from Phase 90 the Steam session, sign-in, token store, anonymous client
 * and configure gate are Rust's (`gamelib-steamsvc`), and the TS that stays under `src/backend/storeManagers/steam/session/`
 * is the thin shim layer later-phase TS (90.1 depot and install, 90.2 launch and adoption, 95 to 97 bridge) calls until
 * its own slice ports. This test lists every such survivor with the phase that deletes it, so a survivor cannot exist
 * unscheduled and cannot outlive its row. It is `steamLibShimSchedule.test.ts`'s shape (89-15), pointed at the session
 * directory and the `RUST_STEAMSVC_*` channels.
 *
 * Amended 90.1-03 (D-23): the 90.1 survivors (install, update, uninstall and the depot path) reach Rust through scheduled
 * shims in the same session directory on the `RUST_STEAMINSTALL_*` channels, so this one schedule covers both prefixes and
 * stays the single both-direction gate over the directory (no second schedule competes for it).
 *
 * Amended 90.2-23 (D-23): the two steamlaunch files in the directory (`launchShims.ts`, `launchReplies.ts`) are gated by
 * `steamLaunchShimSchedule.test.ts` instead, on the `RUST_STEAMLAUNCH_*` prefix; discovery here skips exactly those two
 * files, so the directory is partitioned by file and still no export answers to two schedules.
 *
 * Amended 95-01: the bridge install shims (`bridgeShims.ts`) and their narrowers (`bridgeReplies.ts`) live in the
 * session directory too, on the `RUST_STEAMBRIDGE_` channel prefix (the `gamelib-steambridge` crate, Phase 95 to 97), so
 * this one schedule gates that prefix as well and stays the single both-direction gate over the directory.
 *
 * It starts with ZERO rows. Rows are added by the plan that creates the survivor, in the same commit (90-15 to 90-19);
 * until then the directory does not exist and no `RUST_STEAMSVC_*` call exists, so the discovery test passes because
 * there is nothing to discover. The planted fixtures below keep each detector proven rather than vacuous (82 D-05), so an
 * empty schedule cannot hide a detector that has stopped detecting.
 *
 * Shapes:
 * - shim: one returned typed `requestRustInvoke(RUST_STEAMSVC_*)` call (the 86 shape rule).
 * - listener: a `register*` helper that installs a shell-frame listener; some other non-test file must call it.
 * - survivor: TS that stays only because a later phase's TS calls it: an export, or a name that is not an export value
 *   (`member: true`: a member of an exported interface, or the interface itself), whose file and name must exist, with
 *   `why` and the `usedBy` files that name it. An export is named by exactly its `usedBy`. A member is checked only for
 *   naming: its word is shared with every other class (`getClient`, `isLoggedIn`), so each `usedBy` file must name it
 *   but others may. A survivor no file calls yet carries `wiredIn` (the plan that wires it) instead of `usedBy`, and no
 *   other file may name an export until that plan lands and drops `wiredIn` (a member's word is shared, so it is exempt).
 *   A survivor whose last caller a deletion plan removed, kept for the reason its `why` states, carries
 *   `lastCallerDeletedIn` (that plan) and an empty `usedBy` instead (90.1-26).
 * - relocated: a type or helper moved out of a file SC3 deletes by name (`from`), so its importers keep compiling
 *   until they port.
 *
 * `deletedBy` is the phase that deletes the row: an integer in 90..99, or an inserted decimal phase the roadmap declares
 * (90.1, 90.2 and others; read from the `### Phase N.M:` headings of `.planning/ROADMAP.md`), or (90.2-14, ruling 7) an
 * integer phase above 99 the roadmap declares with a `### Phase N:` heading (101, Steam Verify & Move install).
 *
 * Amended 2026-12-04 (Phase 90.2, 90.2-14, D-07): every row dated 90.2 was re-checked against its importers by a raw
 * pass (comments intact) beside `findImporters`. A row whose callers all die in 90.2 (SC4's deletion list) stays 90.2;
 * any other row takes the phase of its last surviving caller, named in its row comment. The census table is in
 * `90.2-14-SUMMARY.md`; 82-STATE-OWNERSHIP.md moved with this file in the same commits.
 *
 * Discovery, in both directions against the rows (by file and name): every exported value binding under
 * `src/backend/storeManagers/steam/session/`, and every function holding a `requestRustInvoke(RUST_STEAMSVC_*` call
 * outside that directory (and of `requestRustInvoke(RUST_STEAMINSTALL_*`, from 90.1). A `register*` helper is covered by a row in the same file naming it in `wiring`; a boot pull
 * and its bound are covered by `companions`. Survivor rows outside that directory are checked by file and name instead.
 *
 * Floor: the walk reads the non-test .ts/.tsx files under src/backend, as the steamLib schedule's does (611 when
 * measured at 86-05); the floor sits under that so later deletions cannot trip it. Never lower it.
 *
 * 96-26 (2026-12-10): rows still scheduled for 96 moved to 96.4, the 96 family's final-deletion sub-phase
 * (D-05), as an upper bound; 96.1 to 96.3 pull a row forward when they delete it (the ROADMAP split rule).
 *
 * 96.4-05 (2026-12-12): the remaining 96.4 rows re-dated by last caller (D-964-01): install, maintenance and bottle-provision
 * rows 98, launch-head rows 97; no row is dated 96.4.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  checkShimShape,
  findExportedValues,
  findRustCalls,
  REPO_ROOT,
  walkStripped
} from 'backend/testUtils/infoPortGate'
import type { ShimRow, StrippedFile } from 'backend/testUtils/infoPortGate'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

const BACKEND_FILES_FLOOR = 400
const STEAM_DIR = 'src/backend/storeManagers/steam'
const SESSION_DIR = `${STEAM_DIR}/session`
/** Directories whose exported values and typed Rust calls are discovered as schedule rows. */
const SHIM_DIRS = [SESSION_DIR] as const
/** 90.1-03 (D-23): the steaminstall shims live in the session directory too, so this schedule gates both prefixes. */
const CHANNEL_PREFIXES = [
  'RUST_STEAMSVC_',
  'RUST_STEAMINSTALL_',
  'RUST_STEAMBRIDGE_'
] as const
/**
 * 90.2-23 (D-23): the steamlaunch shims and their parsers live in the session directory too, but on their own channel
 * prefix (`RUST_STEAMLAUNCH_`) and with their own shape (one call and one strict parse), so their rows are in
 * `steamLaunchShimSchedule.test.ts`, which gates these two files both ways. The directory is partitioned by file: no
 * export is gated by both schedules, and none by neither.
 */
const LAUNCH_SCHEDULE_FILES: ReadonlySet<string> = new Set([
  `${SESSION_DIR}/launchShims.ts`,
  `${SESSION_DIR}/launchReplies.ts`
])

type Shape = 'shim' | 'listener' | 'survivor' | 'relocated'

interface ScheduleRow {
  shape: Shape
  /** The exported name (a function, or a const or class); for a member survivor, the member's name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  /** Shims: the `RUST_STEAMSVC_*`, `RUST_STEAMINSTALL_*` or `RUST_STEAMBRIDGE_*` constant its one typed call sends. */
  channel?: string
  /** `register*` helpers in `file` that only install this row's listeners; covered by being named here. */
  wiring?: readonly string[]
  /** Other exports of `file` that belong to this row (a boot pull and its bound, the stop beside a start). */
  companions?: readonly string[]
  /** A survivor that is a member of an exported interface, not an export of its own. */
  member?: boolean
  /** Why it survives, for a survivor or a relocated row. */
  why?: string
  /** Survivors: the repo-relative non-test files (other than `file`) that name this export, exactly (a member: each names it). */
  usedBy?: readonly string[]
  /** Survivors no file calls yet: the plan that wires it. `usedBy` stays empty, and no file names an export, until that plan drops this. */
  wiredIn?: string
  /**
   * Survivors whose last production caller was deleted (the plan that deleted it) but that stay for a reason `why` states
   * until `deletedBy`. `usedBy` stays empty, and no file names an export (a member's word is shared, so it is exempt).
   */
  lastCallerDeletedIn?: string
  /** Relocated: the repo-relative file SC3 deletes that the type or helper moved out of. */
  from?: string
  /** The phase that deletes this row: an integer in 90..99, or an inserted decimal or later integer phase the roadmap declares. */
  deletedBy: number
}

/**
 * Rows are added by the plan that creates the survivor, in the same commit (90-15 to 90-19). Each row needs its file,
 * name, shape and `deletedBy`; shims a channel; survivors a `why` and `usedBy`; relocated rows a `from`.
 */
const SCHEDULE: readonly ScheduleRow[] = [
  {
    shape: 'listener',
    name: 'registerSteamSignInChangedListener',
    file: `${SESSION_DIR}/signInFrames.ts`,
    why: "the sign-in-probe-state row flips at 92.3 (82 table, amended 2026-12-15 at 92.2-01): the Rust sign-in changes reach the TS probe state through one ordered frame until the TS probe pass is deleted. Its only work besides the Steam session shim's own `dropLeases` is the TS sign-in outcomes and the epoch fence, so 92.3 deletes it (the `dropLeases` half moves with it or into the Steam session shim then)",
    deletedBy: 92.3
  },
  // 90.1-20 (Headline 4, Pitfall 1): a Rust install's progress reaches the TS stall watchdog's bus.
  {
    shape: 'listener',
    name: 'registerSteamInstallProgressListener',
    file: `${SESSION_DIR}/installProgressFrames.ts`,
    why: "the download manager's stall watchdog (withStallTimeout) stays TS until 93; a Rust install's progress reaches its bus through one ordered frame until then",
    deletedBy: 93
  },
  // 90.1-21 (D-23, D-07): the steaminstall shim layer. Each deletedBy is the phase of the row's LAST TS caller, from the
  // 90.1-03 census; `usedBy` on a shim row names the intended callers (not checked, only a survivor's is).
  // 96.4-03: `steaminstallInstall` is deleted (no caller since 96.3-17, whose `installDepotDownload` was its last); its channel
  // (`steaminstall_install`) retired in 96.4-06.
  {
    shape: 'shim',
    name: 'steaminstallCancel',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_CANCEL',
    why: "cancels the app's install run and its tracked ops. installFlight.ts's abort listener sends it fire-and-forget (90.1-22) for the queue and, through runJoinedInstallFlight, the bridge install (95.2-15); the bridge's abort listeners (bridgeMaintenanceDriver.ts, 95.3; bridge/originalRestore.ts, 97) send it for the verify and the select-files restore (90.1-23); the update's abort listener is installFlight.ts's, through runJoinedInstallFlight (95.3-17 deleted updateBridge.ts). The shared-redist download's abort listener left with the TS runner (95.1-18): the Rust runner reaches this registry through track_op. originalRestore.ts (imported only by the DRM files, 97) is now the last caller, so it is deleted in 97, not the census's 95 (D-07)",
    usedBy: [
      // 95.3-14: the maintenance driver's verify sends it on abort (95.3-16 deleted verifyBridge.ts, whose listener it
      // replaced; the update's abort listener is installFlight.ts's, through runJoinedInstallFlight; 95.3-17 deleted
      // updateBridge.ts).
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
      `${STEAM_DIR}/installFlight.ts`,
      `${STEAM_DIR}/bridge/originalRestore.ts`,
      // 90.1-25: moveNative.ts's abort listener ends a MoveApp helper wait (90.2, before 97).
      `${STEAM_DIR}/moveNative.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'parseInstallReply',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: 'narrows steaminstall_install and steaminstall_handoff to { result, handoff? }, failing closed to the generic install error; the bridge install driver (95.2-15) reads it for the install error a refused op answers',
    // 96.3-17: installFlight.ts no longer reads it (installDepotDownload is deleted); the two drivers and the bridge reply
    // narrowing are its readers.
    usedBy: [
      `${STEAM_DIR}/bridgeInstallDriver.ts`,
      // 95.3-14: the maintenance driver reads it for the install error a refused update answers.
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
      `${SESSION_DIR}/bridgeReplies.ts`
    ],
    // 95-04 (D-06): 95 -> 96. The raw importer pass finds the bridge drivers the live importers (96).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts, bridgeMaintenanceDriver.ts and session/bridgeReplies.ts, the install and maintenance drivers' reply narrowing.
    deletedBy: 98
  },
  // 90.1-21 Task 2: the other 21 shims. 90.2 was the phase of the interim route shells (installRouteShell.ts,
  // uninstallRouteShell.ts) and of games.ts, gameLaunch.ts and steamLaunchedDeps.ts: 90.2-25 deleted them, and with them
  // the five shims only they called (handoff, resume, update-native, uninstall-native, read-acf-installdir).

  {
    shape: 'shim',
    name: 'steaminstallDeleteCancelled',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_DELETE_CANCELLED',
    why: "deletes a cancelled download's partial install (S1); the download queue (downloadmanager/downloadqueue.ts) is the one caller and ports in 93",
    usedBy: ['src/backend/downloadmanager/downloadqueue.ts'],
    deletedBy: 93
  },
  {
    shape: 'shim',
    name: 'steaminstallQueueHeadInstalled',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED',
    why: 'whether the queue head is already a current full install (S2); the download queue (downloadmanager/downloadqueue.ts) is the one caller and ports in 93',
    usedBy: ['src/backend/downloadmanager/downloadqueue.ts'],
    deletedBy: 93
  },
  {
    shape: 'shim',
    name: 'steaminstallDetectUpdates',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_DETECT_UPDATES',
    why: 'one update-detection pass (S3); the Steam library manager (library/index.ts) is the one caller and ports with the manager class in 98',
    usedBy: [`${STEAM_DIR}/library/index.ts`],
    deletedBy: 98
  },

  {
    shape: 'shim',
    name: 'steaminstallUpdatePromptPlan',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN',
    why: "the pre-launch update prompt's decision (S18, user ruling 2); the TS half that keeps the dialog and the queue add is bridge/bridgeLaunchUpdateGate.ts (moved from launchUpdateGate.ts by 90.2-16, ruling 8), the bridge launch branch's one-caller helper",
    usedBy: [`${STEAM_DIR}/bridge/bridgeLaunchUpdateGate.ts`],
    // 90.2-14 (ruling 8, D-07): 90.2 -> 96. gameLaunch.ts dies in 90.2, but its bridge launch branch keeps the TS dialog:
    // gateBridgeLaunchOnUpdate fronts launchBridgeGame, and 90.2-16 lifts that branch into bridge/bridgeLaunchRoute.ts (97.3-02: prepareBridgeLaunch, in bridgeLaunchUpdateGate.ts, now calls it before steamlaunch_play)
    // (96), the surviving caller. The native route never prompts (golden launch--native-update-pending-no-prompt).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchUpdateGate.ts, the launch head's update gate (imported by bridgeLaunchRoute.ts).
    // 97-11 (D-14, 2026-12-13): 97 -> 93. The update gate stays a TS pre-step in the 98 router, run when steamlaunch_launch_route
    // answers a bridge route and before steamlaunch_play; it needs the TS download queue (93) and Rust never calls TS (95 D-03).
    deletedBy: 93
  },
  {
    shape: 'shim',
    name: 'steaminstallUpdatePromptAnswer',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER',
    why: "records the update prompt's answer (S18, user ruling 2); bridge/bridgeLaunchUpdateGate.ts (the bridge launch branch's helper, 90.2-16) is the one caller",
    usedBy: [`${STEAM_DIR}/bridge/bridgeLaunchUpdateGate.ts`],
    // 90.2-14 (ruling 8, D-07): 90.2 -> 96, with steaminstallUpdatePromptPlan: the bridge launch branch
    // (bridge/bridgeLaunchRoute.ts after 90.2-16, 96) keeps the dialog and records its answer.
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchUpdateGate.ts, the launch head's update gate (imported by bridgeLaunchRoute.ts).
    // 97-11 (D-14, 2026-12-13): 97 -> 93. The update gate stays a TS pre-step in the 98 router, run when steamlaunch_launch_route
    // answers a bridge route and before steamlaunch_play; it needs the TS download queue (93) and Rust never calls TS (95 D-03).
    deletedBy: 93
  },

  {
    shape: 'shim',
    name: 'steaminstallValidate',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_VALIDATE',
    why: 'a Steam-registered verify (S19); gameMaintenance.ts (repair) is the one caller',
    usedBy: [`${STEAM_DIR}/gameMaintenance.ts`],
    // 90.2-14 (ruling 7, D-07): 90.2 -> 101. games.ts dies in 90.2, but the router's repair member calls
    // gameMaintenance.repair (90.2-24), and Phase 101 replaces that repair (ROADMAP: "replaces the moveInstall stub and
    // the bridge-DLL-only repair in steam/gameMaintenance.ts"), so gameMaintenance.ts is the surviving caller, to 101.
    deletedBy: 101
  },
  {
    shape: 'shim',
    name: 'steaminstallHelperRequest',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_HELPER_REQUEST',
    why: 'MoveApp through the helper (S22): moveNative.ts (kind move); the install kind went with the route shell (90.2-25)',
    usedBy: [`${STEAM_DIR}/moveNative.ts`],
    // 90.2-14 (ruling 7, D-07): 90.2 -> 101. The install kind dies with the route shell (the adoption tail is Rust's,
    // 90.2-13); the move kind survives in moveNative.ts, which the router's moveInstall reaches through gameMaintenance.ts
    // (90.2-24) until Phase 101 (Steam Verify & Move install) replaces it. The window now admits 101.
    deletedBy: 101
  },
  {
    shape: 'shim',
    name: 'steaminstallLibraryTargets',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_LIBRARY_TARGETS',
    // 90.2-22 (2026-12-05): the install-form channels went native (the `steamlaunch` slice), so moveNative.ts is the
    // one caller left.
    why: 'the registered Steam libraries (S21, S23): moveNative.ts reads them',
    usedBy: [`${STEAM_DIR}/moveNative.ts`],
    // 90.2-14 (ruling 7, D-07): 90.2 -> 101. listSteamLibraryTargets goes native in 90.2-22; moveNative.ts survives to
    // Phase 101 (Steam Verify & Move install), so it is the last caller.
    deletedBy: 101
  },
  // 2026-12-10 (95.3-18): the five shim rows for the bridge depot download, verify, update estimate, update context and
  // installed-depot read are deleted with their shims, and the four narrower rows with theirs (95.3-16 and 95.3-17 removed
  // the last callers; the channels retire in 95.3-20).
  {
    shape: 'shim',
    name: 'steaminstallSelectFiles',
    file: `${SESSION_DIR}/installShims.ts`,
    channel: 'RUST_STEAMINSTALL_SELECT_FILES',
    why: "the original-file restore's selected-file download (S12); bridge/originalRestore.ts is the one caller, imported only by the DRM files (97, 90.1-03 difference 2)",
    usedBy: [`${STEAM_DIR}/bridge/originalRestore.ts`],
    deletedBy: 97
  },
  // 90.1-21 Task 2: the reply narrowers. Each deletedBy is its shims' latest; `wiredIn` names the plan that wires the
  // first caller, which then drops `wiredIn` for `usedBy`.

  {
    shape: 'survivor',
    name: 'parseBooleanReply',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: "narrows steaminstall_queue_head_installed (the download queue, 93) and steaminstall_cancel (SteamGame.stop() and the bridge install's cancel, 95) to a boolean; anything but true is false",
    // 90.1-25: wired by the download queue's head check. The cancel is sent fire-and-forget (installFlight.ts) and
    // narrows nothing yet.
    usedBy: ['src/backend/downloadmanager/downloadqueue.ts'],
    // 95-04 (D-06): 95 -> 93. The raw importer pass finds downloadqueue.ts (93) the one importer and no 95-family file calls it; D-06 says 93 or the 95 family, whichever lands later, and 93 does (the cancel is sent fire-and-forget and narrows nothing).
    deletedBy: 93
  },
  {
    shape: 'survivor',
    name: 'parseCancelDeleteReply',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: 'narrows steaminstall_delete_cancelled, failing closed to a refusal that keeps every file; the download queue (93) reads it',
    usedBy: ['src/backend/downloadmanager/downloadqueue.ts'],
    deletedBy: 93
  },
  {
    shape: 'survivor',
    name: 'parseUpdateStates',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: 'narrows steaminstall_detect_updates to SteamUpdateState[], failing closed to none; the Steam library manager (library/index.ts, 98) reads it',
    usedBy: [`${STEAM_DIR}/library/index.ts`],
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseUpdatePromptPlan',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: "narrows steaminstall_update_prompt_plan's closed kinds, failing to launch (the gate's no-update answer); bridge/bridgeLaunchUpdateGate.ts (the bridge launch branch's helper, 90.2-16) reads it",
    usedBy: [`${STEAM_DIR}/bridge/bridgeLaunchUpdateGate.ts`],
    // 90.2-14 (ruling 8, D-07): 90.2 -> 96, with its shim: the bridge launch branch (bridge/bridgeLaunchRoute.ts, 96).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchUpdateGate.ts, the launch head's update gate.
    // 97-11 (D-14, 2026-12-13): 97 -> 93. The update gate stays a TS pre-step in the 98 router, run when steamlaunch_launch_route
    // answers a bridge route and before steamlaunch_play; it needs the TS download queue (93) and Rust never calls TS (95 D-03).
    deletedBy: 93
  },
  {
    shape: 'survivor',
    name: 'parseUpdatePromptAnswer',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: "narrows steaminstall_update_prompt_answer to launch or queue-update; bridge/bridgeLaunchUpdateGate.ts (the bridge launch branch's helper, 90.2-16) reads it",
    usedBy: [`${STEAM_DIR}/bridge/bridgeLaunchUpdateGate.ts`],
    // 90.2-14 (ruling 8, D-07): 90.2 -> 96, with its shim: the bridge launch branch (bridge/bridgeLaunchRoute.ts, 96).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchUpdateGate.ts, the launch head's update gate.
    // 97-11 (D-14, 2026-12-13): 97 -> 93. The update gate stays a TS pre-step in the 98 router, run when steamlaunch_launch_route
    // answers a bridge route and before steamlaunch_play; it needs the TS download queue (93) and Rust never calls TS (95 D-03).
    deletedBy: 93
  },
  {
    shape: 'survivor',
    name: 'parseExecReply',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: 'narrows steaminstall_validate (gameMaintenance.ts, 90.1-25) to an ExecResult, failing closed to failed; its other reader, the uninstall route shell, went in 90.2-25',
    // 90.1-25: gameMaintenance.ts narrows a validate reply and lets Rust's rejection propagate.
    usedBy: [`${STEAM_DIR}/gameMaintenance.ts`],
    // 90.2-14 (ruling 7, D-07, STM-02-p3c): 90.2 -> 101. uninstallRouteShell.ts dies in 90.2; gameMaintenance.ts's repair
    // survives behind the router (90.2-24) until Phase 101 replaces it, so the survivor's phase wins.
    deletedBy: 101
  },

  {
    shape: 'survivor',
    name: 'parseMoveAppOutcome',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: 'narrows a MoveApp helper request, failing to unavailable; moveNative.ts reads it',
    usedBy: [`${STEAM_DIR}/moveNative.ts`],
    // 90.2-14 (ruling 7, D-07): 90.2 -> 101, with steaminstallHelperRequest: moveNative.ts survives to Phase 101.
    deletedBy: 101
  },
  {
    shape: 'survivor',
    name: 'parseLibraryTargets',
    file: `${SESSION_DIR}/installReplies.ts`,
    // 90.2-22 (2026-12-05): the sidecar's install-form channels went native; moveNative.ts is the one reader left.
    why: 'narrows steaminstall_library_targets, whole or none; moveNative.ts reads it',
    usedBy: [`${STEAM_DIR}/moveNative.ts`],
    // 90.2-14 (ruling 7, D-07): 90.2 -> 101, with steaminstallLibraryTargets: moveNative.ts (Phase 101) is the last reader.
    deletedBy: 101
  },

  {
    shape: 'survivor',
    name: 'parseSelectFilesReply',
    file: `${SESSION_DIR}/installReplies.ts`,
    why: 'narrows steaminstall_select_files, failing to an error with no files; bridge/originalRestore.ts (97) reads it',
    usedBy: [`${STEAM_DIR}/bridge/originalRestore.ts`],
    deletedBy: 97
  },
  // 90.1-22 (user ruling 1, D-08): the TS that survives the install cut, in two scheduled files outside the session
  // directory, and the engine helper relocated out of the deleted gameInstall.ts.

  // 96.3-17: the `installDepotDownload` survivor row is gone with the function (no production file called it since
  // 96.3-13, when the bottled install moved to Rust's `install_bottle`).
  {
    shape: 'survivor',
    name: 'runJoinedInstallFlight',
    file: `${STEAM_DIR}/installFlight.ts`,
    why: 'the in-flight join (T-23-12, T-23-15, WR-03), the abort registration with its fire-and-forget steaminstall_cancel and the T-23-13 cleanup, once (D-95.2-D); the bridge install driver (95.2-15) and the bridge maintenance driver (95.3-14, the update, with reuseLiveSignal) are its callers, until 98 deletes the drivers',
    usedBy: [
      `${STEAM_DIR}/bridgeInstallDriver.ts`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`
    ],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts and bridgeMaintenanceDriver.ts, the install and maintenance drivers.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'installResultForRefusal',
    file: `${STEAM_DIR}/installFlight.ts`,
    why: 'maps a refused lease to the not-signed-in install error; the bridge install (its user-install lease, 95) calls it',
    // 90.2-25: the bridge install prescreen (bridge/bridgeInstallPrescreen.ts) lost its caller with the install route
    // shell and was deleted; Rust's route.rs prescreens.
    usedBy: [`${STEAM_DIR}/bridgeInstallDriver.ts`],
    // 95.2-14 (D-95.2-A): 95.2 -> 96. The driver keeps the sign-in lease ahead of provisioning (59-UAT G2); its last caller is bridgeInstallDriver.ts (96).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts, the install driver.
    deletedBy: 98
  },
  {
    shape: 'relocated',
    name: 'ensureBuiltInEngineForInstall',
    file: `${STEAM_DIR}/engine/pinnedEngine.ts`,
    from: `${STEAM_DIR}/gameInstallBridge.ts`,
    why: 'the built-in engine an install or launch needs, through Rust; the router (restorePinEngine) and the bridge launch engine choice call it, as does the bridge install driver until 96 deletes it',
    // 95.2-12: relocated out of gameInstallBridge.ts (95.2) beside ensurePinnedEngineThroughRust. The raw importer pass (comments intact) finds three live importers: bridgeInstallDriver.ts (96), bridge/bridgeLaunchNotices.ts (96) and router/steamRouter.ts (98, restorePinEngine). The latest of them is the router's, so the row waits for it.
    deletedBy: 98
  },
  // 90.1-24 (user ruling 1, D-08): the TS that survives the uninstall cut. gameUninstall.ts, removeAllCopies.ts and
  // nativeDelete.ts are deleted; the native terminals are Rust's (steaminstall_uninstall_native).

  // 95.3-15: the `uninstallBridgeGame` survivor row is gone with uninstallBridge.ts; the bridge uninstall is
  // `driveBridgeUninstall` (bridgeMaintenanceDriver.ts, a relocated row in steamLaunchShimSchedule.test.ts).
  // 96.3-17: uninstallBottle.ts is deleted with its `uninstallBottleGameDirectly`, `requestBottleSetupForUninstall` and
  // `removeAllSteamInstallCopies` rows (the bottled uninstall and the remove-all sweep are Rust's; no production file
  // called them since 96.3-11 and 96.3-12). `failUninstall`, the notice the bridge uninstall still sends, is now a module
  // function of bridgeMaintenanceDriver.ts (not an export, so it has no row; its one caller is `driveBridgeUninstall`,
  // whose own row in steamLaunchShimSchedule.test.ts is dated 98 after 96.4-04).
  // 96.3-18 (D-03, D-06) importer pass: `failUninstall` (bridgeMaintenanceDriver.ts:93) has one caller, `driveBridgeUninstall`
  // (bridgeMaintenanceDriver.ts:266); nothing imports it, so it carries its caller's rows' phase (the maintenance driver's,
  // 96.4 then, 98 since 96.4-04) and needs no row of its own.
  // 90-16 (P-01, D-07): the session shim layer. Each deletedBy is the phase of the row's LAST TS caller, read at HEAD.
  {
    shape: 'shim',
    name: 'steamsvcSessionAcquire',
    file: `${SESSION_DIR}/steamsvcShims.ts`,
    channel: 'RUST_STEAMSVC_SESSION_ACQUIRE',
    why: 'one lease acquire; the token never crosses (T-90-49). Last caller is the bridge install driver (bridgeInstallDriver.ts, 98); the 90.1 depot and install files leave first',
    usedBy: [`${SESSION_DIR}/sessionShim.ts`],
    // 95.2-14 (D-95.2-A): 95.2 -> 96. The driver keeps the sign-in lease ahead of provisioning (59-UAT G2); its last caller is bridgeInstallDriver.ts (96).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds session/sessionShim.ts, whose acquireAuthenticated is called by bridgeInstallDriver.ts and wired at sidecar/bootstrap.ts.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'createSteamSessionShim',
    file: `${SESSION_DIR}/sessionShim.ts`,
    why: 'builds the SteamSessionShim that ManagerDeps.steamUser holds (the sidecar boot builds it, 90-17); the bridge (95 to 97) is the last TS to hold a lease, and the shim object goes with the last of them',
    usedBy: [
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/testUtils/testSteamUser.ts'
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'SteamSessionShim',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'the interface the sidecar boot and every later-phase Steam TS types the session as (the slot name steamUser is kept, the class is gone); deleted with its factory',
    usedBy: [
      'src/backend/services/types.ts',
      'src/backend/signInProbe/pass.ts'
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'acquireAuthenticated',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'one steamsvc_session_acquire, then the lease-bound client; the bridge install driver (bridgeInstallDriver.ts, 98) is the caller',
    usedBy: [
      // 90.1-26 (2026-12-04): depot/plan.ts, depot/sharedRedist.ts and depotRust/{install,secondary,updateEstimate,verify}.ts
      // are deleted with depot/ and depotRust/. 90.2-25: the bridge install prescreen (bridge/bridgeInstallPrescreen.ts,
      // the route shell's prescreen lease) is deleted.
      `${STEAM_DIR}/bridgeInstallDriver.ts`
    ],
    // 95.2-14 (D-95.2-A): 95.2 -> 96. The driver keeps the sign-in lease ahead of provisioning (59-UAT G2); its last caller is bridgeInstallDriver.ts (96).
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts and session/sessionShim.ts (wired at sidecar/bootstrap.ts), the install driver and the boot wiring.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'getClient',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'the live client over the latest held lease (79 C1/CR-01). Its one production caller, depot/plan.ts, is deleted; the member stays because the Phase 90 lease-table goldens (session--two-leases-latest-wins, session--no-lease-unknown) replay through it, so it goes with the session shim object and createLiveLeaseClient (97)',
    usedBy: [],
    // 90.1-26 (2026-12-04): re-scheduled 90.1 -> 97. The 90.1-03 census held 90.1 because depot/ was its only caller;
    // deleting the member would retire those goldens' TS replay, which is not this phase's to do.
    lastCallerDeletedIn: '90.1-26',
    deletedBy: 97
  },
  // 90-16 Task 3: the other six shims and the rest of the SteamSessionShim members. `usedBy` on a shim row names the
  // callers 90-17 and 90-18 wire (it is not checked, only a survivor's is); until they land the callers are named in `why`.
  {
    shape: 'shim',
    name: 'steamsvcSessionAcquireOpen',
    file: `${SESSION_DIR}/steamsvcShims.ts`,
    channel: 'RUST_STEAMSVC_SESSION_ACQUIRE_OPEN',
    why: "a lease on an already-open session, never opening one. Its only TS caller is the SteamSessionShim's acquireOpenAuthenticated, which no file calls since launchTarget.ts's resolver went to Rust (95-13); it goes with the session shim (97)",
    usedBy: [`${SESSION_DIR}/sessionShim.ts`],
    deletedBy: 97
  },
  {
    shape: 'shim',
    name: 'steamsvcProbeCredential',
    file: `${SESSION_DIR}/steamsvcShims.ts`,
    channel: 'RUST_STEAMSVC_PROBE_CREDENTIAL',
    why: 'the boot sign-in probe verdict; the probe pass (signInProbe/pass.ts) owns the sign-in probe state until Phase 94',
    usedBy: [`${SESSION_DIR}/sessionShim.ts`],
    deletedBy: 94
  },
  // 90.2-26 (2026-12-05): the `steamsvcEnsureClientReady` row (deletedBy 90.1, no caller since 90.1-22) is deleted with
  // its shim and the RUST_STEAMSVC_ENSURE_CLIENT_READY channel; the gate is in steaminstall_install and steaminstall_handoff.
  {
    shape: 'shim',
    name: 'steamsvcNoteAuthTrigger',
    file: `${SESSION_DIR}/steamsvcShims.ts`,
    channel: 'RUST_STEAMSVC_NOTE_AUTH_TRIGGER',
    why: 'notes a deliberate Steam trigger (startup, game page, install, play). The one caller is the auth-trigger shim (90-18), whose noteSteamAuthTrigger the library manager calls at startup until the shell cutover (98)',
    usedBy: [`${SESSION_DIR}/authTriggerShim.ts`],
    // 90.1-03 (D-07): 90.2 -> 98 with its one caller, the noteSteamAuthTrigger member below (library/index.ts is last).
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steamsvcNoteRefreshTrigger',
    file: `${SESSION_DIR}/steamsvcShims.ts`,
    channel: 'RUST_STEAMSVC_NOTE_REFRESH_TRIGGER',
    why: 'notes the trigger a refreshLibrary dispatch implies and arms its one-shot logon grant. The one caller is the auth-trigger shim (90-18); the cross-store refreshLibrary fan-out that awaits it leaves with the shell cutover (98)',
    usedBy: [`${SESSION_DIR}/authTriggerShim.ts`],
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steamsvcRefresh',
    file: `${SESSION_DIR}/steamsvcShims.ts`,
    channel: 'RUST_STEAMSVC_REFRESH',
    why: 'one whole Steam Refresh in Rust, reached through the manager shim (P-02, wired in 90-18). The cross-store refreshLibrary fan-out is the last TS caller of the manager that calls it and leaves with the shell cutover (98)',
    usedBy: [`${SESSION_DIR}/refreshShim.ts`],
    deletedBy: 98
  },
  // 90-18 (D-10): the auth-trigger slot. The gate and the grant are Rust's; this is two calls over the steamsvc_note_* channels.
  {
    shape: 'survivor',
    name: 'createAuthTriggerShim',
    file: `${SESSION_DIR}/authTriggerShim.ts`,
    why: 'builds the steamSession.authTrigger slot (the sidecar boot and the test session build it); the cross-store refreshLibrary fan-out that awaits its noteRefreshTrigger is TS until the shell cutover (98)',
    usedBy: [
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/testUtils/testSteamSession.ts'
    ],
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'noteSteamAuthTrigger',
    file: `${SESSION_DIR}/authTriggerShim.ts`,
    member: true,
    why: 'fire-and-forget steamsvc_note_auth_trigger: the library init (startup) and the game page, install and play paths (game-page, user-install, user-play) note it; the install and play files port in 90.1 and 90.2, the library manager (startup) in the shell cutover (98)',
    // 90.2-25: gameLaunch.ts, games.ts and installRouteShell.ts are deleted (Rust notes user-play and user-install); the
    // game page's note moved with findSteamGameInfo into router/memberReads.ts (90.2-23).
    usedBy: [
      `${STEAM_DIR}/library/index.ts`,
      `${STEAM_DIR}/router/memberReads.ts`
    ],
    // 90.1-03 (D-07): 90.2 -> 98. The deciding caller is `library/index.ts` (the manager class, ported in 98), which
    // notes 'startup' at init; gameInstall.ts (90.1) and gameLaunch.ts and games.ts (90.2) leave first.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'noteRefreshTrigger',
    file: `${SESSION_DIR}/authTriggerShim.ts`,
    member: true,
    why: 'the refreshLibrary dispatch awaits it before the fan-out so its grant is armed for the Rust Refresh it triggers (Pitfall 2); the dispatch is TS until the shell cutover (98)',
    usedBy: ['src/backend/sidecar/steamFlowRegistration.ts'],
    deletedBy: 98
  },
  // 90-18 (SC1, P-02, P-03, P-04): the manager's side of a Refresh.
  {
    shape: 'survivor',
    name: 'refreshThroughRust',
    file: `${SESSION_DIR}/refreshShim.ts`,
    why: 'the cross-store refreshLibrary fan-out is TS until the shell cutover (98); P-02. SteamLibraryManager.refresh() is the one caller: the roots and in-flight set only TS can compute, one steamsvc_refresh call (the Rust Refresh runs the bridge launch-target backfill itself, 95-11)',
    usedBy: [`${STEAM_DIR}/library/index.ts`],
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'acquireOpenAuthenticated',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'one steamsvc_session_acquire_open on the SteamSessionShim; the bridge launch-exe resolver (launchTarget.ts) was its last caller and it left for Rust in 95-13, so no TS file calls it and it goes with the shim at 97',
    usedBy: [],
    // 90.1-26 (2026-12-04): depot/sharedRedist.ts, installLocation.ts and optInDlc.ts are deleted.
    lastCallerDeletedIn: '95-13',
    deletedBy: 97
  },
  // 90.1-26 (2026-12-04): the getPersistedSteamId64 member is deleted with its last callers (depot/plan.ts and
  // depotRust/{install,secondary,verify}.ts), as the 90.1-03 census scheduled.
  {
    shape: 'survivor',
    name: 'isLoggedIn',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'the config mirror isLoggedIn, read synchronously. The last callers are the sign-in probe pass, which flips at 94 (the sign-in probe state, 82 table); the Humble files that also read it were deleted by 94-30',
    usedBy: [
      'src/backend/signInProbe/pass.ts',
      `${STEAM_DIR}/library/index.ts`
    ],
    deletedBy: 94
  },
  {
    shape: 'survivor',
    name: 'probeCredentialPresence',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'the steamsvc_probe_credential shim, for the boot sign-in probe pass, which flips at 94',
    usedBy: ['src/backend/signInProbe/pass.ts'],
    deletedBy: 94
  },
  {
    shape: 'survivor',
    name: 'dropLeases',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'forgets every TS-held lease without telling Rust, for a sign-out the Rust session has already fenced; the sign-in frame listener calls it on signedOut (P-10); the lease table goes with the shim object (97), when the last TS that holds a lease does',
    usedBy: [`${SESSION_DIR}/signInFrames.ts`],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'releaseForShutdown',
    file: `${SESSION_DIR}/sessionShim.ts`,
    member: true,
    why: 'stdin EOF: drops the leases with no IPC (the shell owns the teardown). The sidecar bootstrap calls it through stdinEofRelease; it goes with the shim object (97)',
    usedBy: ['src/backend/sidecar/bootstrap.ts'],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'createAnonymousPicsSource',
    file: `${SESSION_DIR}/anonPics.ts`,
    why: 'the anonymous PICS view over steamcm_anon_product_info that ManagerDeps.anonymousClient is (the sidecar boot builds it, 90-17); its readers are the depot and metadata TS, the last of which is the bridge (97)',
    usedBy: ['src/backend/sidecar/bootstrap.ts'],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'isPublicOnlyEntry',
    file: `${SESSION_DIR}/anonPics.ts`,
    why: 'a PICS entry carrying only public data; moved here from anonymousClient.ts, deleted in 90-17 (its callers import it from anonPics.ts). The bridge direct-launch PICS read is the last reader (97)',
    usedBy: [
      // 90.2-25: the PICS launch-entry read moved out of directLaunch/directLaunchProbes.ts.
      `${STEAM_DIR}/bridge/directLaunchBridge.ts`
      // 90.1-26 (2026-12-04): installLocation.ts and optInDlc.ts are deleted. 95-13: launchTarget.ts's resolver went to Rust.
    ],
    deletedBy: 97
  },
  // 90-19 (D-08, SC3): the CM client the depot and bridge code use, relocated out of the deleted cm/ directory.
  // Each deletedBy is the phase of the row's last caller, read at HEAD.
  {
    shape: 'relocated',
    name: 'createRustCmClient',
    file: `${SESSION_DIR}/leaseClient.ts`,
    from: `${STEAM_DIR}/cm/RustCmClient.ts`,
    why: 'the lease-bound SteamCmClient over one Rust CM lease; the session shim builds one per acquire, and the bridge install (97) is the last TS to hold a lease',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'createLiveLeaseClient',
    file: `${SESSION_DIR}/leaseClient.ts`,
    from: `${STEAM_DIR}/cm/liveLeaseClient.ts`,
    why: 'the client getClient() hands out, over whichever lease is held at the call (79 C1/CR-01); goes with the session shim object (97)',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'createRustAnonClient',
    file: `${SESSION_DIR}/leaseClient.ts`,
    from: `${STEAM_DIR}/cm/RustAnonClient.ts`,
    why: 'the anonymous PICS client over steamcm_anon_product_info behind createAnonymousPicsSource; the bridge is the last reader of the anonymous view (97)',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'invokeSteamCm',
    file: `${SESSION_DIR}/leaseClient.ts`,
    from: `${STEAM_DIR}/cm/rustSteamCm.ts`,
    why: 'the one typed rustInvoke call for the CM channels; gameMetadata.ts and gameRequirements.ts call it for the store channels',
    // 90.2-14 (D-07): 90.2 -> 98. gameMetadata.ts dies with the Rust enrichment (90.2-09), but gameRequirements.ts's
    // getSteamInstallSize (steamcm_store_appdetails) survives: the download queue (downloadqueue.ts, 93) and the sidecar's
    // getSteamInstallSize channel (steamAuthFlowRegistration.ts, which Phase 98 SC4 replaces with every remaining
    // sidecar registration) call it, and 98 is the later.
    deletedBy: 98
  },
  // 90-19 (D-08, SC3): types the deleted userTypes.ts, cm/steamCmTypes.ts and tokenStore.ts still supplied. A type is not an
  // export value, so each row is a member row (the word must appear in the file). Each deletedBy is the phase of the row's
  // last caller, read at HEAD.
  {
    shape: 'relocated',
    name: 'SteamCmOpResult',
    file: `${SESSION_DIR}/steamCmTypes.ts`,
    from: `${STEAM_DIR}/cm/steamCmTypes.ts`,
    member: true,
    why: 'the wire envelope and result types of the lease-bound and anonymous CM channels; the lease client and the depot and metadata TS that read them (the bridge, 97, is last)',
    deletedBy: 97
  },
  // 90.1-03 (Research Wave 0): the content-server shape the steamcm_content_servers result and the lease client type, moved
  // out of depot/planModel.ts (90.1 deletes depot/) so nothing in session/ imports from a file this phase deletes.
  {
    shape: 'relocated',
    name: 'RawContentServer',
    file: `${SESSION_DIR}/steamCmTypes.ts`,
    from: `${STEAM_DIR}/depot/planModel.ts`,
    member: true,
    why: 'the per-server shape of the steamcm_content_servers result; the lease client types its content-server callback with it, and goes with the session shim object and the other CM result types (97)',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'AuthSessionReason',
    file: `${SESSION_DIR}/sessionTypes.ts`,
    from: `${STEAM_DIR}/userTypes.ts`,
    member: true,
    why: 'the reason a lease is acquired for; the session shim and the depot plan model name it until the bridge install (97) ports',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'AuthSessionRefusal',
    file: `${SESSION_DIR}/sessionTypes.ts`,
    from: `${STEAM_DIR}/userTypes.ts`,
    member: true,
    why: 'why an acquire was refused; the session shim and installFlight.ts (95) name it, the bridge install (97) is last',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'AcquireAuthenticatedOpts',
    file: `${SESSION_DIR}/sessionTypes.ts`,
    from: `${STEAM_DIR}/userTypes.ts`,
    member: true,
    why: 'the options of an acquire; the session shim and the shims type their parameters with it',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'AuthenticatedLease',
    file: `${SESSION_DIR}/sessionTypes.ts`,
    from: `${STEAM_DIR}/userTypes.ts`,
    member: true,
    why: 'the result of an acquire; the depot and bridge install files read it until the bridge install (97) ports',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'OpenAuthenticatedLease',
    file: `${SESSION_DIR}/sessionTypes.ts`,
    from: `${STEAM_DIR}/userTypes.ts`,
    member: true,
    why: 'the result of an acquire on an already-open session; the launch-path and DLC files read it until the bridge (97) ports',
    deletedBy: 97
  },
  {
    shape: 'relocated',
    name: 'TokenStore',
    file: 'src/backend/sidecar/tokenStoreTypes.ts',
    from: `${STEAM_DIR}/tokenStore.ts`,
    member: true,
    why: 'the secret-store contract the keyring slot store and the Humble secret stores are typed against; deleted with the Humble stores when Phase 94 ports them',
    deletedBy: 94
  },
  {
    shape: 'relocated',
    name: 'TokenReadOutcome',
    file: 'src/backend/sidecar/tokenStoreTypes.ts',
    from: `${STEAM_DIR}/tokenStore.ts`,
    member: true,
    why: 'the present, absent or unreadable outcome of a secret read, named by humble/secretStore.ts and sidecar/humbleSecretStore.ts until Phase 94',
    deletedBy: 94
  },
  {
    shape: 'relocated',
    name: 'readTokenOutcome',
    file: 'src/backend/sidecar/tokenStoreTypes.ts',
    from: `${STEAM_DIR}/tokenStore.ts`,
    member: true,
    why: 'the one helper over a store with or without readToken; the keyring slot store tests drive it, and it goes with the Humble stores (94)',
    deletedBy: 94
  },
  // 95-01: the bridge install tracer. 95-13 wired the launch-exe callers (gameBridgeLaunch.ts 96,
  // bridge/directLaunchBridge.ts 97 (bridge/bridgeUpdateFollowUps.ts left in 95.3-19 and bridgeInstallDriver.ts in 95.2-15);
  // 95-20 took uninstallBridge.ts out, its uninstall being per-game bottle removal only); the last of them is
  // bridge/directLaunchBridge.ts, which the 97 port removes.
  {
    shape: 'shim',
    name: 'steambridgeResolveLaunchExe',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE',
    why: "a bridge title's Windows launch executable, resolved in Rust (the offline stored target, anonymous PICS, an open session, then the stored target); bridge/directLaunchBridge.ts is its last caller until 97",
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/directLaunchBridge.ts and gameBridgeLaunch.ts; 97-05 ported it to `launch_exe::resolve_launch_exe`, reached through `HeadOps::resolve_launch_exe` (97-10).
    deletedBy: 97.3
  },
  {
    shape: 'survivor',
    name: 'parseResolveLaunchExeReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_resolve_launch_exe to the executable path, or undefined (no exe) on { exe: null } or any other shape; the bridge launch callers read it until 97 (the resolve of the bridge install and of the update is in-process Rust, 95.2-15 and 95.3)',
    usedBy: [
      `${STEAM_DIR}/bridge/directLaunchBridge.ts`,
      `${STEAM_DIR}/gameBridgeLaunch.ts`
    ],
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/directLaunchBridge.ts, gameBridgeLaunch.ts and its own shim file bridgeShims.ts (steambridgeResolveLaunchExe, dated 97.3 with it); 97-05 ported it to `launch_exe::resolve_launch_exe`, reached through `HeadOps::resolve_launch_exe` (97-10).
    deletedBy: 97.3
  },
  // 95-13 (SC4): the launch-exe resolver left launchTarget.ts for Rust. The working-dir read below is all that file
  // holds, and its one caller is the bridge Wine launch that 96 moves into Rust.
  {
    shape: 'survivor',
    name: 'resolveBridgeLaunchWorkingDir',
    file: `${STEAM_DIR}/bridge/launchTarget.ts`,
    why: "the directory a bridge game's process starts in, read from the stored .bridge.launchTarget the Rust resolver recorded; gameBridgeWineLaunch.ts passes it to the Wine launch until 97 ports that branch",
    usedBy: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds gameBridgeWineLaunch.ts, the launch head.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds only gameBridgeWineLaunch.ts; 97-05 ported it to `launch_exe::resolve_launch_working_dir`, reached through `HeadOps::launch_working_dir` (97-10).
    deletedBy: 97.3
  },
  // 95-10: shim placement, wired in 95-13 (SC4): its one caller is gameBridgeLaunch.ts (the bridge launch re-places the shim;
  // the install's placement is in-process Rust since 95.2-15 and the update's since 95.3), which is 96's, which moves the launch into Rust where the placement is an in-process call.
  {
    shape: 'shim',
    name: 'steambridgePlaceShim',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_PLACE_SHIM',
    why: "places GameLib's steam_api(64).dll shim next to a bridge game's exe (the guards, import scan, coverage verdict, withhold rules, copy and DRM stamp); gameBridgeLaunch.ts is its last caller until 97",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds gameBridgeLaunch.ts, the launch head.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds gameBridgeLaunch.ts; 97-10 ported its caller to `HeadOps::place_shim` behind `head::run::run`.
    deletedBy: 97.3
  },
  {
    shape: 'survivor',
    name: 'parsePlaceShimReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: "narrows steambridge_place_shim to a PlaceShimReply, or { status: 'error' } on any other shape; the launch placement caller reads it until 97 (the install's placement is in-process Rust since 95.2-15, the update's since 95.3)",
    usedBy: [`${STEAM_DIR}/gameBridgeLaunch.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds gameBridgeLaunch.ts, the launch head.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds gameBridgeLaunch.ts and its own shim file bridgeShims.ts (steambridgePlaceShim, dated 97.3 with it); 97-10 ported it to `head::run::narrow_place_reply`.
    deletedBy: 97.3
  },
  // 95.2-11: the bridge install op's two shims and their narrowers. Their one caller is the TS install driver (wired in
  // 95.2-15), which 96 deletes with the rest of the bridge install path (D-02).
  {
    shape: 'shim',
    name: 'steambridgeInstall',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_INSTALL',
    why: "runs a game's whole bridge install in Rust (the depot install, the redistributable pass, the shim placement, the DRM prefetch decision); the bridge install driver in bridgeInstallDriver.ts (95.2-15) calls it until 98 deletes the driver",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts, the install driver.
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeInstallFinish',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_INSTALL_FINISH',
    why: 'sends the owed finish of a bridge install once the TS DRM tail has run; the bridge install driver in bridgeInstallDriver.ts (95.2-15) calls it until 98 deletes the driver',
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts and bridgeMaintenanceDriver.ts, the install and maintenance drivers.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseBridgeInstallReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_install to { result, drmPrefetch }, failing closed to the generic install error with no prefetch so no DRM tail runs on a guessed reply; the bridge install driver (95.2-15) reads it until 98',
    usedBy: [`${STEAM_DIR}/bridgeInstallDriver.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts, the install driver.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseInstallFinishReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_install_finish to a boolean, true only for { sent: true }; the bridge install driver (95.2-15) and the bridge maintenance driver (95.3-14, the update) read it until 98',
    usedBy: [
      `${STEAM_DIR}/bridgeInstallDriver.ts`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`
    ],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts and bridgeMaintenanceDriver.ts, the install and maintenance drivers.
    deletedBy: 98
  },
  // 96.3-12: the remove-all-copies sweep's shim and narrower. Their one caller is the steamRemoveAllCopies handler's body
  // (sweepInstallCopies.ts), a thin facts-gathering call: a native channel cannot read the other stores' known installs, the
  // protected roots or the bottle settings, so it moves native with those gatherers in 98 (PD-06).
  {
    shape: 'shim',
    name: 'steambridgeRemoveAllCopies',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_REMOVE_ALL_COPIES',
    why: "sweeps every install copy of one Steam title in Rust (the safety pre-check, the copy removal, the app's own per-game bottle and the owner's one observation), with the removal facts and the poll roots the TS gathered; the steamRemoveAllCopies handler body in sweepInstallCopies.ts calls it until 98 moves its facts gatherer (collectKnownInstalls, protectedRootsFor) into Rust",
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseRemoveAllCopiesReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: "narrows steambridge_remove_all_copies to { removed, refused, error? } with the sweep's two error words, failing closed to a zero tally with sweep failed so an unreadable answer is never a clean sweep; the steamRemoveAllCopies handler body (sweepInstallCopies.ts) reads it until 98",
    usedBy: [`${STEAM_DIR}/sweepInstallCopies.ts`],
    deletedBy: 98
  },
  // 95.3-14: the bridge maintenance ops' shims and narrowers. Their one caller is the TS maintenance driver
  // (bridgeMaintenanceDriver.ts), wired by 95.3-15 (uninstall), 95.3-16 (verify) and 95.3-17 (update); 96 deletes the
  // driver with the rest of the bridge path (OD-A).
  {
    shape: 'shim',
    name: 'steambridgeUninstall',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_UNINSTALL',
    why: "removes a bridge game's own per-game bottle in Rust (the guarded engine removal, then the owner's uninstall observation); the bridge maintenance driver in bridgeMaintenanceDriver.ts (95.3-14) calls it until 98 deletes the driver",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts, the maintenance driver.
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeUpdate',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_UPDATE',
    why: "runs a bridge game's update in Rust (the context, the estimate, the disk check, the delta job and the shared follow-ups), with the engine settings the driver decided and whether the game runs; the bridge maintenance driver in bridgeMaintenanceDriver.ts (95.3-14) calls it until 98 deletes the driver",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts, the maintenance driver.
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeVerify',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_VERIFY',
    why: "runs a bridge game's verify in Rust (the context, the installed depots, the verify job and the follow-ups, always), with running and busy as the driver read them; the bridge maintenance driver in bridgeMaintenanceDriver.ts (95.3-14) calls it until 98 deletes the driver",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts, the maintenance driver.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseBridgeUpdateReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_update to { result, drmPrefetch }, failing closed to the generic install error with no prefetch so an unreadable answer is never a done update; the bridge maintenance driver (95.3-14) reads it until 98',
    usedBy: [`${STEAM_DIR}/bridgeMaintenanceDriver.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts, the maintenance driver.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseBridgeVerifyReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_verify to verified (with repaired and the report), cancelled or error, each with its drmPrefetch, failing closed to a fixed bad-reply error word so an unreadable answer is never a verified game; the bridge maintenance driver (95.3-14) reads it until 98',
    usedBy: [`${STEAM_DIR}/bridgeMaintenanceDriver.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts, the maintenance driver.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseBridgeUninstallReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_uninstall to removed, absent, refused (with a known reason) or error, failing closed to the generic removal error so an unreadable answer is never a removed bottle; the bridge maintenance driver (95.3-14) reads it until 98',
    usedBy: [`${STEAM_DIR}/bridgeMaintenanceDriver.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeMaintenanceDriver.ts, the maintenance driver.
    deletedBy: 98
  },
  // 96-17: the native helper's shims (D-02, D-03).
  {
    shape: 'shim',
    name: 'steambridgeHelperHosting',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_HELPER_HOSTING',
    why: "asks Rust whether any native helper hosts a bridged game, the quit dialog's bridged-session question (SC3); the sidecar's quit wiring in sidecar/bootstrap.ts is its one caller until 98 moves the quit wiring into the shell",
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseHelperHostingReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_helper_hosting to a boolean that is false only for exactly { hosting: false }, so a failed or unreadable read makes the quit dialog ask; the sidecar quit wiring reads it until 98',
    usedBy: ['src/backend/sidecar/bootstrap.ts'],
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeOtherSession',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_OTHER_SESSION',
    why: "one fresh other-session guard reading in Rust; the DRM-mode launch's check in gameBridgeLaunch.ts (otherSessionBlocksDrmLaunch) is its one caller until 97 ports the DRM-mode launch",
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds gameBridgeLaunch.ts, whose only call is the DRM arm's guard `otherSessionBlocksDrmLaunch`; the Rust answer is `helper::ops::other_session_op` (96-17), which 97.1's DrmSeam calls in the guard's place; the TS caller goes with gameBridgeLaunch.ts.
    deletedBy: 97.3
  },
  {
    shape: 'survivor',
    name: 'parseOtherSessionReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: "narrows steambridge_other_session to playing, clear or unknown, failing closed to unknown bad-reply so an unreadable reading never blocks a launch; the DRM-mode launch's check reads it until 97",
    usedBy: [`${STEAM_DIR}/gameBridgeLaunch.ts`],
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds gameBridgeLaunch.ts (the DRM arm's guard `otherSessionBlocksDrmLaunch`) and its own shim file bridgeShims.ts (steambridgeOtherSession, dated 97.3 with it); the Rust answer is `helper::ops::other_session_op` (96-17), which 97.1's DrmSeam calls in the guard's place.
    deletedBy: 97.3
  },
  {
    shape: 'shim',
    name: 'steambridgePlayHere',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_PLAY_HERE',
    why: 'the "Play here" kick of the other device\'s Steam session in Rust; the steamPlayHere registration in sidecar/steamFlowRegistration.ts is its one caller until 98 moves the registration into the shell',
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parsePlayHereReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_play_here to its ok flag, true only for { ok: true }, so a refusal or an unreadable reply leaves the dialog up; the steamPlayHere registration reads it until 98',
    usedBy: ['src/backend/sidecar/steamFlowRegistration.ts'],
    deletedBy: 98
  },
  // 96.2-12: the session ops' shims (D-03). Each carries the plan that wires its caller, and its last caller's phase.
  {
    shape: 'shim',
    name: 'steambridgeSessionPhase',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_SESSION_PHASE',
    why: "asks Rust which phase one app's bridged session is in (the registry is the one record, Pitfall 8); the handed route's guard awaits it through liveLaunchPhase (bridge/livePhase.ts) from 96.2-18 on, and since 97.1-12 (D-15) the maintenance driver's running check and the engine facts (engine/steamEngineDeps.ts) call it directly",
    usedBy: [
      `${STEAM_DIR}/bridge/livePhase.ts`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
      `${STEAM_DIR}/engine/steamEngineDeps.ts`
    ],
    // 97.1-12 (D-01, D-03): 97 -> 98. The importer pass finds livePhase.ts (97), bridgeMaintenanceDriver.ts (98) and
    // engine/steamEngineDeps.ts, which bridgeInstallDriver.ts (98) imports; the last caller's phase is 98.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseSessionPhaseReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_session_phase to starting, running or null, reading an unreadable answer as unknown with one word logged (never as nothing live: the readers are guards that fail closed); liveLaunchPhase (bridge/livePhase.ts) reads it from 96.2-18, and since 97.1-12 (D-15) the maintenance driver and the engine facts read it directly',
    usedBy: [
      `${STEAM_DIR}/bridge/livePhase.ts`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`,
      `${STEAM_DIR}/engine/steamEngineDeps.ts`
    ],
    // 97.1-12 (D-01, D-03): 97 -> 98, as the shim above.
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeLaunch',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_LAUNCH',
    why: "launches one bridged game's session in Rust (the cfg write, the helper wait, the wine spawn and the monitors), answered at the wine spawn; the launch head gameBridgeWineLaunch.ts is its one caller (96.2-16), which is 97's residue (D-06)",
    usedBy: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'parseLaunchReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_launch to { started: true, generation, helper } for exactly that shape and { started: false } for anything else, a rejection included, so an unreadable answer is never a started game; the launch head reads it (96.2-16) until 97',
    usedBy: [`${STEAM_DIR}/gameBridgeWineLaunch.ts`],
    deletedBy: 97
  },
  {
    shape: 'shim',
    name: 'steambridgeSessionStop',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_SESSION_STOP',
    why: "the user's Stop of one app's bridged session in Rust (the own-bottle stop, the helper, the flag and the monitors); stopBridgeSession is its one caller from 96.2-18, the router's one-call adapter until 98 cuts the router over",
    usedBy: [`${STEAM_DIR}/bridge/bridgeStopProbe.ts`],
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseSessionStopReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_session_stop to true only for { stopped: true }, so a rejection or an unreadable answer is never a session that ended; stopBridgeSession reads it from 96.2-18 until 98',
    usedBy: [`${STEAM_DIR}/bridge/bridgeStopProbe.ts`],
    deletedBy: 98
  },
  // 97.3-05: the renderer's echo of a Rust head dialog's `head:` ack id. The sidecar's `dialogDisplayed` handler is the one caller; its
  // registration moves with the shell cutover.
  {
    shape: 'shim',
    name: 'steambridgeDialogDisplayed',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_DIALOG_DISPLAYED',
    why: "settles the head's own display ack for a `head:` id the renderer echoed (the 15 s expiry task is Rust's), so a DRM or overlay dialog the head showed is logged as displayed; the handler reads nothing from the reply",
    usedBy: ['src/backend/sidecar/appShellFlowRegistration.ts'],
    deletedBy: 98
  },
  // 97.1-12 (D-15): the DRM mode's install-time warm-up is its own op (97.1-11), and the two 98 drivers call it in place of
  // the TS prefetch. Both rows take the drivers' phase, 98.
  {
    shape: 'shim',
    name: 'steambridgeDrmPrefetch',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_DRM_PREFETCH',
    why: "the DRM mode's install-time warm-up in Rust (the CrossOver allowlist, the runner, the Steam client component and the Valve client), its own op beside install and update; the bridge install driver and the maintenance driver (the DRM tail after an update or a verify) call it, both until 98",
    usedBy: [
      `${STEAM_DIR}/bridgeInstallDriver.ts`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`
    ],
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseDrmPrefetchReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_drm_prefetch to ok, not-applicable or error, reading an unreadable answer or a rejection as an error with one fixed word logged (never as ok); the bridge install driver and the maintenance driver read it, both until 98',
    usedBy: [
      `${STEAM_DIR}/bridgeInstallDriver.ts`,
      `${STEAM_DIR}/bridgeMaintenanceDriver.ts`
    ],
    deletedBy: 98
  },
  // 96.1-08: the stop family's one shim (D-03). The TS shapes ride one channel; each survivor adapter below carries its
  // own last caller's phase, and the shim takes the latest of them, 97.
  {
    shape: 'shim',
    name: 'steambridgeBottleStop',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_BOTTLE_STOP',
    why: "the stop family of one app's own per-game bridge bottle in Rust (the guard, the wineserver choice, the kill and the reap); the kill adapters in bridgeBottleLifecycle.ts call it for bridge/drm/bottleProcesses.ts, bridge/drm/drmLaunchSetup.ts and bridge/overlay/launchOverlay.ts (the end-of-session kills), which 97 ports",
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'parseBottleKilledReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_bottle_stop in end and end-with mode to true only for exactly { killed: true }; the two kill adapters read it until 97',
    usedBy: [`${STEAM_DIR}/bridgeBottleLifecycle.ts`],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'endPerGameBridgeBottleSession',
    file: `${STEAM_DIR}/bridgeBottleLifecycle.ts`,
    why: "ends a bridged game's per-game bottle session (a Wine driver change, a runner swap), as a thin adapter over steambridge_bottle_stop (mode end); the DRM-mode launch in bridge/drm/bottleProcesses.ts and bridge/drm/drmLaunchSetup.ts call it until 97 ports the DRM-mode launch",
    usedBy: [
      `${STEAM_DIR}/bridge/drm/bottleProcesses.ts`,
      `${STEAM_DIR}/bridge/drm/drmLaunchSetup.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'endPerGameBridgeBottleSessionWith',
    file: `${STEAM_DIR}/bridgeBottleLifecycle.ts`,
    why: "ends a bridged game's per-game bottle session with an explicit runner's wineserver, as a thin adapter over steambridge_bottle_stop (mode end-with); bridge/overlay/launchOverlay.ts and bridge/drm/drmLaunchSetup.ts call it until 97 ports the DRM-mode launch and the overlay",
    usedBy: [
      `${STEAM_DIR}/bridge/overlay/launchOverlay.ts`,
      `${STEAM_DIR}/bridge/drm/drmLaunchSetup.ts`
    ],
    deletedBy: 97
  },
  // 96.3-15: the reap helper's survivor row (`reapBottleSurvivors`, `bridgeBottleReap.ts`) is gone with the setup it served
  // (`provisionBottle.ts`); the Rust lifecycle reaps in process (`bottle::reap::reap`).
  // 96.1-09: the creation family's three shims (D-03). The install driver is the one caller of the two adapters and goes in
  // 98 (96.4-05 re-dated it from 96.4), which takes the shims, the narrowers and the adapters with it.
  {
    shape: 'shim',
    name: 'steambridgeBottleProvision',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_BOTTLE_PROVISION',
    why: "creates one app's own per-game bridge bottle in Rust (the CrossOver create under its cap, or a pinned fallback engine's, then the post-create kill and the engine marker); provisionBridgeBottle in bridgeBottleLifecycle.ts calls it for bridgeInstallDriver.ts, the last caller, which goes with the install driver under the 98 router",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts, whose provisionBridgeBottle serves bridgeInstallDriver.ts under the 98 router.
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeBottleProvisionCancel',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL',
    why: "ends a running provision by its cancel id; provisionBridgeBottle sends it when the install's AbortSignal aborts mid-call, for bridgeInstallDriver.ts, the last caller, which goes with the install driver under the 98 router",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts, whose provisionBridgeBottle serves bridgeInstallDriver.ts under the 98 router.
    deletedBy: 98
  },
  {
    shape: 'shim',
    name: 'steambridgeBottleDiscard',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_BOTTLE_DISCARD',
    why: "removes a bottle one of this process's provisions made, for an install that was then aborted; discardNewBridgeBottle in bridgeBottleLifecycle.ts calls it for bridgeInstallDriver.ts, the last caller, which goes with the install driver under the 98 router",
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts, whose discardNewBridgeBottle serves bridgeInstallDriver.ts under the 98 router.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseBottleProvisionReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_bottle_provision to the ProvisionBottleResult the install driver reads, passing only the known error codes and failing closed to a fixed error so an unreadable answer is never a created bottle; provisionBridgeBottle reads it for bridgeInstallDriver.ts, the last caller, under the 98 router',
    usedBy: [`${STEAM_DIR}/bridgeBottleLifecycle.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts, which serves bridgeInstallDriver.ts under the 98 router.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'parseBottleDiscardReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_bottle_discard to true only for exactly { removed: true }; discardNewBridgeBottle reads it for bridgeInstallDriver.ts, the last caller, under the 98 router',
    usedBy: [`${STEAM_DIR}/bridgeBottleLifecycle.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts, which serves bridgeInstallDriver.ts under the 98 router.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'provisionBridgeBottle',
    file: `${STEAM_DIR}/bridgeBottleLifecycle.ts`,
    why: "the install's bridge-bottle creation, as a thin adapter over steambridge_bottle_provision (its Rust twin is bottle::provision::provision); its AbortSignal becomes a cancel id and one steambridge_bottle_provision_cancel; bridgeInstallDriver.ts is its one caller, and the 98 router goes with it",
    usedBy: [`${STEAM_DIR}/bridgeInstallDriver.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts as its one caller.
    deletedBy: 98
  },
  {
    shape: 'survivor',
    name: 'discardNewBridgeBottle',
    file: `${STEAM_DIR}/bridgeBottleLifecycle.ts`,
    why: 'the discard of a bottle an aborted install created, as a thin adapter over steambridge_bottle_discard (its Rust twin is bottle::provision::discard); bridgeInstallDriver.ts is its one caller, and the 98 router goes with it',
    usedBy: [`${STEAM_DIR}/bridgeInstallDriver.ts`],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts as its one caller.
    deletedBy: 98
  },
  // 96.1-08: the exit settle's one shim and its survivors (D-03). 96.2-22: Rust schedules the exit settle in process
  // (96.2-09), so the registry is cancel-only and stateless; the one TS caller is the launch gate's early cancel, which stays
  // until the 97 head ports (Q1 moved the head's wine-spawning known fixes ahead of the op's own cancel, so the gate's cancel
  // keeps a pending settle from reaping them). Phase 97 is "Steam bridge DRM mode, overlay and known fixes" in the ROADMAP.
  {
    shape: 'shim',
    name: 'steambridgeBottleSettle',
    file: `${SESSION_DIR}/bridgeShims.ts`,
    channel: 'RUST_STEAMBRIDGE_BOTTLE_SETTLE',
    why: "cancels (the op also schedules, in process since 96.2-09) the exit settle of one app's own per-game bridge bottle in Rust (the delay, the idle-only reap and the quit refusal); the settle registry in bridgeBottleSettle.ts calls it for gameBridgeLaunchGate.ts (the early cancel before the 97 head), which 97 ports",
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'parseBottleSettleReply',
    file: `${SESSION_DIR}/bridgeReplies.ts`,
    why: 'narrows steambridge_bottle_settle to a boolean, true only for exactly { scheduled: true } or { cancelled: true }, so an unreadable answer is never read as an armed settle; the settle registry reads its cancel until 97',
    usedBy: [`${STEAM_DIR}/bridgeBottleSettle.ts`],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'createBottleSettles',
    file: `${STEAM_DIR}/bridgeBottleSettle.ts`,
    why: "the boot's settle registry, cancel-only and stateless (one forward call to steambridge_bottle_settle, no timer, map, set or ordering tail); the game session state builds it for the launch gate's early cancel until 97 ports the head",
    usedBy: [`${STEAM_DIR}/gameSessionState.ts`],
    deletedBy: 97
  },
  // 95-13 (SC4): shimGenerate.ts and shimPlacement.ts are deleted (Rust's place op replaces them). shimDrmWrapper.ts
  // keeps the two detectors the launch routing still calls, and both go with those callers in 97.
  {
    shape: 'survivor',
    name: 'detectDrmWrapper',
    file: `${STEAM_DIR}/bridge/shimDrmWrapper.ts`,
    why: 'the SteamStub .bind section check over the Rust scan op, for the launch exe the DRM-mode routing resolves (detectLaunchDrmWrapper); bridge/drm/drmScanExe.ts is its one caller until 97',
    usedBy: [`${STEAM_DIR}/bridge/drm/drmScanExe.ts`],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'detectExeSteamDrm',
    file: `${STEAM_DIR}/bridge/shimDrmWrapper.ts`,
    why: 'the path-based Steam CEG and SteamStub scan of one exe for the direct-launch verdict probes; bridge/directLaunchBridge.ts is its one caller until 97',
    usedBy: [`${STEAM_DIR}/bridge/directLaunchBridge.ts`],
    deletedBy: 97
  },
  // 95-14 (SC4, D-06): bridgeScan.ts, shimOriginals.ts and importScan.ts shrank to what 96, 97 and 101 still import. A raw
  // importer pass (comments intact) found each caller below; the importer-PE walk, the managed scan, the arch read, the
  // served families, the backup and restore writers and the objdump wrapper are Rust's now.
  {
    shape: 'survivor',
    name: 'isContainedWithin',
    file: `${STEAM_DIR}/bridge/bridgeScan.ts`,
    why: "the resolve-and-relative bottle containment check (never a string prefix); the DRM stage and restore, the original restore, the contained atomic writer (containedWrite.ts, 95 WR-07) and the move-install path guard call it, and moveNative.ts, the last of them, is Phase 101's",
    usedBy: [
      `${STEAM_DIR}/bridge/containedWrite.ts`,
      `${STEAM_DIR}/bridge/drm/drmRestore.ts`,
      `${STEAM_DIR}/bridge/drm/stageDrmBottle.ts`,
      `${STEAM_DIR}/bridge/originalRestore.ts`,
      `${STEAM_DIR}/bridge/shimOriginals.ts`,
      `${STEAM_DIR}/moveNative.ts`
    ],
    deletedBy: 101
  },
  {
    shape: 'survivor',
    name: 'findRuntimeLoadedSteamApiDlls',
    file: `${STEAM_DIR}/bridge/bridgeScan.ts`,
    why: "the bounded walk of a game's install tree for steam_api(64).dll files, flagging GameLib shims; the DRM stage and restore, the original restore and the direct-launch scan call it until 97",
    usedBy: [
      `${STEAM_DIR}/bridge/directLaunchBridge.ts`,
      `${STEAM_DIR}/bridge/drm/drmRestore.ts`,
      `${STEAM_DIR}/bridge/drm/stageDrmTypes.ts`,
      `${STEAM_DIR}/bridge/originalRestore.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'findUnrealLayout',
    file: `${STEAM_DIR}/bridge/bridgeScan.ts`,
    why: 'the Unreal Engine stub-plus-Shipping layout probe; the DRM stage, restore and exe scan and the direct-launch scan call it until 97',
    usedBy: [
      `${STEAM_DIR}/bridge/directLaunchBridge.ts`,
      `${STEAM_DIR}/bridge/drm/drmRestore.ts`,
      `${STEAM_DIR}/bridge/drm/drmScanExe.ts`,
      `${STEAM_DIR}/bridge/drm/stageDrmTypes.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'resolveWalkRoot',
    file: `${STEAM_DIR}/bridge/bridgeScan.ts`,
    why: "the bottle-contained root the steam_api walks start from, falling back to the exe's own folder; the DRM restore and the direct-launch scan call it until 97",
    usedBy: [
      `${STEAM_DIR}/bridge/directLaunchBridge.ts`,
      `${STEAM_DIR}/bridge/drm/drmRestore.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'isGameLibShimBytes',
    file: `${STEAM_DIR}/bridge/shimOriginals.ts`,
    why: "the two-signal check that a steam_api(64).dll is a GameLib shim and not the game's own dll; the DRM restore, the original restore and the direct-launch scan call it until 97; meta/bridgeCensus.ts keeps its own local copy of the check (a word match, not an import)",
    usedBy: [
      'meta/bridgeCensus.ts',
      `${STEAM_DIR}/bridge/directLaunchBridge.ts`,
      `${STEAM_DIR}/bridge/drm/drmRestore.ts`,
      `${STEAM_DIR}/bridge/originalRestore.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'probeOriginalBackup',
    file: `${STEAM_DIR}/bridge/shimOriginals.ts`,
    why: 'the read-only probe of a `.gamelib-orig` backup (restorable, no backup, refused); the DRM restore and the original restore decide on it until 97',
    usedBy: [
      `${STEAM_DIR}/bridge/drm/drmRestore.ts`,
      `${STEAM_DIR}/bridge/originalRestore.ts`
    ],
    deletedBy: 97
  },
  {
    shape: 'survivor',
    name: 'scanSteamApiImports',
    file: `${STEAM_DIR}/bridge/importScan.ts`,
    why: "the one Rust scan call (scan_steam_api_imports) behind the app-id check and the diagnostics forwarding; bridge/directLaunchBridge.ts's launch-exe import probe is its one caller until 97",
    usedBy: [`${STEAM_DIR}/bridge/directLaunchBridge.ts`],
    deletedBy: 97
  }
]

const key = (file: string, name: string): string => `${file}#${name}`

/** True for a file under a shim directory. */
const inShimDir = (path: string): boolean =>
  SHIM_DIRS.some((dir) => path.startsWith(`${dir}/`))

/** `file#name` for every survivor the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (
      inShimDir(f.path) &&
      /\.tsx?$/.test(f.path) &&
      !LAUNCH_SCHEDULE_FILES.has(f.path)
    ) {
      for (const name of findExportedValues(f.path, f.code)) {
        found.add(key(f.path, name))
      }
    }
  }
  for (const call of findRustCalls(
    files.filter((f) => !inShimDir(f.path)),
    CHANNEL_PREFIXES
  )) {
    found.add(key(call.path, call.fn))
  }
  return [...found].sort()
}

/** `file#name` the in-scope rows cover: a row's own name, its wiring and its companions. Survivor rows outside are not in it. */
function scheduledKeys(schedule: readonly ScheduleRow[]): string[] {
  const keys = new Set<string>()
  for (const row of schedule) {
    // A survivor or relocated row outside the shim directories is checked by file and name (existenceProblems), not
    // discovered: discovery reads exports only inside them (90.1-22 relocated the first helper outside them).
    if (
      (row.shape === 'survivor' || row.shape === 'relocated') &&
      !inShimDir(row.file)
    ) {
      continue
    }
    // A member is not an export value, so discovery cannot find it: existenceProblems checks it instead.
    if (row.member) continue
    keys.add(key(row.file, row.name))
    for (const w of row.wiring ?? []) keys.add(key(row.file, w))
    for (const c of row.companions ?? []) keys.add(key(row.file, c))
  }
  return [...keys].sort()
}

/** Both directions of the set-equality check. */
function diff(
  discovered: readonly string[],
  scheduled: readonly string[]
): { unscheduled: string[]; orphaned: string[] } {
  return {
    unscheduled: discovered.filter((k) => !scheduled.includes(k)),
    orphaned: scheduled.filter((k) => !discovered.includes(k))
  }
}

/** Why `row.wiring` is not valid: each entry must be a `register*` name the file exports. */
function wiringProblems(row: ScheduleRow, source: string): string[] {
  const exported = findExportedValues(row.file, source)
  const problems: string[] = []
  for (const w of row.wiring ?? []) {
    if (!/^register[A-Z0-9]/.test(w)) {
      problems.push(`${row.name}: wiring '${w}' is not a register* helper`)
    } else if (!exported.includes(w)) {
      problems.push(`${row.name}: wiring '${w}' is not exported by ${row.file}`)
    }
  }
  return problems
}

/** Why a row's file, name or companions do not exist: an export, or (for a member) a word in the file's code. */
function existenceProblems(
  row: ScheduleRow,
  base: string = REPO_ROOT
): string[] {
  const label = `${row.name} (${row.shape})`
  const filePath = join(base, row.file)
  if (!existsSync(filePath))
    return [`${label}: file ${row.file} does not exist`]
  const source = readFileSync(filePath, 'utf8')
  const exported = findExportedValues(row.file, source)
  const problems: string[] = []
  if (row.member) {
    if (!new RegExp(`\\b${row.name}\\b`).test(source)) {
      problems.push(`${label}: ${row.file} does not name member '${row.name}'`)
    }
  } else if (!exported.includes(row.name)) {
    problems.push(`${label}: ${row.file} does not export '${row.name}'`)
  }
  for (const c of row.companions ?? []) {
    if (!exported.includes(c)) {
      problems.push(`${label}: ${row.file} does not export companion '${c}'`)
    }
  }
  return problems
}

const ROADMAP_FILE = '.planning/ROADMAP.md'

/**
 * The legal `deletedBy` values: the integers 90..99, every inserted decimal phase the roadmap declares with a
 * `### Phase N.M:` heading whose N lies in 90..99, and (90.2-14, ruling 7) every integer phase above 99 the roadmap
 * declares with a `### Phase N:` heading. A missing roadmap contributes no decimal and no later phase.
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

/**
 * Why a row's `deletedBy` is not a phase in 90..99 (an integer, or a decimal the roadmap declares) or a later integer
 * phase the roadmap declares.
 */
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

/** Why a shim row does not have the 86 shape: one returned typed call, on the row's channel. */
function shimProblems(source: string, row: ScheduleRow): string[] {
  const shimRow: ShimRow = { shape: 'shim' }
  return checkShimShape(source, row.name, shimRow, CHANNEL_PREFIXES)
}

/** The non-test files in `files`, other than `row.file`, that name `row.name` as a word. */
function namedBy(files: readonly StrippedFile[], row: ScheduleRow): string[] {
  const word = new RegExp(`\\b${row.name}\\b`)
  return files
    .filter((f) => f.path !== row.file && word.test(f.code))
    .map((f) => f.path)
    .sort()
}

/** Why a listener row is not wired: a `register*` name that some other non-test file calls. */
function listenerProblems(
  files: readonly StrippedFile[],
  row: ScheduleRow
): string[] {
  const label = `${row.name} (listener)`
  if (!/^register[A-Z0-9]/.test(row.name)) {
    return [`${label}: a listener row names a register* helper`]
  }
  const call = new RegExp(`\\b${row.name}\\(`)
  return files.some((f) => f.path !== row.file && call.test(f.code))
    ? []
    : [`${label}: no other file calls ${row.name}(`]
}

/**
 * Why a survivor row is not complete: it says why and names its users, and the users name it (an export exactly, a
 * member each). A `wiredIn` survivor has no users yet: its `usedBy` is empty and no other file may name it.
 */
function survivorProblems(
  files: readonly StrippedFile[],
  row: ScheduleRow
): string[] {
  const label = `${row.name} (survivor)`
  const problems: string[] = []
  if ((row.why ?? '').length === 0) problems.push(`${label}: no why`)
  const usedBy = [...(row.usedBy ?? [])].sort()
  const actual = namedBy(files, row)
  if (row.lastCallerDeletedIn !== undefined) {
    if (usedBy.length > 0) {
      problems.push(
        `${label}: last caller deleted in '${row.lastCallerDeletedIn}' but usedBy is not empty`
      )
    }
    if (actual.length > 0 && !row.member) {
      problems.push(
        `${label}: last caller deleted in '${row.lastCallerDeletedIn}' but named by [${actual.join(', ')}]`
      )
    }
    return problems
  }
  if (row.wiredIn !== undefined) {
    if (usedBy.length > 0) {
      problems.push(
        `${label}: wiredIn '${row.wiredIn}' but usedBy is not empty`
      )
    }
    if (actual.length > 0 && !row.member) {
      problems.push(
        `${label}: wiredIn '${row.wiredIn}' but named by [${actual.join(', ')}]`
      )
    }
    return problems
  }
  if (usedBy.length === 0) problems.push(`${label}: no usedBy`)
  if (row.member) {
    const silent = usedBy.filter((f) => !actual.includes(f))
    if (silent.length > 0) {
      problems.push(`${label}: usedBy [${silent.join(', ')}] do not name it`)
    }
  } else if (usedBy.join('\n') !== actual.join('\n')) {
    problems.push(
      `${label}: usedBy [${usedBy.join(', ')}] but named by [${actual.join(', ')}]`
    )
  }
  return problems
}

/** Why a relocated row is not complete: it says why and names the file it moved out of. */
function relocatedProblems(row: ScheduleRow): string[] {
  const label = `${row.name} (relocated)`
  const problems: string[] = []
  if ((row.from ?? '').length === 0) problems.push(`${label}: no from`)
  if ((row.why ?? '').length === 0) problems.push(`${label}: no why`)
  return problems
}

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('steamServicesShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'steamServicesShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
  })

  it('the discovered survivors equal the in-scope schedule rows, by file and name', () => {
    expect(diff(discover(allWalk.files), scheduledKeys(SCHEDULE))).toEqual({
      unscheduled: [],
      orphaned: []
    })
  })

  it('every row has a unique file and name', () => {
    const keys = SCHEDULE.map((r) => key(r.file, r.name))
    expect(new Set(keys).size).toBe(keys.length)
  })

  // One loop per check rather than `it.each`, so an empty schedule does not trip jest's empty-table refusal.
  it('every shim row has the shape it claims and sends its row channel', () => {
    const calls = findRustCalls(allWalk.files, CHANNEL_PREFIXES)
    for (const row of SCHEDULE) {
      if (row.shape !== 'shim') continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({ row: row.name, problems: shimProblems(source, row) }).toEqual({
        row: row.name,
        problems: []
      })
      const sent = calls.find((c) => c.path === row.file && c.fn === row.name)
      expect({ row: row.name, channel: sent?.constant }).toEqual({
        row: row.name,
        channel: row.channel
      })
    }
  })

  it('every row exists in its file: the export, its companions, or the member it names', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, problems: existenceProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every wiring entry is an exported register* helper in the row file', () => {
    for (const row of SCHEDULE) {
      if (!row.wiring || row.wiring.length === 0) continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({ row: row.name, problems: wiringProblems(row, source) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every listener row is a register* helper that another file calls', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'listener') continue
      expect({
        row: row.name,
        problems: listenerProblems(allWalk.files, row)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('every survivor row says why it survives and is named by exactly its usedBy files', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'survivor') continue
      expect({
        row: row.name,
        problems: survivorProblems(allWalk.files, row)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('every relocated row says why and names the file it moved out of', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'relocated') continue
      expect({ row: row.name, problems: relocatedProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every row is scheduled for deletion in a roadmap phase in 90..99 or a declared phase above 99', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })

  it("the rows a 90.1 deletion touches carry their last caller's phase (re-scheduled 90.1-03, D-07)", () => {
    const touched = [
      'getClient',
      'steamsvcNoteAuthTrigger',
      'noteSteamAuthTrigger',
      'acquireAuthenticated',
      'steamsvcSessionAcquireOpen',
      'acquireOpenAuthenticated',
      'isPublicOnlyEntry',
      'RawContentServer'
    ]
    const rows = SCHEDULE.filter((r) => touched.includes(r.name))
    expect(Object.fromEntries(rows.map((r) => [r.name, r.deletedBy]))).toEqual({
      // 90.1-26 (2026-12-04): getClient re-scheduled 90.1 -> 97 (its row says why); getPersistedSteamId64 is deleted.
      getClient: 97,
      // 90.2-26 (2026-12-05): steamsvcEnsureClientReady (90.1) is deleted with its shim and channel.
      steamsvcNoteAuthTrigger: 98,
      noteSteamAuthTrigger: 98,
      // 95.2-14 (D-95.2-A): 95.2 -> 96, the driver keeps the lease.
      // 96.4-05 (D-964-01): 96 -> 98; the importer pass finds bridgeInstallDriver.ts and the sessionShim.ts wiring at sidecar/bootstrap.ts.
      acquireAuthenticated: 98,
      steamsvcSessionAcquireOpen: 97,
      acquireOpenAuthenticated: 97,
      isPublicOnlyEntry: 97,
      RawContentServer: 97
    })
  })

  it("every steaminstall shim carries its last caller's phase from the 90.1-03 census (90.1-21, D-07)", () => {
    const rows = SCHEDULE.filter(
      (r) => r.shape === 'shim' && r.channel?.startsWith('RUST_STEAMINSTALL_')
    )
    expect(Object.fromEntries(rows.map((r) => [r.name, r.deletedBy]))).toEqual({
      // 90.1-23 (D-07): bridge/originalRestore.ts (97) sends the cancel for its select-files job, so 95 -> 97.
      steaminstallCancel: 97,
      steaminstallDeleteCancelled: 93,
      steaminstallQueueHeadInstalled: 93,
      steaminstallDetectUpdates: 98,
      // 90.2-14 (ruling 8): the bridge launch branch keeps the dialog, so 90.2 -> 96.
      // 96.4-05 (D-964-01): 96 -> 97; the importer pass finds bridge/bridgeLaunchUpdateGate.ts, the launch head's update gate.
      // 97-11 (D-14, 2026-12-13): 97 -> 93, with the gate's rows (the TS download queue, 93, is its dependency).
      steaminstallUpdatePromptPlan: 93,
      steaminstallUpdatePromptAnswer: 93,
      // 90.2-14 (ruling 7): the router's repair and moveInstall reach gameMaintenance.ts until Phase 101.
      steaminstallValidate: 101,
      steaminstallHelperRequest: 101,
      steaminstallLibraryTargets: 101,
      // 2026-12-10 (95.3-18): the download-depots, verify, estimate-update, bridge-update-context and read-acf-installed-depots
      // shims went after 95.3-16 and 95.3-17 removed their callers; the channels retire in 95.3-20.
      steaminstallSelectFiles: 97
    })
  })
})

describe('steamServicesShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_STEAMSVC_X, [{ a }]) }'
  const row = (over: Partial<ScheduleRow> = {}): ScheduleRow => ({
    name: 'f',
    file: `${SESSION_DIR}/f.ts`,
    shape: 'survivor',
    deletedBy: 90.1,
    ...over
  })
  const dirOf = (): string =>
    mkdtempSync(join(tmpdir(), 'steamsvc-shim-schedule-'))

  describe('discovery set-equality', () => {
    it('with no rows and no session directory the discovered set is empty and equals the schedule', () => {
      expect(diff(discover([]), scheduledKeys([]))).toEqual({
        unscheduled: [],
        orphaned: []
      })
      expect(
        diff(
          discover([planted('src/backend/a.ts', 'export const a = 1')]),
          scheduledKeys([])
        )
      ).toEqual({ unscheduled: [], orphaned: [] })
    })

    it('a planted unscheduled export in a temp session directory fails set equality with one problem', () => {
      const dir = dirOf()
      try {
        mkdirSync(join(dir, SESSION_DIR), { recursive: true })
        writeFileSync(
          join(dir, SESSION_DIR, 'things.ts'),
          'export const g = 1\nfunction hidden() {}\n'
        )
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [`${SESSION_DIR}/things.ts#g`],
          orphaned: []
        })
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('an export of the two steamlaunch files is not discovered here, and one in any other session file is (90.2-23)', () => {
      expect(
        discover([
          planted(`${SESSION_DIR}/launchShims.ts`, 'export const a = 1'),
          planted(`${SESSION_DIR}/launchReplies.ts`, 'export const b = 1'),
          planted(`${SESSION_DIR}/launchOther.ts`, 'export const c = 1')
        ])
      ).toEqual([`${SESSION_DIR}/launchOther.ts#c`])
    })

    it('a typed RUST_STEAMSVC_ or RUST_STEAMINSTALL_ call outside the session directory is discovered, one on another prefix is not', () => {
      expect(
        discover([planted('src/backend/storeManagers/steam/x.ts', SHIM)])
      ).toEqual(['src/backend/storeManagers/steam/x.ts#f'])
      expect(
        discover([
          planted(
            'src/backend/storeManagers/steam/x.ts',
            SHIM.replace('RUST_STEAMSVC_X', 'RUST_STEAMINSTALL_X')
          )
        ])
      ).toEqual(['src/backend/storeManagers/steam/x.ts#f'])
      for (const other of ['RUST_STEAMLIB_X', 'RUST_INFO_X']) {
        expect(
          discover([
            planted('src/backend/x.ts', SHIM.replace('RUST_STEAMSVC_X', other))
          ])
        ).toEqual([])
      }
    })

    it('a planted RUST_STEAMINSTALL_ shim in an unscheduled session file fails set equality with one problem (D-23)', () => {
      const dir = dirOf()
      try {
        mkdirSync(join(dir, SESSION_DIR), { recursive: true })
        writeFileSync(
          join(dir, SESSION_DIR, 'installShims.ts'),
          SHIM.replace('RUST_STEAMSVC_X', 'RUST_STEAMINSTALL_X')
        )
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(
          findRustCalls(walk.files, CHANNEL_PREFIXES).map((c) => c.constant)
        ).toEqual(['RUST_STEAMINSTALL_X'])
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [`${SESSION_DIR}/installShims.ts#f`],
          orphaned: []
        })
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a row with no discovered survivor fails with one orphan, and an export no row covers with one unscheduled', () => {
      const listener = row({ shape: 'listener', name: 'registerGone' })
      expect(diff([], scheduledKeys([listener]))).toEqual({
        unscheduled: [],
        orphaned: [`${SESSION_DIR}/f.ts#registerGone`]
      })
      expect(diff([`${SESSION_DIR}/new.ts#fresh`], scheduledKeys([]))).toEqual({
        unscheduled: [`${SESSION_DIR}/new.ts#fresh`],
        orphaned: []
      })
    })

    it('a register* helper no row names is unscheduled, and a row that names it in wiring covers it', () => {
      const file = planted(
        `${SESSION_DIR}/f.ts`,
        'export function registerLoginListener() {}\n'
      )
      const found = discover([file])
      expect(found).toEqual([`${SESSION_DIR}/f.ts#registerLoginListener`])
      expect(diff(found, scheduledKeys([row({ name: 'other' })]))).toEqual({
        unscheduled: [`${SESSION_DIR}/f.ts#registerLoginListener`],
        orphaned: [`${SESSION_DIR}/f.ts#other`]
      })
      expect(
        diff(
          found,
          scheduledKeys([
            row({ name: 'registerLoginListener', shape: 'listener' })
          ])
        )
      ).toEqual({ unscheduled: [], orphaned: [] })
      expect(
        scheduledKeys([
          row({ name: 'Login', wiring: ['registerLoginListener'] })
        ])
      ).toContain(`${SESSION_DIR}/f.ts#registerLoginListener`)
    })

    it('a survivor outside the session directory is not in the discovered set', () => {
      expect(
        scheduledKeys([row({ file: 'src/backend/a.ts', name: 's' })])
      ).toEqual([])
    })
  })

  describe('row checks', () => {
    const write = (base: string, rel: string, body: string): void => {
      const path = join(base, rel)
      mkdirSync(join(path, '..'), { recursive: true })
      writeFileSync(path, body)
    }

    it('a row naming a missing export is reported with one problem, and so are a missing file, member and companion', () => {
      const base = dirOf()
      try {
        write(base, 'a.ts', 'export const ok = 1\ninterface S { held: 1 }\n')
        const r = (over: Partial<ScheduleRow>): ScheduleRow =>
          row({ name: 'ok', file: 'a.ts', ...over })
        expect(existenceProblems(r({}), base)).toEqual([])
        expect(
          existenceProblems(r({ name: 'held', member: true }), base)
        ).toEqual([])
        expect(existenceProblems(r({ name: 'nope' }), base)).toHaveLength(1)
        expect(
          existenceProblems(r({ name: 'nope', member: true }), base)
        ).toHaveLength(1)
        expect(
          existenceProblems(r({ companions: ['missing'] }), base)
        ).toHaveLength(1)
        expect(existenceProblems(r({ file: 'b.ts' }), base)[0]).toMatch(
          /does not exist/
        )
      } finally {
        rmSync(base, { recursive: true, force: true })
      }
    })

    it('a wiring entry that is not a register* helper, or not exported, fails with one problem each', () => {
      const wired = row({
        name: 'V',
        shape: 'listener',
        wiring: ['registerA', 'plain', 'registerMissing']
      })
      const problems = wiringProblems(
        wired,
        'export function registerA() {}\nexport function plain() {}'
      )
      expect(problems).toHaveLength(2)
      expect(problems[0]).toMatch(/'plain' is not a register\* helper/)
      expect(problems[1]).toMatch(/'registerMissing' is not exported/)
    })

    it('a conforming shim has no problems and a shim with two typed calls fails with one problem', () => {
      const shim = row({ shape: 'shim', name: 'f', channel: 'RUST_STEAMSVC_X' })
      expect(shimProblems(SHIM, shim)).toEqual([])
      expect(
        shimProblems(SHIM.replace('RUST_STEAMSVC_X', 'RUST_STEAMINSTALL_X'), {
          ...shim,
          channel: 'RUST_STEAMINSTALL_X'
        })
      ).toEqual([])
      const two =
        'export async function f(deps, a) { await deps.requestRustInvoke(RUST_STEAMSVC_X, [{ a }]); return deps.requestRustInvoke(RUST_STEAMSVC_X, [{ a }]) }'
      expect(shimProblems(two, shim)).toHaveLength(1)
    })

    it('a shim on the wrong channel prefix, or that does more than one returned call, fails', () => {
      const shim = row({ shape: 'shim', name: 'f' })
      expect(
        shimProblems(SHIM.replace('RUST_STEAMSVC_X', 'RUST_STEAMLIB_X'), shim)
          .length
      ).toBeGreaterThan(0)
      expect(
        shimProblems(
          'export async function f(deps, a) { const x = 1; return deps.requestRustInvoke(RUST_STEAMSVC_X, [{ a }]) }',
          shim
        ).length
      ).toBeGreaterThan(0)
    })

    it('a listener that no other file calls fails with one problem, and one that is called passes', () => {
      const listener = row({ shape: 'listener', name: 'registerL' })
      const files = [planted(listener.file, 'export function registerL() {}')]
      expect(listenerProblems(files, listener)).toHaveLength(1)
      expect(
        listenerProblems(
          [...files, planted('src/backend/h.ts', 'registerL(deps)')],
          listener
        )
      ).toEqual([])
      expect(
        listenerProblems(files, { ...listener, name: 'plain' })
      ).toHaveLength(1)
    })

    it('a survivor with no why, none named, or named by a file its usedBy omits fails with one problem', () => {
      const files = [
        planted('src/backend/a.ts', 'import { f } from "x"; f()'),
        planted('src/backend/b.ts', 'const g = 1')
      ]
      const ok = row({
        why: 'a later phase calls it',
        usedBy: ['src/backend/a.ts']
      })
      expect(survivorProblems(files, ok)).toEqual([])
      expect(survivorProblems(files, { ...ok, why: '' })).toHaveLength(1)
      expect(
        survivorProblems(files, { ...ok, usedBy: ['src/backend/b.ts'] })
      ).toHaveLength(1)
      expect(survivorProblems(files, { ...ok, usedBy: [] }).length).toBe(2)
    })

    it('a member survivor needs each usedBy file to name it, and a wiredIn survivor must be named by no file', () => {
      const files = [
        planted('src/backend/a.ts', 'steamUser.getClient()'),
        planted('src/backend/b.ts', 'const g = 1'),
        planted('src/backend/c.ts', 'other.getClient()')
      ]
      const member = row({
        name: 'getClient',
        member: true,
        why: 'shares its word with every other class',
        usedBy: ['src/backend/a.ts']
      })
      // c.ts names it too, which a member allows: only a usedBy file that does not name it fails.
      expect(survivorProblems(files, member)).toEqual([])
      expect(
        survivorProblems(files, { ...member, usedBy: ['src/backend/b.ts'] })
      ).toHaveLength(1)
      expect(survivorProblems(files, { ...member, usedBy: [] })).toHaveLength(1)

      const pending = row({
        name: 'createShim',
        why: 'wired by the boot step',
        wiredIn: '90-17'
      })
      expect(
        survivorProblems([planted('src/backend/b.ts', 'const g = 1')], pending)
      ).toEqual([])
      // Once a file names it the row must drop wiredIn and say who uses it, and a usedBy beside wiredIn is refused.
      expect(
        survivorProblems([planted('src/backend/a.ts', 'createShim()')], pending)
      ).toHaveLength(1)
      expect(
        survivorProblems([], { ...pending, usedBy: ['src/backend/a.ts'] })
      ).toHaveLength(1)
      // A member's word is shared with other classes, so another file naming it does not fail a wiredIn member.
      expect(
        survivorProblems([planted('src/backend/a.ts', 'x.createShim()')], {
          ...pending,
          member: true
        })
      ).toEqual([])
    })

    it('a member survivor inside the session directory is not a discoverable key', () => {
      expect(scheduledKeys([row({ name: 'getClient', member: true })])).toEqual(
        []
      )
    })

    it('a relocated row with no from, or no why, fails with one problem each', () => {
      const moved = row({
        shape: 'relocated',
        from: 'src/backend/storeManagers/steam/userTypes.ts',
        why: 'moved out of a file SC3 deletes'
      })
      expect(relocatedProblems(moved)).toEqual([])
      expect(relocatedProblems({ ...moved, from: '' })).toHaveLength(1)
      expect(relocatedProblems({ ...moved, why: undefined })).toHaveLength(1)
    })
  })

  describe('deletedBy', () => {
    it('a deletedBy that is not a roadmap phase in 90..99 fails with one problem', () => {
      expect(
        deletedByProblems([row({ deletedBy: 90 }), row({ deletedBy: 99 })])
      ).toEqual([])
      // 90.2-14: 100 and 101 are declared by the real roadmap, so the undeclared later phase is 189.
      // 90.77 stands for a decimal the roadmap does not declare (90.4 became a real phase, so it no longer can).
      for (const bad of [89, 189, 0, 92.5, 90.77, 101.5, Number.NaN]) {
        expect(deletedByProblems([row({ deletedBy: bad })])).toHaveLength(1)
      }
      expect(deletedByProblems([row({ deletedBy: 90.77 })])[0]).toMatch(
        /deletedBy 90\.77 is not a phase in 90\.\.99/
      )
    })

    it('an integer phase above 99 passes only when the roadmap declares it (90.2-14, ruling 7)', () => {
      const fixture = allowedDeletedBy(
        '### Phase 101: Steam Verify & Move install\n### Phase 101.1: a decimal above the window\n'
      )
      expect(deletedByProblems([row({ deletedBy: 101 })], fixture)).toEqual([])
      expect(
        deletedByProblems([row({ deletedBy: 102 })], fixture)
      ).toHaveLength(1)
      expect(
        deletedByProblems([row({ deletedBy: 101.1 })], fixture)
      ).toHaveLength(1)
      expect(
        deletedByProblems([row({ deletedBy: 101 })], allowedDeletedBy(''))
      ).toHaveLength(1)
    })

    it('an inserted decimal phase passes only when the roadmap declares it', () => {
      const fixture = allowedDeletedBy(
        '### Phase 90.4: A planted phase (INSERTED)\n### Phase 12.3: outside the window\n'
      )
      expect(deletedByProblems([row({ deletedBy: 90.4 })], fixture)).toEqual([])
      expect(
        deletedByProblems([row({ deletedBy: 12.3 })], fixture)
      ).toHaveLength(1)
      expect(
        deletedByProblems([row({ deletedBy: 90.1 })], allowedDeletedBy(''))
      ).toHaveLength(1)
    })

    it('the real roadmap declares the inserted phases 90.1 and 90.2 and the later phase 101', () => {
      for (const d of [90.1, 90.2, 101]) {
        expect(ALLOWED_DELETED_BY.has(d)).toBe(true)
      }
      expect(ALLOWED_DELETED_BY.has(34.7)).toBe(false)
      expect(ALLOWED_DELETED_BY.has(189)).toBe(false)
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floor', () => {
    const dir = dirOf()
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamServicesShimSchedule src/backend files',
          walk.count,
          BACKEND_FILES_FLOOR
        )
      ).toThrow(/steamServicesShimSchedule src\/backend files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
